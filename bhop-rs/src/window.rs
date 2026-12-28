//! The app's window and menus.

use std::cell::{OnceCell, RefCell};
use std::time::Instant;

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertFirstButtonReturn, NSApplication, NSApplicationDelegate,
    NSBackingStoreType, NSButton, NSColor, NSColorSpace, NSColorWell, NSColorWellStyle, NSControlStateValueOff, NSControlStateValueOn, NSFont, NSImage,
    NSLayoutAttribute, NSLayoutConstraint, NSLayoutConstraintOrientation, NSMenu, NSMenuItem,
    NSPopUpButton, NSSegmentDistribution, NSSegmentedControl, NSSlider, NSStackView, NSSwitch,
    NSTextAlignment, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectView, NSWindow,
    NSWindowDelegate, NSWindowStyleMask, NSWindowTitleVisibility, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSEdgeInsets, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize,
    NSString, NSURL, ns_string,
};

use crate::configs::Configs;
use crate::controls::*;
use crate::hop::{
    self, ANGLES, CUSTOM, Input, MAX_BUTTONS, MAX_FILTER, MAX_MS, MAX_RANDOM, MIN_MS, Measure, Mode, PRESETS, Pick,
    SWINGS, Settings, Timing,
};
use crate::learn::{Lesson, PAGES, SPEEDS, WAYS};
use crate::look::{LIMITS, Look, SIZES, SOLID};
use crate::overlay::{self, Keycaps, Kind};
use crate::pictures::{Trail, Weave};
use crate::strafe::{self, Turn};
use crate::{finish_hopping, keys, settings};

const WIDTH: f64 = 420.0;
const MARGIN: f64 = 24.0;
const INNER: f64 = WIDTH - 2.0 * MARGIN;
/// The switch or X at the end of each hop button row, so everything lines up.
const LAST_COLUMN: f64 = 54.0;
/// Menu items that are not configs. Configs use their place in the list.
const RENAME: isize = -1;
const DELETE: isize = -2;
const PERMISSION_PAGE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

/// The parts of the window that change.
struct Parts {
    window: Retained<NSWindow>,
    tabs: Retained<NSSegmentedControl>,
    /// What shows on each tab: Hop, Strafe, Visual and Learn.
    pages: [Vec<Retained<NSView>>; 4],
    strafe: StrafeTab,
    visual: VisualTab,
    learn: LearnTab,
    trail: Retained<Trail>,
    rate: Retained<NSTextField>,
    dot: Retained<NSTextField>,
    status: Retained<NSTextField>,
    allow: Retained<NSButton>,
    config: Retained<NSPopUpButton>,
    /// The config names now in the menu.
    names: RefCell<Vec<String>>,
    speed: Retained<NSSegmentedControl>,
    press: Slider,
    gap: Slider,
    random: Slider,
    add: Retained<NSButton>,
    space_switch: Retained<NSSwitch>,
    space_mode: Retained<NSSegmentedControl>,
    /// One row for each hop button the user added.
    list: Retained<NSStackView>,
    rows: RefCell<Vec<ButtonRow>>,
    hint: Retained<NSTextField>,
}

/// The first tab that is about the overlay.
const VISUAL: isize = 2;

/// The place of the last tab.
const LEARN: isize = 3;

struct LearnTab {
    picture: Retained<Keycaps>,
    switch: Retained<NSSwitch>,
    /// Simple or Advanced
    level: Retained<NSSegmentedControl>,
    heading: Retained<NSTextField>,
    text: Retained<NSTextField>,
    /// Only for Advanced.
    ways: Retained<NSStackView>,
    from: Retained<NSPopUpButton>,
    to: Retained<NSPopUpButton>,
    /// Who hops: Bhop or the user.
    hop: Retained<NSSegmentedControl>,
    hop_hint: Retained<NSTextField>,
    speed: Slider,
    /// The key that shows it, and the one for the next.
    keys: [Retained<NSButton>; 2],
}

struct VisualTab {
    picture: Retained<Keycaps>,
    switch: Retained<NSSwitch>,
    size: Slider,
    solid: Slider,
    color: Retained<NSColorWell>,
    space: Retained<NSSwitch>,
    mouse: Retained<NSSwitch>,
    direction: Retained<NSSwitch>,
    speed: Retained<NSSwitch>,
    limit: Slider,
    mistakes: Retained<NSSwitch>,
    mistake_color: Retained<NSColorWell>,
}

struct StrafeTab {
    title: Retained<NSTextField>,
    switch: Retained<NSSwitch>,
    /// Who moves the screen: the user or Bhop.
    mover: Retained<NSSegmentedControl>,
    /// The keys the user can change, one for each direction.
    keys: Vec<Retained<NSButton>>,
    hint: Retained<NSTextField>,
    filter: Slider,
    /// What only shows when Bhop moves the screen.
    auto: Retained<NSStackView>,
    angle: Slider,
    swings: Slider,
    natural: Retained<NSSwitch>,
    full_turn: Retained<NSTextField>,
    measure: Retained<NSButton>,
    measure_hint: Retained<NSTextField>,
}

