//! Watches the keyboard and mouse, and sends the space taps and strafe keys.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::thread::{self, LocalKey};
use std::time::{Duration, Instant};

use core_foundation::base::TCFType;
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::mach_port::{CFMachPort, CFMachPortRef};
use core_foundation::runloop::{CFRunLoop, kCFRunLoopCommonModes};
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventType, CGMouseButton, CallbackResult, EventField,
};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use foreign_types::ForeignType;
use objc2::rc::autoreleasepool;

use crate::hop::{self, Input, Reply, State};
use crate::{overlay, settings, window};

const SPACE: u16 = 49;
/// The keys and buttons as the hardware has them: kCGEventSourceStateHIDSystemState.
const HARDWARE: i32 = 1;
/// Marks our own taps so we don't react to them.
const OURS: i64 = 0x6268_6F70;

fn send_key(source: &CGEventSource, key: u16, down: bool) {
    // macOS leaves small temporary objects behind on each key. The pool frees them
    // right away; without it memory grows with every hop.
    autoreleasepool(|_| {
        if let Ok(event) = CGEvent::new_keyboard_event(source.clone(), key, down) {
            event.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, OURS);
            // Arrow keys count as fn keys, and new events copy that from the arrow being held.
            // Left in, a strafe's D becomes fn+D, which opens Dictation, and A opens the Dock.
            let fn_marks = CGEventFlags::CGEventFlagSecondaryFn | CGEventFlags::CGEventFlagNumericPad;
            event.set_flags(event.get_flags() - fn_marks);
            event.post(CGEventTapLocation::Session);
        }
    });
}

/// Presses or lets go of the left mouse button, where the pointer is now.
fn send_button(source: &CGEventSource, down: bool) {
    let kind = if down { CGEventType::LeftMouseDown } else { CGEventType::LeftMouseUp };
    autoreleasepool(|_| {
        let Ok(place) = CGEvent::new(source.clone()).map(|event| event.location()) else { return };
        if let Ok(event) = CGEvent::new_mouse_event(source.clone(), kind, place, CGMouseButton::Left) {
            event.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, OURS);
            event.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, 1);
            event.post(CGEventTapLocation::Session);
        }
    });
}

/// Moves the mouse sideways, on top of what the user's hand does.
fn move_mouse(source: &CGEventSource, dx: i64) {
    // SAFETY: both only read whether a button is down.
    let is_down = |button| unsafe { CGEventSourceButtonState(HARDWARE, button) };
    // With a button down a real mouse sends drags, and games may wait for those.
    let (kind, button) = if is_down(1) {
        (CGEventType::RightMouseDragged, CGMouseButton::Right)
    } else if is_down(0) {
        (CGEventType::LeftMouseDragged, CGMouseButton::Left)
    } else {
        (CGEventType::MouseMoved, CGMouseButton::Left)
    };
    autoreleasepool(|_| {
        // The pointer itself stays where it is. Games that hide it only look at the movement.
        let Ok(place) = CGEvent::new(source.clone()).map(|event| event.location()) else { return };
        if let Ok(event) = CGEvent::new_mouse_event(source.clone(), kind, place, button) {
            event.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, OURS);
            event.set_integer_value_field(EventField::MOUSE_EVENT_DELTA_X, dx);
            event.post(CGEventTapLocation::Session);
        }
    });
}

/// Space is down while this exists. Dropping it always lets go of the key.
struct SpaceDown<'a>(&'a CGEventSource);

impl<'a> SpaceDown<'a> {
    fn press(source: &'a CGEventSource) -> Self {
        let space = Self(source);
        space.send(true);
        space
    }

    fn send(&self, down: bool) {
        send_key(self.0, SPACE, down);
        show_changes(|state| state.tapping = down);
    }
}

impl Drop for SpaceDown<'_> {
    fn drop(&mut self) {
        self.send(false);
    }
}

/// Where our key presses come from. `None` if macOS will not make one.
fn key_source() -> Option<CGEventSource> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).ok()?;
    // By default macOS ignores the real keyboard for 0.25s after each fake key.
    // Turn that off, or WASD and letting go of space can get lost.
    // SAFETY: the source is valid for the whole call.
    unsafe { CGEventSourceSetLocalEventsSuppressionInterval(source.as_ptr().cast(), 0.0) };
    Some(source)
}

thread_local! {
    static STRAFE_SOURCE: Option<CGEventSource> = key_source();
    /// Watch the mouse, and the left button. Only ever filled in, and switched on and off, on
    /// the watching thread.
    static MOUSE: Watcher = const { Watcher::new() };
    static LEFT_BUTTON: Watcher = const { Watcher::new() };
}

/// An event tap that is only on while somebody needs it, so it costs nothing the rest of the
/// time.
struct Watcher {
    tap: RefCell<Option<CFMachPort>>,
    on: Cell<bool>,
}

impl Watcher {
    const fn new() -> Self {
        Self { tap: RefCell::new(None), on: Cell::new(false) }
    }

    /// Takes a new tap, and switches it off.
    fn set(&self, tap: Option<CFMachPort>) {
        self.tap.replace(tap);
        self.on.set(true); // new ones start switched on
        self.switch(false);
    }

    fn switch(&self, on: bool) {
        if self.on.replace(on) == on {
            return;
        }
        if let Some(tap) = &*self.tap.borrow() {
            // SAFETY: a valid event tap that lives as long as this thread uses it.
            unsafe { CGEventTapEnable(tap.as_concrete_TypeRef(), on) };
        }
    }
}

/// True if this is only news about the tap itself. If macOS switched it off because we were
/// slow, it goes on again if `wanted`.
fn is_about_the_tap(kind: CGEventType, watcher: &'static LocalKey<Watcher>, wanted: impl Fn() -> bool) -> bool {
    match kind {
        // We did that ourselves. Switching it off again here would call us again, forever.
        CGEventType::TapDisabledByUserInput => true,
        CGEventType::TapDisabledByTimeout => {
            watcher.with(|watcher| {
                watcher.on.set(false);
                watcher.switch(wanted());
            });
            true
        }
        _ => false,
    }
}

/// Changes the state, and updates the overlay if the game now sees something else.
fn show_changes<T>(change: impl FnOnce(&mut State) -> T) -> T {
    let (result, show, resize) = hop::update(|state| {
        let before = state.is_showing();
        let result = change(state);
        (result, state.has_news(Instant::now()), state.is_showing() != before)
    });
    if resize {
        window::refresh_soon(); // a replay needs more room than the keys alone
    }
    if show {
        overlay::redraw_soon();
    }
    result
}

/// Changes the state, then clicks, presses the strafe keys and moves the screen to match it. Sends
/// it all before letting anyone else change the state, so it goes out in the right order.
pub fn update<T>(change: impl FnOnce(&mut State) -> T) -> T {
    show_changes(|state| {
        let result = change(state);
        let dx = state.steer(Instant::now(), roll);
        STRAFE_SOURCE.with(|source| {
            for down in state.take_buttons() {
                if let Some(source) = source {
                    send_button(source, down);
                }
            }
            for (key, down) in state.strafe.changes() {
                if let Some(source) = source {
                    send_key(source, key, down);
                }
            }
            if let Some(source) = source
                && dx != 0
            {
                move_mouse(source, dx);
            }
        });
        result
    })
}

/// Keeps a strafe going while the user's hands are still. Sleeps when there is nothing to do.
pub fn steer_loop() {
    run_on_time();
    loop {
        let next = hop::wait_for_steer();
        thread::sleep(next.saturating_duration_since(Instant::now()));
        update(|_| ());
    }
}

/// Asks macOS to run this thread on time, even while a game is busy.
fn run_on_time() {
    // SAFETY: only changes the priority of the thread that calls it.
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0) };
}