struct ButtonRow {
    input: Input,
    view: Retained<NSStackView>,
    mode: Retained<NSSegmentedControl>,
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = OnceCell<Parts>]
    struct Controller;

    impl Controller {
        #[unsafe(method(tabPicked:))]
        fn tab_picked(&self, _sender: &NSSegmentedControl) {
            hop::update(|state| state.picking = None);
            self.show_tab();
            self.refresh();
        }

        #[unsafe(method(configPicked:))]
        fn config_picked(&self, sender: &NSPopUpButton) {
            let name = hop::state().configs.name().to_owned();
            let picked = sender.selectedItem().map(|item| item.tag());
            self.refresh(); // so the menu says the config's name, not "Rename…"
            match picked {
                Some(RENAME) => {
                    if let Some(name) = ask_name("Rename config", "Rename", &name, self.mtm()) {
                        self.change_configs(|configs| configs.rename(&name));
                    }
                }
                Some(DELETE) => {
                    if confirm_delete(&name, self.mtm()) {
                        self.change_configs(Configs::remove);
                    }
                }
                Some(index) => {
                    self.change_configs(|configs| configs.select(index.try_into().unwrap_or(0)));
                }
                None => {}
            }
        }

        #[unsafe(method(newConfig:))]
        fn new_config(&self, _sender: &NSButton) {
            if let Some(name) = ask_name("New config", "Create", "", self.mtm()) {
                self.change_configs(|configs| configs.add(&name));
            }
        }

        #[unsafe(method(speedPicked:))]
        fn speed_picked(&self, sender: &NSSegmentedControl) {
            let speed = usize::try_from(sender.selectedSegment()).unwrap_or(CUSTOM);
            self.change(|settings| settings.speed = speed);
        }

        #[unsafe(method(sliderMoved:))]
        fn slider_moved(&self, _sender: &NSSlider) {
            let parts = self.parts();
            let custom = Timing { down: parts.press.amount(), up: parts.gap.amount() };
            self.change(|settings| {
                settings.speed = CUSTOM;
                settings.custom = custom;
            });
        }

        #[unsafe(method(randomMoved:))]
        fn random_moved(&self, _sender: &NSSlider) {
            let random = self.parts().random.amount();
            self.change(|settings| settings.random = random);
        }

        #[unsafe(method(addButton:))]
        fn add_button(&self, _sender: &NSButton) {
            toggle_pick(Pick::HopButton);
            self.refresh();
        }

        // In the next two, the control's tag says which row it is in.
        #[unsafe(method(removeButton:))]
        fn remove_button(&self, sender: &NSButton) {
            let row = usize::try_from(sender.tag()).unwrap_or(usize::MAX);
            self.change(|settings| {
                if row < settings.buttons.len() {
                    settings.buttons.remove(row);
                }
            });
        }

        #[unsafe(method(buttonModePicked:))]
        fn button_mode_picked(&self, sender: &NSSegmentedControl) {
            let row = usize::try_from(sender.tag()).unwrap_or(usize::MAX);
            self.change(|settings| {
                if let Some(button) = settings.buttons.get_mut(row) {
                    button.1 = picked_mode(sender);
                }
            });
        }

        #[unsafe(method(spaceModePicked:))]
        fn space_mode_picked(&self, sender: &NSSegmentedControl) {
            self.change(|settings| settings.space_mode = picked_mode(sender));
        }

        #[unsafe(method(spaceSwitched:))]
        fn space_switched(&self, sender: &NSSwitch) {
            let on = sender.state() == NSControlStateValueOn;
            self.change(|settings| settings.space_on = on);
        }

        #[unsafe(method(strafeSwitched:))]
        fn strafe_switched(&self, sender: &NSSwitch) {
            let on = sender.state() == NSControlStateValueOn;
            self.change(|settings| settings.strafe_on = on);
        }

        /// The button's tag says which direction it is for.
        #[unsafe(method(pickStrafeKey:))]
        fn pick_strafe_key(&self, sender: &NSButton) {
            toggle_pick(Pick::StrafeKey(usize::try_from(sender.tag()).unwrap_or(0)));
            self.refresh();
        }

        #[unsafe(method(filterMoved:))]
        fn filter_moved(&self, _sender: &NSSlider) {
            let filter = self.parts().strafe.filter.amount();
            self.change(|settings| settings.strafe_filter = filter);
        }

        #[unsafe(method(moverPicked:))]
        fn mover_picked(&self, sender: &NSSegmentedControl) {
            let auto = sender.selectedSegment() == 1;
            self.change(|settings| settings.strafe_auto = auto);
        }

        #[unsafe(method(swingMoved:))]
        fn swing_moved(&self, _sender: &NSSlider) {
            let strafe = &self.parts().strafe;
            let (angle, swings) = (strafe.angle.amount(), strafe.swings.amount());
            self.change(|settings| {
                settings.strafe_angle = angle;
                settings.strafe_swings = swings;
            });
        }

        #[unsafe(method(naturalSwitched:))]
        fn natural_switched(&self, sender: &NSSwitch) {
            let on = sender.state() == NSControlStateValueOn;
            self.change(|settings| settings.strafe_natural = on);
        }

        #[unsafe(method(measureTurn:))]
        fn measure_turn(&self, _sender: &NSButton) {
            hop::update(|state| {
                state.measure = if state.measure == Measure::Off { Measure::Ready } else { Measure::Off };
            });
            self.refresh();
        }

        /// Any control on the Visual tab changed, so read them all.
        #[unsafe(method(lookChanged:))]
        fn look_changed(&self, _sender: &AnyObject) {
            let visual = &self.parts().visual;
            let is_on = |switch: &NSSwitch| switch.state() == NSControlStateValueOn;
            self.change_look(|look| {
                look.on = is_on(&visual.switch);
                look.size = visual.size.amount();
                look.solid = visual.solid.amount();
                look.color = number_of(&visual.color.color()).unwrap_or(look.color);
                look.space = is_on(&visual.space);
                look.mouse = is_on(&visual.mouse);
                look.direction = is_on(&visual.direction);
                look.speed = is_on(&visual.speed);
                look.limit = visual.limit.amount();
                look.mistakes = is_on(&visual.mistakes);
                look.mistake_color = number_of(&visual.mistake_color.color()).unwrap_or(look.mistake_color);
            });
        }

        /// The button's tag says which way: 1 is left to right, 2 is up and down, 3 is both.
        #[unsafe(method(centerKeys:))]
        fn center_keys(&self, sender: &NSButton) {
            let tag = sender.tag();
            let mtm = self.mtm();
            self.change_look(|look| look.place = Some(overlay::centered(look, tag & 1 != 0, tag & 2 != 0, mtm)));
        }

        /// Any control on the Learn tab changed, so read them all.
        #[unsafe(method(lessonChanged:))]
        fn lesson_changed(&self, _sender: &AnyObject) {
            let learn = &self.parts().learn;
            let way = |menu: &NSPopUpButton| usize::try_from(menu.indexOfSelectedItem()).unwrap_or(0);
            self.change_lesson(|lesson| {
                lesson.on = learn.switch.state() == NSControlStateValueOn;
                lesson.advanced = learn.level.selectedSegment() == 1;
                lesson.by_hand = learn.hop.selectedSegment() == 1;
                lesson.from = way(&learn.from);
                lesson.to = way(&learn.to);
                lesson.speed = learn.speed.amount();
            });
        }

        /// The button's tag says where to go: 1 is on, -1 is back.
        #[unsafe(method(turnPage:))]
        fn turn_page(&self, sender: &NSButton) {
            self.change_lesson(if sender.tag() > 0 { Lesson::next } else { Lesson::back });
        }

        #[unsafe(method(showMove:))]
        fn show_move(&self, _sender: &NSButton) {
            keys::update(|state| state.show_move(Instant::now()));
        }

        /// The button's tag says which of the two keys it is for.
        #[unsafe(method(pickLessonKey:))]
        fn pick_lesson_key(&self, sender: &NSButton) {
            toggle_pick(Pick::LessonKey(usize::try_from(sender.tag()).unwrap_or(0)));
            self.refresh();
        }

        #[unsafe(method(openPermission:))]
        fn open_permission(&self, _sender: &NSButton) {
            if let Some(url) = NSURL::URLWithString(&NSString::from_str(PERMISSION_PAGE)) {
                NSWorkspace::sharedWorkspace().openURL(&url);
            }
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
        /// The red button quits, so Bhop never keeps running out of sight.
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn quit_when_closed(&self, _app: &NSApplication) -> bool {
            true
        }

        #[unsafe(method(applicationDidBecomeActive:))]
        fn become_active(&self, _note: &NSNotification) {
            self.refresh();
        }

        #[unsafe(method(applicationDidResignActive:))]
        fn resign_active(&self, _note: &NSNotification) {
            hop::update(|state| state.picking = None);
            self.refresh();
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _note: &NSNotification) {
            finish_hopping();
        }
    }

    /// Only the overlay tells us about its movements.
    unsafe impl NSWindowDelegate for Controller {
        #[unsafe(method(windowDidMove:))]
        fn overlay_moved(&self, _note: &NSNotification) {
            let (look, showing) = {
                let state = hop::state();
                (state.look.clone(), state.is_showing())
            };
            if let Some(place) = overlay::dragged_to(&look, showing) {
                self.change_look(|look| look.place = Some(place));
            }
        }
    }
);

impl Controller {
    fn parts(&self) -> &Parts {
        self.ivars().get().expect("the window is built before anything can use it")
    }

    /// Changes the current config's settings.
    fn change(&self, change: impl FnOnce(&mut Settings)) {
        self.change_configs(|configs| change(configs.settings_mut()));
    }

    /// Changes the configs, saves them, and shows the result.
    fn change_configs(&self, change: impl FnOnce(&mut Configs)) {
        let saved = keys::update(|state| {
            state.stop();
            change(&mut state.configs);
            state.configs.clone()
        });
        settings::save(&saved);
        self.refresh();
    }

    /// Changes the lesson, saves it, and shows the result. Something else to learn also stops
    /// the replay of the old one.
    fn change_lesson(&self, change: impl FnOnce(&mut Lesson)) {
        let lesson = keys::update(|state| {
            let old = (state.lesson.steps(), state.lesson.by_hand);
            change(&mut state.lesson);
            if (state.lesson.steps(), state.lesson.by_hand) != old {
                state.stop_showing();
            }
            state.lesson.clone()
        });
        settings::save_lesson(&lesson);
        self.refresh();
    }

    /// Changes the overlay, saves it, and shows the result.
    fn change_look(&self, change: impl FnOnce(&mut Look)) {
        let look = hop::update(|state| {
            change(&mut state.look);
            state.look.clone()
        });
        settings::save_look(&look);
        self.show_look(&look);
    }

    /// Makes the overlay and the Visual tab match the current state.
    fn show_look(&self, look: &Look) {
        let parts = self.parts();
        let visual = &parts.visual;
        let on_off = |on| if on { NSControlStateValueOn } else { NSControlStateValueOff };
        visual.switch.setState(on_off(look.on));
        visual.size.show(look.size, &format!("{}%", look.size * 100 / Look::default().size));
        visual.solid.show(look.solid, &format!("{}%", look.solid));
        visual.space.setState(on_off(look.space));
        visual.mouse.setState(on_off(look.mouse));
        visual.direction.setState(on_off(look.direction));
        visual.speed.setState(on_off(look.speed));
        visual.limit.show(look.limit, &format!("{}%", look.limit));
        visual.mistakes.setState(on_off(look.mistakes));
        for (well, color) in [(&visual.color, look.color), (&visual.mistake_color, look.mistake_color)] {
            if number_of(&well.color()) != Some(color) {
                well.setColor(&overlay::rgb(color));
            }
        }
        let (showing, in_game) = {
            let state = hop::state();
            (state.is_showing(), state.in_game)
        };
        let app = NSApplication::sharedApplication(self.mtm());
        let preview = app.isActive() && parts.tabs.selectedSegment() == VISUAL;
        overlay::update(look, showing, in_game, preview, self.mtm());
        visual.picture.refresh();
        parts.learn.picture.refresh();
    }

    fn show_lesson(&self, lesson: &Lesson, ready: bool, picking: Option<Pick>) {
        let learn = &self.parts().learn;
        let text = |field: &NSTextField, text: &str| field.setStringValue(&NSString::from_str(text));
        learn.switch.setState(if lesson.on { NSControlStateValueOn } else { NSControlStateValueOff });
        learn.level.setSelectedSegment(isize::from(lesson.advanced));
        let old = (learn.ways.isHidden(), learn.text.stringValue().to_string());
        if lesson.advanced {
            text(&learn.heading, "Change direction");
            text(&learn.text, if lesson.from == lesson.to { SAME_WAY } else { NEW_WAY });
        } else {
            let page = &PAGES[lesson.page];
            text(&learn.heading, &format!("{} of {}: {}", lesson.page + 1, PAGES.len(), page.title));
            text(&learn.text, page.text);
        }
        learn.ways.setHidden(!lesson.advanced);
        learn.from.selectItemAtIndex(lesson.from as isize);
        learn.to.selectItemAtIndex(lesson.to as isize);
        learn.hop.setSelectedSegment(isize::from(lesson.by_hand));
        let hop_hint = if lesson.by_hand {
            "Tap Space yourself, each time you land. Bhop won't help."
        } else {
            "Hold Space, and Bhop hops for you."
        };
        text(&learn.hop_hint, hop_hint);
        learn.speed.show(lesson.speed, &format!("{}%", lesson.speed));
        for (job, (button, key)) in learn.keys.iter().zip(lesson.keys).enumerate() {
            let waiting = picking == Some(Pick::LessonKey(job));
            let title = if waiting { "Press a key".to_owned() } else { keys::name(key) };
            button.setTitle(&NSString::from_str(&title));
            button.setEnabled(ready);
        }
        if old != (learn.ways.isHidden(), learn.text.stringValue().to_string()) {
            fit(&self.parts().window);
        }
    }