/// Sends the taps. Sleeps until there is something to do, so it uses no CPU when idle.
pub fn hop_loop() {
    run_on_time();
    let source = key_source().expect("macOS would not create a key source");
    while let Some(tap) = hop::wait_for_tap() {
        let key = SpaceDown::press(&source);
        thread::sleep(hop::vary(tap.timing.down, tap.random, roll()));
        drop(key);
        thread::sleep(hop::vary(tap.timing.up, tap.random, roll()));
    }
}

/// A new random number from -1 to 1.
fn roll() -> f64 {
    // SAFETY: takes nothing and can be called from any thread.
    f64::from(unsafe { libc::arc4random() }) / f64::from(u32::MAX) * 2.0 - 1.0
}

fn on_event(kind: CGEventType, event: &CGEvent) -> CallbackResult {
    let field = |field| event.get_integer_value_field(field);
    if matches!(kind, CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput) {
        CFRunLoop::get_current().stop(); // so `watch` turns us back on
        return CallbackResult::Keep;
    }
    let ours = field(EventField::EVENT_SOURCE_USER_DATA) == OURS;
    let number = match kind {
        CGEventType::KeyDown | CGEventType::KeyUp => EventField::KEYBOARD_EVENT_KEYCODE,
        _ => EventField::MOUSE_EVENT_BUTTON_NUMBER,
    };
    let Ok(number) = u16::try_from(field(number)) else { return CallbackResult::Keep };
    let is_key = matches!(kind, CGEventType::KeyDown | CGEventType::KeyUp);
    let input = if is_key { Input::Key(number) } else { Input::Mouse(number) };
    if ours {
        // Ours can get here after a newer one from the user. Then it would leave the key stuck.
        let late = is_key && hop::state().is_too_late(input, matches!(kind, CGEventType::KeyDown));
        return if late { CallbackResult::Drop } else { CallbackResult::Keep };
    }

    if matches!(kind, CGEventType::OtherMouseDragged) {
        // The game never saw this button go down, so a "drag" would confuse it and the
        // camera could freeze. Turn it into a plain mouse move.
        if hop::state().owns(input) {
            event.set_type(CGEventType::MouseMoved);
        }
        return CallbackResult::Keep;
    }

    let (reply, changed) = update(|state| {
        let before = state.hopping();
        let reply = if matches!(kind, CGEventType::KeyDown | CGEventType::OtherMouseDown) {
            let repeat = is_key && field(EventField::KEYBOARD_EVENT_AUTOREPEAT) != 0;
            let command = event.get_flags().contains(CGEventFlags::CGEventFlagCommand);
            state.press(input, repeat, command)
        } else {
            state.release(input)
        };
        (reply, state.hopping() != before)
    });
    let (mouse, clicks) = {
        let state = hop::state();
        (state.wants_mouse(), state.wants_clicks())
    };
    MOUSE.with(|watcher| watcher.switch(mouse));
    LEFT_BUTTON.with(|watcher| watcher.switch(clicks));
    if reply == Reply::Picked {
        let configs = hop::state().configs.clone();
        settings::save(&configs);
    }
    if changed || reply == Reply::Picked {
        window::refresh_soon();
    }
    if reply == Reply::Pass { CallbackResult::Keep } else { CallbackResult::Drop }
}

fn on_mouse_move(kind: CGEventType, event: &CGEvent) {
    if is_about_the_tap(kind, &MOUSE, || hop::state().wants_mouse()) {
        return;
    }
    if event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA) == OURS {
        return;
    }
    let dx = event.get_integer_value_field(EventField::MOUSE_EVENT_DELTA_X);
    update(|state| state.mouse_moved(dx, Instant::now()));
    if !hop::state().wants_mouse() {
        MOUSE.with(|watcher| watcher.switch(false)); // the strafe is over
    }
}