    /// Makes the window match the current state.
    fn refresh(&self) {
        let look = hop::state().look.clone();
        self.show_look(&look);
        let (configs, ready, in_game, hopping, picking, measure) = {
            let s = hop::state();
            (s.configs.clone(), s.ready, s.in_game, s.hopping(), s.picking, s.measure)
        };
        let now = configs.settings();
        let parts = self.parts();
        let lesson = hop::state().lesson.clone();
        self.show_lesson(&lesson, ready, picking);
        self.show_configs(&configs);
        let timing = now.timing();
        let text = |field: &NSTextField, text: &str| field.setStringValue(&NSString::from_str(text));

        let rate = 1000.0 / f64::from(timing.down + timing.up);
        let about = if now.random > 0 { "About " } else { "" };
        text(&parts.rate, &format!("{about}{rate:.0} hops a second"));
        parts.trail.setNeedsDisplay(true);

        let (status, color) = if !ready {
            ("Turn on Bhop in Accessibility", NSColor::systemOrangeColor())
        } else if hopping {
            ("Hopping", NSColor::systemGreenColor())
        } else if in_game {
            ("Ready", NSColor::systemGreenColor())
        } else {
            ("Works when Roblox is in front", NSColor::tertiaryLabelColor())
        };
        text(&parts.status, status);
        parts.dot.setTextColor(Some(&color));
        parts.allow.setHidden(ready);

        parts.speed.setSelectedSegment(now.speed as isize);
        parts.press.show(timing.down, &format!("{} ms", timing.down));
        parts.gap.show(timing.up, &format!("{} ms", timing.up));
        let random = if now.random > 0 { format!("±{}%", now.random) } else { "Off".to_owned() };
        parts.random.show(now.random, &random);

        let on_off = |on| if on { NSControlStateValueOn } else { NSControlStateValueOff };
        parts.space_switch.setState(on_off(now.space_on));
        parts.space_mode.setEnabled(now.space_on);
        show_mode(&parts.space_mode, now.space_mode);
        self.show_buttons(&now.buttons);

        let adding = picking == Some(Pick::HopButton);
        parts.add.setTitle(if adding { ns_string!("Cancel") } else { ns_string!("Add button") });
        parts.add.setEnabled(ready && (adding || now.buttons.len() < MAX_BUTTONS));
        text(
            &parts.hint,
            if adding {
                "Press the key or mouse button you want to add."
            } else {
                "Toggle: press to start, press again to stop."
            },
        );

        let strafe = &parts.strafe;
        text(&strafe.title, if now.strafe_auto { "Strafe for you" } else { "Strafe with your mouse" });
        strafe.switch.setState(on_off(now.strafe_on));
        strafe.mover.setSelectedSegment(isize::from(now.strafe_auto));
        for (direction, (button, key)) in strafe.keys.iter().zip(now.strafe_keys).enumerate() {
            let waiting = picking == Some(Pick::StrafeKey(direction));
            let title = if waiting { "Press a key".to_owned() } else { keys::name(key) };
            button.setTitle(&NSString::from_str(&title));
            button.setEnabled(ready);
        }
        text(
            &strafe.hint,
            if matches!(picking, Some(Pick::StrafeKey(_))) {
                "Pick one that isn't a hop button. Esc keeps the old one."
            } else if now.strafe_auto {
                "Hold one while you hop. Your mouse still aims."
            } else {
                "Hold two keys at once to strafe at 45°."
            },
        );
        strafe.filter.show(now.strafe_filter, &format!("{} px", now.strafe_filter));
        if strafe.auto.isHidden() == now.strafe_auto {
            strafe.auto.setHidden(!now.strafe_auto);
            strafe.filter.row.setHidden(now.strafe_auto);
            fit(&parts.window);
        }
        strafe.angle.show(now.strafe_angle, &format!("±{}°", now.strafe_angle));
        strafe.swings.show(now.strafe_swings, &format!("{} a sec", now.strafe_swings));
        strafe.natural.setState(on_off(now.strafe_natural));

        let forward = keys::name(now.strafe_keys[0]);
        text(&strafe.full_turn, &format!("{} px", now.full_turn));
        strafe.measure.setTitle(if measure == Measure::Off { ns_string!("Measure") } else { ns_string!("Cancel") });
        strafe.measure.setEnabled(ready);
        text(
            &strafe.measure_hint,
            &match measure {
                Measure::Off => "How far your mouse goes to turn all the way around.".to_owned(),
                _ => format!("In the game: hold {forward}, turn one full circle, let go."),
            },
        );
    }

    /// Shows what belongs to the picked tab and hides the rest.
    fn show_tab(&self) {
        let parts = self.parts();
        for view in parts.pages.iter().flatten() {
            view.setHidden(true);
        }
        for view in &parts.pages[usize::try_from(parts.tabs.selectedSegment()).unwrap_or(0)] {
            view.setHidden(false);
        }
        fit(&parts.window);
    }

    fn show_configs(&self, configs: &Configs) {
        let parts = self.parts();
        let mut names = parts.names.borrow_mut();
        if !names.iter().eq(configs.list().iter().map(|config| &config.name)) {
            *names = configs.list().iter().map(|config| config.name.clone()).collect();
            let menu = NSMenu::new(self.mtm());
            menu.setAutoenablesItems(false);
            let add = |title: &str, tag: isize| {
                let item = NSMenuItem::new(self.mtm());
                item.setTitle(&NSString::from_str(title));
                item.setTag(tag);
                menu.addItem(&item);
                item
            };
            for (index, name) in names.iter().enumerate() {
                add(name, index as isize);
            }
            menu.addItem(&NSMenuItem::separatorItem(self.mtm()));
            add("Rename…", RENAME);
            add("Delete…", DELETE).setEnabled(names.len() > 1);
            parts.config.setMenu(Some(&menu));
        }
        parts.config.selectItemAtIndex(configs.current() as isize);
    }

    /// Makes the rows match the user's hop buttons. Rebuilds them only if one came or went.
    fn show_buttons(&self, buttons: &[(Input, Mode)]) {
        let parts = self.parts();
        let mut rows = parts.rows.borrow_mut();
        if !rows.iter().map(|row| row.input).eq(buttons.iter().map(|button| button.0)) {
            for row in rows.drain(..) {
                row.view.removeFromSuperview();
            }
            for (tag, &(input, _)) in buttons.iter().enumerate() {
                let row = button_row(input, tag as isize, self, self.mtm());
                parts.list.addArrangedSubview(&row.view);
                rows.push(row);
            }
            parts.list.setHidden(rows.is_empty());
            fit(&parts.window);
        }
        for (row, button) in rows.iter().zip(buttons) {
            show_mode(&row.mode, button.1);
        }
    }
}

/// Asks for a config name. `None` means Cancel.
fn ask_name(title: &str, button: &str, name: &str, mtm: MainThreadMarker) -> Option<String> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(ns_string!("It keeps its own speed, buttons and strafe keys."));
    alert.addButtonWithTitle(&NSString::from_str(button));
    alert.addButtonWithTitle(ns_string!("Cancel"));
    let field = NSTextField::textFieldWithString(&NSString::from_str(name), mtm);
    field.setFrame(NSRect::new(NSPoint::ZERO, NSSize::new(230.0, 24.0)));
    field.setPlaceholderString(Some(ns_string!("Name")));
    field.setAccessibilityLabel(Some(ns_string!("Config name")));
    alert.setAccessoryView(Some(&field));
    alert.window().setInitialFirstResponder(Some(&field));
    (alert.runModal() == NSAlertFirstButtonReturn).then(|| field.stringValue().to_string())
}

fn confirm_delete(name: &str, mtm: MainThreadMarker) -> bool {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(&format!("Delete “{name}”?")));
    alert.setInformativeText(ns_string!("You can't get it back."));
    alert.addButtonWithTitle(ns_string!("Delete")).setHasDestructiveAction(true);
    alert.addButtonWithTitle(ns_string!("Cancel"));
    alert.runModal() == NSAlertFirstButtonReturn
}

/// Starts waiting for a key, or stops if we were already waiting for this one.
fn toggle_pick(pick: Pick) {
    hop::update(|state| state.picking = if state.picking == Some(pick) { None } else { Some(pick) });
}

fn picked_mode(control: &NSSegmentedControl) -> Mode {
    if control.selectedSegment() == 1 { Mode::Toggle } else { Mode::Hold }
}

fn show_mode(control: &NSSegmentedControl, mode: Mode) {
    control.setSelectedSegment(isize::from(mode == Mode::Toggle));
}

/// Makes the window exactly as tall as what is in it. The top edge stays put.
fn fit(window: &NSWindow) {
    let Some(content) = window.contentView() else { return };
    content.layoutSubtreeIfNeeded(); // or the size is a little off the first time
    let old = window.frame();
    let mut new = window.frameRectForContentRect(NSRect::new(NSPoint::ZERO, content.fittingSize()));
    new.origin = NSPoint::new(old.origin.x, old.origin.y + old.size.height - new.size.height);
    window.setFrame_display(new, true);
}

thread_local! {
    /// Only ever filled in on the main thread.
    static CONTROLLER: OnceCell<Retained<Controller>> = const { OnceCell::new() };
}

/// Updates the window. Safe to call from any thread.
pub fn refresh_soon() {
    DispatchQueue::main().exec_async(|| {
        CONTROLLER.with(|controller| {
            if let Some(controller) = controller.get() {
                controller.refresh();
            }
        });
    });
}

/// Shows the replay in the window as it goes on. Only on the main thread.
pub fn redraw_picture() {
    CONTROLLER.with(|controller| {
        if let Some(parts) = controller.get().and_then(|controller| controller.ivars().get())
            && parts.tabs.selectedSegment() == LEARN
        {
            parts.learn.picture.catch_up();
        }
    });
}

/// Builds the window and shows it.
pub fn open(app: &NSApplication, mtm: MainThreadMarker) {
    let controller = Controller::alloc(mtm).set_ivars(OnceCell::new());
    // SAFETY: NSObject's init takes nothing and is always fine to call.
    let controller: Retained<Controller> = unsafe { msg_send![super(controller), init] };
    let parts = build(&controller, mtm);
    let window = parts.window.clone();
    assert!(controller.ivars().set(parts).is_ok(), "the window is only built once");
    controller.show_tab();
    controller.refresh();

    app.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    overlay::create(ProtocolObject::from_ref(&*controller), mtm);
    add_menus(app, mtm);
    CONTROLLER.with(|slot| assert!(slot.set(controller).is_ok(), "open is only called once"));

    window.center();
    window.setFrameAutosaveName(ns_string!("Bhop"));
    fit(&window);
    window.makeKeyAndOrderFront(None);
    app.activate();
}

fn build(controller: &Controller, mtm: MainThreadMarker) -> Parts {
    let tabs = segments(&["Hop", "Strafe", "Visual", "Learn"], sel!(tabPicked:), controller, mtm);
    tabs.setSegmentDistribution(NSSegmentDistribution::FillEqually);
    tabs.setSelectedSegment(0);
    tabs.setAccessibilityLabel(Some(ns_string!("Tab")));

    let trail = Trail::new(mtm);
    let rate = label(ns_string!(""), 22.0, semibold(), mtm);
    let dot = label(ns_string!("●"), 9.0, regular(), mtm);
    let status = label(ns_string!(""), 12.0, regular(), mtm);
    status.setTextColor(Some(&NSColor::secondaryLabelColor()));
    let allow = button(ns_string!("Open Settings"), sel!(openPermission:), controller, mtm);
    let status_row = row(&[&dot, &status, &spacer(mtm), &allow], mtm);
    status_row.setSpacing(6.0);

    let config = NSPopUpButton::new(mtm);
    // SAFETY: the controller outlives the menu button, and the method takes one.
    unsafe {
        config.setTarget(Some(controller));
        config.setAction(Some(sel!(configPicked:)));
    }
    config.setAccessibilityLabel(Some(ns_string!("Config")));
    let new_config = button(ns_string!("New config"), sel!(newConfig:), controller, mtm);
    // Let the menu button take all the room that is left.
    config.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    config.setContentCompressionResistancePriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    let config_row = row(&[&config, &new_config], mtm);

    let mut names: Vec<_> = PRESETS.iter().map(|preset| preset.0).collect();
    names.push("Custom");
    let speed = segments(&names, sel!(speedPicked:), controller, mtm);
    speed.setSegmentDistribution(NSSegmentDistribution::FillEqually);
    speed.setAccessibilityLabel(Some(ns_string!("Speed")));
    let ms = (MIN_MS, MAX_MS);
    let custom = sel!(sliderMoved:);
    let press = slider(ns_string!("Press"), ns_string!("How long space stays down"), ms, custom, controller, mtm);
    let gap = slider(ns_string!("Gap"), ns_string!("How long to wait before the next tap"), ms, custom, controller, mtm);
    let random = slider(
        ns_string!("Random"),
        ns_string!("How much each press and gap can change"),
        (0, MAX_RANDOM),
        sel!(randomMoved:),
        controller,
        mtm,
    );

    let title = label(ns_string!("Hop buttons"), 13.0, semibold(), mtm);
    let add = button(ns_string!("Add button"), sel!(addButton:), controller, mtm);
    let title_row = row(&[&title, &spacer(mtm), &add], mtm);

    let space_switch = switch(ns_string!("Hop with Space"), sel!(spaceSwitched:), controller, mtm);
    fix_width(&space_switch, LAST_COLUMN);
    let space_name = label(ns_string!("Space"), 13.0, regular(), mtm);
    let space_mode = mode_picker("Space", sel!(spaceModePicked:), controller, mtm);
    let space_row = row(&[&space_name, &spacer(mtm), &space_mode, &space_switch], mtm);
    space_row.setSpacing(12.0);

    let list = NSStackView::new(mtm);
    list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    list.setAlignment(NSLayoutAttribute::Leading);
    list.setSpacing(10.0);
    let hint = label(ns_string!(""), 12.0, regular(), mtm);
    hint.setTextColor(Some(&NSColor::secondaryLabelColor()));

    let hop_controls = column(
        &[
            (&speed, 14.0),
            (&press.row, 8.0),
            (&gap.row, 8.0),
            (&random.row, 24.0),
            (&title_row, 12.0),
            (&space_row, 10.0),
            (&list, 14.0),
            (&hint, 0.0),
        ],
        mtm,
    );
    for view in [&*speed as &NSView, &press.row, &gap.row, &random.row, &title_row, &space_row] {
        fix_width(view, INNER);
    }

    let weave = Weave::new(mtm);
    let (strafe, strafe_title, strafe_controls) = strafe_tab(controller, mtm);

    let (visual, visual_title, visual_controls) = visual_tab(controller, mtm);

    let (learn, learn_title, learn_controls) = learn_tab(controller, mtm);

    let rows: [(&NSView, f64); 15] = [
        (&tabs, 16.0),
        (&trail, 16.0),
        (&weave, 16.0),
        (&visual.picture, 16.0),
        (&learn.picture, 16.0),
        (&rate, 4.0),
        (&strafe_title, 4.0),
        (&visual_title, 4.0),
        (&learn_title, 4.0),
        (&status_row, 20.0),
        (&config_row, 12.0),
        (&hop_controls, 0.0),
        (&strafe_controls, 0.0),
        (&visual_controls, 0.0),
        (&learn_controls, 0.0),
    ];
    let stack = column(&rows, mtm);
    stack.setEdgeInsets(NSEdgeInsets { top: 44.0, left: MARGIN, bottom: 22.0, right: MARGIN });
    for (view, _) in rows {
        fix_width(view, INNER);
    }
    let pages = [
        vec![view(&trail), view(&rate), view(&config_row), view(&hop_controls)],
        vec![view(&weave), view(&strafe_title), view(&config_row), view(&strafe_controls)],
        vec![view(&visual.picture), view(&visual_title), view(&visual_controls)],
        vec![view(&learn.picture), view(&learn_title), view(&learn_controls)],
    ];

    // SAFETY: a normal window, and `setReleasedWhenClosed(false)` keeps it ours to free.
    let window = unsafe {
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            NSRect::new(NSPoint::ZERO, NSSize::new(WIDTH, 480.0)),
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::FullSizeContentView,
            NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window
    };
    window.setTitle(ns_string!("Bhop"));
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    window.setTitlebarAppearsTransparent(true);
    window.setMovableByWindowBackground(true);

    let glass = NSVisualEffectView::new(mtm);
    glass.setMaterial(NSVisualEffectMaterial::Sidebar);
    glass.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);
    glass.addSubview(&stack);
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
        stack.topAnchor().constraintEqualToAnchor(&glass.topAnchor()),
        stack.bottomAnchor().constraintEqualToAnchor(&glass.bottomAnchor()),
        stack.leadingAnchor().constraintEqualToAnchor(&glass.leadingAnchor()),
        stack.trailingAnchor().constraintEqualToAnchor(&glass.trailingAnchor()),
        stack.widthAnchor().constraintEqualToConstant(WIDTH),
    ]));
    window.setContentView(Some(&glass));

    Parts {
        window,
        tabs,
        pages,
        strafe,
        visual,
        learn,
        trail,
        rate,
        dot,
        status,
        allow,
        config,
        names: RefCell::new(Vec::new()),
        speed,
        press,
        gap,
        random,
        add,
        space_switch,
        space_mode,
        list,
        rows: RefCell::new(Vec::new()),
        hint,
    }
}