/// Holds a click back until the user stands. Only while they move and want that.
fn on_left_button(kind: CGEventType, event: &CGEvent) -> CallbackResult {
    if is_about_the_tap(kind, &LEFT_BUTTON, || hop::state().wants_clicks())
        || event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA) == OURS
    {
        return CallbackResult::Keep;
    }
    let hide = match kind {
        CGEventType::LeftMouseDown => update(|state| state.hold_click(Instant::now())),
        CGEventType::LeftMouseUp => update(|state| state.let_go_click(Instant::now())),
        _ => {
            // The game does not know about the button yet, so a "drag" would confuse it.
            if hop::state().holds_click() {
                event.set_type(CGEventType::MouseMoved);
            }
            return CallbackResult::Keep;
        }
    };
    if !hop::state().wants_clicks() {
        LEFT_BUTTON.with(|watcher| watcher.switch(false));
    }
    if hide { CallbackResult::Drop } else { CallbackResult::Keep }
}

/// Only for the overlay. These are rare, so watching them all the time costs nothing.
fn on_click(kind: CGEventType) {
    match kind {
        CGEventType::LeftMouseDown => update(|state| state.click(0, true)),
        CGEventType::LeftMouseUp => update(|state| state.click(0, false)),
        CGEventType::RightMouseDown => update(|state| state.click(1, true)),
        CGEventType::RightMouseUp => update(|state| state.click(1, false)),
        // macOS switched us off, so let `watch` turn us back on.
        _ => CFRunLoop::get_current().stop(),
    }
}

/// Watches keys for as long as the app runs. Waits for the permission if it is missing.
pub fn watch_loop() {
    run_on_time();
    loop {
        if has_permission(false) {
            watch();
        }
        thread::sleep(Duration::from_secs(1));
    }
}

/// Returns only if macOS will not let us watch, or stops letting us.
fn watch() {
    let tap = CGEventTap::new(
        CGEventTapLocation::Session,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        vec![
            CGEventType::KeyDown,
            CGEventType::KeyUp,
            CGEventType::OtherMouseDown,
            CGEventType::OtherMouseUp,
            CGEventType::OtherMouseDragged,
        ],
        |_, kind, event| autoreleasepool(|_| on_event(kind, event)),
    );
    let Ok(tap) = tap else { return };
    let Ok(source) = tap.mach_port().create_runloop_source(0) else { return };
    // SAFETY: a constant string that is always valid.
    CFRunLoop::get_current().add_source(&source, unsafe { kCFRunLoopCommonModes });
    // This one only listens, so it can never slow the mouse down.
    let mouse = CGEventTap::new(
        CGEventTapLocation::Session,
        CGEventTapPlacement::TailAppendEventTap,
        CGEventTapOptions::ListenOnly,
        vec![
            CGEventType::MouseMoved,
            CGEventType::LeftMouseDragged,
            CGEventType::RightMouseDragged,
            CGEventType::OtherMouseDragged,
        ],
        |_, kind, event| {
            autoreleasepool(|_| on_mouse_move(kind, event));
            CallbackResult::Keep
        },
    );
    let Ok(mouse) = mouse else { return };
    let Ok(mouse_source) = mouse.mach_port().create_runloop_source(0) else { return };
    // SAFETY: a constant string that is always valid.
    CFRunLoop::get_current().add_source(&mouse_source, unsafe { kCFRunLoopCommonModes });
    let clicks = CGEventTap::new(
        CGEventTapLocation::Session,
        CGEventTapPlacement::TailAppendEventTap,
        CGEventTapOptions::ListenOnly,
        vec![
            CGEventType::LeftMouseDown,
            CGEventType::LeftMouseUp,
            CGEventType::RightMouseDown,
            CGEventType::RightMouseUp,
        ],
        |_, kind, _| {
            autoreleasepool(|_| on_click(kind));
            CallbackResult::Keep
        },
    );
    let Ok(clicks) = clicks else { return };
    let Ok(clicks_source) = clicks.mach_port().create_runloop_source(0) else { return };
    // SAFETY: a constant string that is always valid.
    CFRunLoop::get_current().add_source(&clicks_source, unsafe { kCFRunLoopCommonModes });
    let left = CGEventTap::new(
        CGEventTapLocation::Session,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        vec![CGEventType::LeftMouseDown, CGEventType::LeftMouseUp, CGEventType::LeftMouseDragged],
        |_, kind, event| autoreleasepool(|_| on_left_button(kind, event)),
    );
    let Ok(left) = left else { return };
    let Ok(left_source) = left.mach_port().create_runloop_source(0) else { return };
    // SAFETY: a constant string that is always valid.
    CFRunLoop::get_current().add_source(&left_source, unsafe { kCFRunLoopCommonModes });
    MOUSE.with(|watcher| watcher.set(Some(mouse.mach_port().clone())));
    LEFT_BUTTON.with(|watcher| watcher.set(Some(left.mach_port().clone())));

    set_ready(true);
    while has_permission(false) {
        tap.enable();
        clicks.enable();
        // macOS switches us off if a busy Mac makes us answer too late. Keys may have gone
        // up since then, but the ones still down should keep working.
        update(|state| state.recheck(is_really_down));
        window::refresh_soon();
        CFRunLoop::run_current(); // returns only when macOS switches the tap off
    }
    update(|state| state.stop());
    MOUSE.with(|watcher| watcher.set(None));
    LEFT_BUTTON.with(|watcher| watcher.set(None));
    set_ready(false);
}