/// Makes the Strafe tab. Returns the parts that change, its title row, and its controls.
fn strafe_tab(
    controller: &Controller,
    mtm: MainThreadMarker,
) -> (StrafeTab, Retained<NSStackView>, Retained<NSStackView>) {
    const COLUMN: f64 = 76.0;
    const KEY_COLUMN: f64 = 116.0;

    let title = label(ns_string!(""), 22.0, semibold(), mtm);
    let on_switch = switch(ns_string!("Strafing"), sel!(strafeSwitched:), controller, mtm);
    let title_row = row(&[&title, &spacer(mtm), &on_switch], mtm);

    let movers = ["You move the screen", "Bhop moves the screen"];
    let mover = segments(&movers, sel!(moverPicked:), controller, mtm);
    mover.setSegmentDistribution(NSSegmentDistribution::FillEqually);
    mover.setAccessibilityLabel(Some(ns_string!("Who moves the screen")));
    fix_width(&mover, INNER);

    let cell = |text: &str, faint: bool| {
        let cell = label(&NSString::from_str(text), if faint { 12.0 } else { 13.0 }, regular(), mtm);
        cell.setAlignment(NSTextAlignment::Center);
        if faint {
            cell.setTextColor(Some(&NSColor::secondaryLabelColor()));
        }
        fix_width(&cell, COLUMN);
        cell
    };
    let line = |name: &NSTextField, left: &NSTextField, right: &NSTextField, key: &NSView| {
        fix_width(key, KEY_COLUMN);
        let line = row(&[name, &spacer(mtm), left, right, key], mtm);
        fix_width(&line, INNER);
        line
    };

    let your_key = label(ns_string!("You hold"), 12.0, regular(), mtm);
    your_key.setTextColor(Some(&NSColor::secondaryLabelColor()));
    your_key.setAlignment(NSTextAlignment::Center);
    let way = label(ns_string!("Strafe keys"), 13.0, semibold(), mtm);
    let mut lines = vec![line(&way, &cell("Turn left", true), &cell("Turn right", true), &your_key)];
    let mut keys = Vec::new();
    for (direction, name) in strafe::NAMES.iter().enumerate() {
        // The same rules the strafing itself uses, so the table can't be wrong.
        let held = std::array::from_fn(|i| i == direction);
        let pressed = |turn| {
            let at = strafe::keys_for(held, Some(turn)).iter().position(|&down| down);
            at.map_or(String::new(), |at| keys::name(Input::Key(strafe::GAME_KEYS[at])))
        };
        let button = button(ns_string!(""), sel!(pickStrafeKey:), controller, mtm);
        button.setTag(direction as isize);
        button.setToolTip(Some(ns_string!("Click, then press the key or mouse button you want")));
        let name = label(&NSString::from_str(name), 13.0, regular(), mtm);
        let (left, right) = (cell(&pressed(Turn::Left), false), cell(&pressed(Turn::Right), false));
        lines.push(line(&name, &left, &right, &button));
        keys.push(button);
    }

    let faint = || {
        let hint = label(ns_string!(""), 12.0, regular(), mtm);
        hint.setTextColor(Some(&NSColor::secondaryLabelColor()));
        hint
    };
    let hint = faint();
    let filter = slider(
        ns_string!("Filter"),
        ns_string!("Ignores mouse wobbles smaller than this"),
        (1, MAX_FILTER),
        sel!(filterMoved:),
        controller,
        mtm,
    );
    let swing = |name, meaning, range| slider(name, meaning, range, sel!(swingMoved:), controller, mtm);
    let angle = swing(ns_string!("Angle"), ns_string!("How far the screen swings to each side"), ANGLES);
    let swings = swing(ns_string!("Swings"), ns_string!("How often the screen goes from side to side"), SWINGS);
    let natural = switch(ns_string!("Natural look"), sel!(naturalSwitched:), controller, mtm);
    let natural_name = label(ns_string!("Natural look"), 13.0, regular(), mtm);
    let natural_row = row(&[&natural_name, &spacer(mtm), &natural], mtm);
    natural_row.setToolTip(Some(ns_string!("Makes every swing a little different, like a real hand")));
    let auto = column(&[(&angle.row, 8.0), (&swings.row, 12.0), (&natural_row, 0.0)], mtm);
    auto.setHidden(true); // `refresh` shows it when it is needed

    let turn_name = label(ns_string!("Full turn"), 13.0, regular(), mtm);
    let full_turn = label_digits(mtm);
    let measure = button(ns_string!("Measure"), sel!(measureTurn:), controller, mtm);
    let turn_row = row(&[&turn_name, &spacer(mtm), &full_turn, &measure], mtm);
    turn_row.setSpacing(12.0);
    let measure_hint = faint();

    for view in [&*filter.row as &NSView, &angle.row, &swings.row, &natural_row, &turn_row] {
        fix_width(view, INNER);
    }
    let mut rows: Vec<(&NSView, f64)> = vec![(&mover, 18.0)];
    rows.extend(lines.iter().map(|line| (&***line as &NSView, 10.0)));
    rows.extend([
        (&*hint as &NSView, 22.0),
        (&filter.row, 18.0),
        (&auto, 18.0),
        (&turn_row, 6.0),
        (&measure_hint, 0.0),
    ]);
    let controls = column(&rows, mtm);
    let tab = StrafeTab {
        title, switch: on_switch, mover, keys, hint, filter, auto, angle, swings, natural, full_turn, measure, measure_hint,
    };
    (tab, title_row, controls)
}