/// Whether the user's finger is on it right now. Our own taps do not count.
fn is_really_down(input: Input) -> bool {
    // SAFETY: both only read the state of a key or button.
    unsafe {
        match input {
            Input::Key(code) => CGEventSourceKeyState(HARDWARE, code),
            Input::Mouse(button) => CGEventSourceButtonState(HARDWARE, button.into()),
        }
    }
}

fn set_ready(ready: bool) {
    hop::update(|state| state.ready = ready);
    window::refresh_soon();
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: CFStringRef;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
    fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
    fn CGEventSourceSetLocalEventsSuppressionInterval(source: *mut c_void, seconds: f64);
}

/// Checks for the Accessibility permission. With `ask`, macOS asks the user if it is missing.
pub fn has_permission(ask: bool) -> bool {
    // SAFETY: the key is a valid constant string, and the dictionary outlives the call.
    unsafe {
        let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::from(ask))]);
        AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef())
    }
}

/// The name to show for a key or button.
pub fn name(input: Input) -> String {
    // Letter keys sit in this odd order on every Mac. Names follow the US layout.
    const PLAIN: &[u8; 51] = b"ASDFHGZXCV\0BQWERYT123465=97-80]OU[IP\0LJ'K;\\,/NM.\0\0`";
    let code = match input {
        Input::Mouse(button) => return format!("Mouse {}", button + 1),
        Input::Key(code) => code,
    };
    let special = match code {
        36 => "Return",
        48 => "Tab",
        51 => "Delete",
        117 => "Forward Delete",
        115 => "Home",
        119 => "End",
        116 => "Page Up",
        121 => "Page Down",
        123 => "Left Arrow",
        124 => "Right Arrow",
        125 => "Down Arrow",
        126 => "Up Arrow",
        122 => "F1",
        120 => "F2",
        99 => "F3",
        118 => "F4",
        96 => "F5",
        97 => "F6",
        98 => "F7",
        100 => "F8",
        101 => "F9",
        109 => "F10",
        103 => "F11",
        111 => "F12",
        _ => "",
    };
    if !special.is_empty() {
        return special.to_owned();
    }
    match PLAIN.get(usize::from(code)) {
        Some(&letter) if letter != 0 => char::from(letter).to_string(),
        _ => format!("Key {code}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for (input, expected) in [
            (Input::Mouse(3), "Mouse 4"),
            (Input::Key(0), "A"),
            (Input::Key(3), "F"),
            (Input::Key(12), "Q"),
            (Input::Key(14), "E"),
            (Input::Key(29), "0"),
            (Input::Key(37), "L"),
            (Input::Key(46), "M"),
            (Input::Key(47), "."),
            (Input::Key(50), "`"),
            (Input::Key(122), "F1"),
            (Input::Key(105), "Key 105"),
        ] {
            assert_eq!(name(input), expected);
        }
    }
}