/// Makes the Visual tab. Returns the parts that change, its title row, and its controls.
fn visual_tab(
    controller: &Controller,
    mtm: MainThreadMarker,
) -> (VisualTab, Retained<NSStackView>, Retained<NSStackView>) {
    let changed = sel!(lookChanged:);
    let title = label(ns_string!("Show the keys in the game"), 22.0, semibold(), mtm);
    let on_switch = switch(ns_string!("Show the keys in the game"), changed, controller, mtm);
    let title_row = row(&[&title, &spacer(mtm), &on_switch], mtm);

    let size = slider(ns_string!("Size"), ns_string!("How big the keys are"), SIZES, changed, controller, mtm);
    let solid = slider(ns_string!("Solid"), ns_string!("Lower lets you see the game through the keys"), SOLID, changed, controller, mtm);

    let well = |meaning: &NSString| {
        let well = NSColorWell::new(mtm);
        well.setColorWellStyle(NSColorWellStyle::Minimal);
        // SAFETY: the controller outlives the color button, and the method takes any control.
        unsafe {
            well.setTarget(Some(controller));
            well.setAction(Some(changed));
        }
        well.setAccessibilityLabel(Some(meaning));
        well
    };
    let color = well(ns_string!("Color of a pressed key"));
    let line = |name: &NSString, control: &NSView| {
        let name = label(name, 13.0, regular(), mtm);
        row(&[&name, &spacer(mtm), control], mtm)
    };
    let color_row = line(ns_string!("Pressed color"), &color);
    let space = switch(ns_string!("Show the space bar"), changed, controller, mtm);
    let space_row = line(ns_string!("Space bar"), &space);
    let mouse = switch(ns_string!("Show the mouse"), changed, controller, mtm);
    let mouse_row = line(ns_string!("Mouse and clicks"), &mouse);
    let hint = |text: &NSString| {
        let hint = label(text, 12.0, regular(), mtm);
        hint.setTextColor(Some(&NSColor::secondaryLabelColor()));
        hint
    };
    let direction = switch(ns_string!("Show which way you really move"), changed, controller, mtm);
    let direction_row = line(ns_string!("Which way you really move"), &direction);
    let speed = switch(ns_string!("Show your speed"), changed, controller, mtm);
    let speed_row = line(ns_string!("Speed"), &speed);
    let guess_hint = hint(ns_string!("Both are a good guess. A speed of 100 is running."));
    let limit = slider(
        ns_string!("Limit"),
        ns_string!("How fast you can turn before it counts as a mistake"),
        LIMITS,
        changed,
        controller,
        mtm,
    );
    let limit_hint = hint(ns_string!("A ring on the bar: you turn too fast. Not slower? Move this up."));

    let mistakes = switch(ns_string!("Show mistakes"), changed, controller, mtm);
    let mistake_color = well(ns_string!("Color of a mistake"));
    let mistakes_name = label(ns_string!("Ring around mistakes"), 13.0, regular(), mtm);
    let mistakes_row = row(&[&mistakes_name, &spacer(mtm), &mistake_color, &mistakes], mtm);
    mistakes_row.setSpacing(12.0);

    let center = |title: &NSString, meaning: &NSString, tag: isize| {
        let button = button(title, sel!(centerKeys:), controller, mtm);
        button.setTag(tag);
        button.setToolTip(Some(meaning));
        button
    };
    let center_name = label(ns_string!("Center"), 13.0, regular(), mtm);
    let across = center(ns_string!("X"), ns_string!("Center from left to right"), 1);
    let down = center(ns_string!("Y"), ns_string!("Center up and down"), 2);
    let both = center(ns_string!("Both"), ns_string!("Put it in the middle of the screen"), 3);
    let center_row = row(&[&center_name, &spacer(mtm), &across, &down, &both], mtm);
    let drag_hint = hint(ns_string!("Or drag the keys on your screen now."));

    let views: [(&NSView, f64); 13] = [
        (&size.row, 8.0),
        (&solid.row, 14.0),
        (&color_row, 14.0),
        (&mistakes_row, 14.0),
        (&space_row, 14.0),
        (&mouse_row, 14.0),
        (&direction_row, 14.0),
        (&speed_row, 4.0),
        (&guess_hint, 14.0),
        (&limit.row, 4.0),
        (&limit_hint, 18.0),
        (&center_row, 4.0),
        (&drag_hint, 0.0),
    ];
    let controls = column(&views, mtm);
    for (view, _) in views {
        fix_width(view, INNER);
    }
    let picture = Keycaps::new(Kind::Sample, mtm);
    let tab = VisualTab {
        picture,
        switch: on_switch,
        size,
        solid,
        color,
        space,
        mouse,
        direction,
        speed,
        limit,
        mistakes,
        mistake_color,
    };
    (tab, title_row, controls)
}

/// Makes the Learn tab. Returns the parts that change, its title row, and its controls.
fn learn_tab(
    controller: &Controller,
    mtm: MainThreadMarker,
) -> (LearnTab, Retained<NSStackView>, Retained<NSStackView>) {
    let changed = sel!(lessonChanged:);
    let title = label(ns_string!("Learn to bhop"), 22.0, semibold(), mtm);
    let on_switch = switch(ns_string!("Use the two lesson keys in the game"), changed, controller, mtm);
    on_switch.setToolTip(Some(ns_string!("Turns the two keys below on or off")));
    let title_row = row(&[&title, &spacer(mtm), &on_switch], mtm);

    let level = segments(&["Simple", "Advanced"], changed, controller, mtm);
    level.setSegmentDistribution(NSSegmentDistribution::FillEqually);
    level.setAccessibilityLabel(Some(ns_string!("Level")));

    let menu = |meaning: &NSString| {
        let menu = NSPopUpButton::new(mtm);
        for (name, _) in WAYS {
            menu.addItemWithTitle(&NSString::from_str(name));
        }
        // SAFETY: the controller outlives the menu, and the method takes any control.
        unsafe {
            menu.setTarget(Some(controller));
            menu.setAction(Some(changed));
        }
        menu.setAccessibilityLabel(Some(meaning));
        fix_width(&menu, 142.0);
        menu
    };
    let (from, to) = (menu(ns_string!("Fly this way first")), menu(ns_string!("Then change to this way")));
    let word = |text: &NSString| label(text, 13.0, regular(), mtm);
    let ways = row(&[&word(ns_string!("From")), &from, &spacer(mtm), &word(ns_string!("to")), &to], mtm);

    let heading = label(ns_string!(""), 15.0, semibold(), mtm);
    let text = NSTextField::wrappingLabelWithString(ns_string!(""), mtm);
    text.setFont(Some(&NSFont::systemFontOfSize(13.0)));
    text.setSelectable(false);
    text.setPreferredMaxLayoutWidth(INNER);

    let page = |title: &NSString, tag: isize| {
        let button = button(title, sel!(turnPage:), controller, mtm);
        button.setTag(tag);
        button
    };
    let show = button(ns_string!("Show me"), sel!(showMove:), controller, mtm);
    show.setKeyEquivalent(ns_string!("\r")); // makes it the blue one
    let pages = row(&[&page(ns_string!("Back"), -1), &page(ns_string!("Next"), 1), &spacer(mtm), &show], mtm);
    let hop = segments(&["Auto hop", "Manual hop"], changed, controller, mtm);
    hop.setSegmentDistribution(NSSegmentDistribution::FillEqually);
    hop.setAccessibilityLabel(Some(ns_string!("Who hops")));
    let hop_hint = label(ns_string!(""), 12.0, regular(), mtm);
    hop_hint.setTextColor(Some(&NSColor::secondaryLabelColor()));
    let speed = slider(
        ns_string!("Speed"),
        ns_string!("How fast it is shown. 100% is as fast as a real run"),
        SPEEDS,
        changed,
        controller,
        mtm,
    );

    let key = |tag: isize| {
        let button = button(ns_string!(""), sel!(pickLessonKey:), controller, mtm);
        button.setTag(tag);
        button.setToolTip(Some(ns_string!("Click, then press the key or mouse button you want")));
        fix_width(&button, 116.0);
        button
    };
    let keys = [key(0), key(1)];
    let show_row = row(&[&word(ns_string!("Start or stop, in the game")), &spacer(mtm), &keys[0]], mtm);
    let next_row = row(&[&word(ns_string!("Next one, in the game")), &spacer(mtm), &keys[1]], mtm);
    let hint = label(ns_string!("First you watch, then it is your turn. After a mistake you start over."), 12.0, regular(), mtm);
    hint.setTextColor(Some(&NSColor::secondaryLabelColor()));

    let views: [(&NSView, f64); 11] = [
        (&level, 18.0),
        (&heading, 6.0),
        (&text, 14.0),
        (&ways, 14.0),
        (&pages, 18.0),
        (&hop, 6.0),
        (&hop_hint, 14.0),
        (&speed.row, 16.0),
        (&show_row, 10.0),
        (&next_row, 14.0),
        (&hint, 0.0),
    ];
    let controls = column(&views, mtm);
    for (view, _) in views {
        fix_width(view, INNER);
    }
    let picture = Keycaps::new(Kind::Lesson, mtm);
    let tab =
        LearnTab { picture, switch: on_switch, level, heading, text, ways, from, to, hop, hop_hint, speed, keys };
    (tab, title_row, controls)
}

/// What Advanced says about a move.
const NEW_WAY: &str = "Do two strafes, let go of the keys and flick the mouse. Now you fly the new way, \
                       and the keys are different. You keep all your speed.";
const SAME_WAY: &str = "Same way twice: this is a normal strafe. Pick two different ways to learn how to \
                        change direction.";

/// A color as 0xRRGGBB. `None` if it can't be one, like a pattern.
fn number_of(color: &NSColor) -> Option<u32> {
    let color = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let parts = [color.redComponent(), color.greenComponent(), color.blueComponent()];
    Some(parts.iter().fold(0, |number, part| number << 8 | (part.clamp(0.0, 1.0) * 255.0).round() as u32))
}

/// The same view, as a plain view we can keep in a list.
fn view(view: &NSView) -> Retained<NSView> {
    view.retain()
}

/// A row for one hop button: its name, Hold or Toggle, and an X to remove it.
fn button_row(input: Input, tag: isize, target: &Controller, mtm: MainThreadMarker) -> ButtonRow {
    let name = keys::name(input);
    let mode = mode_picker(&name, sel!(buttonModePicked:), target, mtm);
    mode.setTag(tag);

    let words = NSString::from_str(&format!("Remove {name}"));
    let remove = button(ns_string!(""), sel!(removeButton:), target, mtm);
    remove.setTag(tag);
    remove.setBordered(false);
    let picture = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        ns_string!("xmark.circle.fill"),
        Some(&words),
    );
    remove.setImage(picture.as_deref());
    remove.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
    remove.setToolTip(Some(&words));
    fix_width(&remove, LAST_COLUMN);

    let label = label(&NSString::from_str(&name), 13.0, regular(), mtm);
    let view = row(&[&label, &spacer(mtm), &mode, &remove], mtm);
    view.setSpacing(12.0);
    fix_width(&view, INNER);
    ButtonRow { input, view, mode }
}

fn add_menus(app: &NSApplication, mtm: MainThreadMarker) {
    let item = |title: &NSString, action: Sel, key: &NSString| unsafe {
        // SAFETY: standard AppKit actions, handled by the app or the front window.
        NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), title, Some(action), key)
    };
    let app_menu = NSMenu::new(mtm);
    app_menu.addItem(&item(ns_string!("About Bhop"), sel!(orderFrontStandardAboutPanel:), ns_string!("")));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&item(ns_string!("Hide Bhop"), sel!(hide:), ns_string!("h")));
    app_menu.addItem(&item(ns_string!("Quit Bhop"), sel!(terminate:), ns_string!("q")));

    // Without this, Cmd+C and Cmd+V would not work when typing a config name.
    let edit_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Edit"));
    edit_menu.addItem(&item(ns_string!("Cut"), sel!(cut:), ns_string!("x")));
    edit_menu.addItem(&item(ns_string!("Copy"), sel!(copy:), ns_string!("c")));
    edit_menu.addItem(&item(ns_string!("Paste"), sel!(paste:), ns_string!("v")));
    edit_menu.addItem(&item(ns_string!("Select All"), sel!(selectAll:), ns_string!("a")));

    let window_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Window"));
    window_menu.addItem(&item(ns_string!("Minimize"), sel!(performMiniaturize:), ns_string!("m")));
    window_menu.addItem(&item(ns_string!("Close"), sel!(performClose:), ns_string!("w")));

    let bar = NSMenu::new(mtm);
    for menu in [&app_menu, &edit_menu, &window_menu] {
        let holder = NSMenuItem::new(mtm);
        holder.setSubmenu(Some(menu));
        bar.addItem(&holder);
    }
    app.setMainMenu(Some(&bar));
    app.setWindowsMenu(Some(&window_menu));
}
