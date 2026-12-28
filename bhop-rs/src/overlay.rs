//! Shows the movement keys on top of the game, lit up while the game has them down.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::time::Instant;

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSBezierPath, NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName,
    NSGraphicsContext, NSLineJoinStyle, NSPanel, NSScreen, NSStatusWindowLevel, NSStringDrawing, NSView,
    NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};

use crate::coach::Moment;
use crate::controls::semibold;
use crate::hop;
use crate::learn::{Step, mouse_path};
use crate::look::{Lit, Look};
use crate::pictures::{draw_panel, fix_height};
use crate::shoot::{STEADY, Shot};
use crate::strafe::Turn;
use crate::window;

/// What to show while there is no game, so the user can see the colors.
const SAMPLE: Lit = Lit {
    keys: [false, true, false, false],
    space: true,
    clicks: [false; 2],
    turn: Some(Turn::Left),
    swung: 24,
    room: Some(8),
    too_fast: true,
    course: Some(-38),
    speed: Some(142),
    shot: Some(Shot::Good(Some(96))),
    play: None,
};

struct Overlay {
    panel: Retained<NSPanel>,
    keys: Retained<Keycaps>,
    /// We are moving it, not the user.
    placing: Cell<bool>,
}

thread_local! {
    /// Only ever filled in on the main thread.
    static OVERLAY: OnceCell<Overlay> = const { OnceCell::new() };
}

/// Draws the keys again if they changed. Safe to call from any thread.
pub fn redraw_soon() {
    DispatchQueue::main().exec_async(redraw);
}

fn redraw() {
    OVERLAY.with(|overlay| {
        if let Some(overlay) = overlay.get() {
            overlay.keys.catch_up();
        }
    });
    window::redraw_picture();
}

/// Makes the overlay, still hidden. `delegate` hears when the user drags it.
pub fn create(delegate: &ProtocolObject<dyn NSWindowDelegate>, mtm: MainThreadMarker) {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        NSRect::ZERO,
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    // SAFETY: we keep the panel for as long as the app runs.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    // Stay above the game, on every desktop and in full screen, even if Bhop is hidden.
    panel.setLevel(NSStatusWindowLevel);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
    panel.setHidesOnDeactivate(false);
    panel.setCanHide(false);
    panel.setMovableByWindowBackground(true);
    panel.setDelegate(Some(delegate));
    let keys = Keycaps::new(Kind::Overlay, mtm);
    panel.setContentView(Some(&keys));
    OVERLAY.with(|slot| {
        let overlay = Overlay { panel, keys, placing: Cell::new(false) };
        assert!(slot.set(overlay).is_ok(), "create is only called once");
    });
}

/// Shows or hides the overlay. With `preview` the user can drag it; in the game all clicks
/// go through it. A replay adds the steps on top, and the keys stay where they are.
pub fn update(look: &Look, extra: Extra, in_game: bool, preview: bool, mtm: MainThreadMarker) {
    OVERLAY.with(|overlay| {
        let Some(Overlay { panel, keys, placing }) = overlay.get() else { return };
        if !((look.on || extra.replay) && in_game || look.on && preview) {
            panel.orderOut(None);
            return;
        }
        panel.setIgnoresMouseEvents(!preview);
        panel.setAlphaValue(f64::from(look.solid) / 100.0);
        let size = Shown::of(look, extra).size();
        let (x, y) = middle(look, mtm);
        let (left, top) = to_corner(look, extra);
        let corner = NSPoint::new((x - left).round(), (y + top - size.height).round());
        let old = panel.frame();
        // Saved places are whole numbers, so do not fight over the last bit.
        let far = (old.origin.x - corner.x).abs().max((old.origin.y - corner.y).abs()) > 1.0;
        if far || old.size != size {
            placing.set(true);
            panel.setFrame_display(NSRect::new(corner, size), false);
            placing.set(false);
        }
        keys.refresh();
        if !panel.isVisible() {
            panel.orderFrontRegardless();
        }
    });
}

/// How far it is from the saved place (the middle of the overlay as it normally is) to its
/// left and top edges.
fn to_corner(look: &Look, extra: Extra) -> (f64, f64) {
    let normal = Shown::of(look, Extra::default()).size();
    let above = f64::from(look.size) * Shown::of(look, extra).above_keys();
    (normal.width / 2.0, normal.height / 2.0 + above)
}

/// Where the user dragged the overlay to. `None` if it was not the user who moved it.
pub fn dragged_to(look: &Look, extra: Extra) -> Option<(i32, i32)> {
    OVERLAY.with(|overlay| {
        let Overlay { panel, placing, .. } = overlay.get()?;
        let NSRect { origin, size } = panel.frame();
        let (left, top) = to_corner(look, extra);
        let middle = ((origin.x + left) as i32, (origin.y + size.height - top) as i32);
        (panel.isVisible() && !placing.get()).then_some(middle)
    })
}

/// The saved place, moved to the middle of its screen: left to right, up and down, or both.
pub fn centered(look: &Look, across: bool, down: bool, mtm: MainThreadMarker) -> (i32, i32) {
    let (x, y) = middle(look, mtm);
    let screens = NSScreen::screens(mtm);
    let screen = screens.iter().map(|screen| screen.frame()).find(|frame| holds(frame, (x, y)));
    let NSRect { origin, size } = screen.unwrap_or(NSRect::ZERO);
    let x = if across { origin.x + size.width / 2.0 } else { x };
    let y = if down { origin.y + size.height / 2.0 } else { y };
    (x as i32, y as i32)
}

fn holds(frame: &NSRect, (x, y): (f64, f64)) -> bool {
    let NSRect { origin, size } = *frame;
    (origin.x..origin.x + size.width).contains(&x) && (origin.y..origin.y + size.height).contains(&y)
}

/// The middle of the overlay. Never off the screen, even if a display was unplugged.
fn middle(look: &Look, mtm: MainThreadMarker) -> (f64, f64) {
    let screens = NSScreen::screens(mtm);
    let on_screen = |&place: &(f64, f64)| screens.iter().any(|screen| holds(&screen.frame(), place));
    let saved = look.place.map(|(x, y)| (f64::from(x), f64::from(y)));
    saved.filter(on_screen).unwrap_or_else(|| {
        // Below the middle of the main screen, near where the user looks.
        let main = screens.firstObject().map_or(NSRect::ZERO, |screen| screen.frame());
        (main.origin.x + main.size.width / 2.0, main.origin.y + main.size.height * 0.25)
    })
}

/// Sizes compared to one key: the gap between keys, the bottom row, the words and the row of
/// steps on top in a lesson, the place for the mouse, and room for the rings on the outside.
const GAP: f64 = 0.17;
const BAR: f64 = 0.6;
const WORDS: f64 = 0.95;
const STEPS: f64 = 0.66;
const MOUSE: f64 = 2.5;
/// The dial and the speed, left of the keys. As wide as two keys are tall.
const DIAL: f64 = 2.0 + GAP;
const EDGE: f64 = 0.13;
/// How thick a ring is, and the dark space between it and what is inside.
const RING: f64 = 0.075;
const SPACE_IN_RING: f64 = 0.03;

/// What comes on top of the keys.
#[derive(Clone, Copy, Default)]
pub struct Extra {
    /// A lesson, with its words and steps.
    pub replay: bool,
    /// Words about each shot.
    pub shots: bool,
}

/// The parts to show. A replay needs everything, so it shows more than the user picked.
struct Shown {
    key: f64,
    words: bool,
    steps: bool,
    space: bool,
    mouse: bool,
    dial: bool,
    speed: bool,
}

impl Shown {
    fn of(look: &Look, Extra { replay, shots }: Extra) -> Self {
        Self {
            key: look.size.into(),
            words: replay || (shots && look.says_shots()),
            steps: replay,
            space: look.space || replay,
            mouse: look.mouse || replay,
            dial: look.direction,
            speed: look.speed,
        }
    }

    /// How much room the dial and the speed need left of the keys.
    fn before_keys(&self) -> f64 {
        if self.dial || self.speed { DIAL + 3.0 * GAP } else { 0.0 }
    }

    /// The words and the steps, with the gaps below them.
    fn above_keys(&self) -> f64 {
        let row = |on: bool, height: f64| if on { height + GAP } else { 0.0 };
        row(self.words, WORDS) + row(self.steps, STEPS)
    }

    /// The row below the keys, with the gap above it.
    fn bottom_row(&self) -> f64 {
        if self.space || self.mouse || (self.dial && self.speed) { GAP + BAR } else { 0.0 }
    }

    fn size(&self) -> NSSize {
        let width = self.before_keys() + 3.0 + 2.0 * GAP + if self.mouse { 3.0 * GAP + MOUSE } else { 0.0 };
        let bar = self.bottom_row();
        let height = self.above_keys() + 2.0 + GAP + bar;
        NSSize::new((self.key * (width + 2.0 * EDGE)).ceil(), (self.key * (height + 2.0 * EDGE)).ceil())
    }
}

define_class!(
    /// The keys, as big as they fit.
    // SAFETY: NSView may be subclassed, and there is no Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Inside]
    pub struct Keycaps;

    impl Keycaps {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let mut scene = self.ivars().scene.borrow_mut();
            let scene = scene.get_or_insert_with(|| self.scene());
            if self.ivars().kind != Kind::Overlay {
                draw_panel(self.bounds());
            }
            scene.draw(&self.places(scene), |place| self.needsToDrawRect(place));
        }
    }
);

/// Where the keys are drawn.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// On top of the game.
    Overlay,
    /// In Bhop's own window: how the overlay will look.
    Sample,
    /// In Bhop's own window: the lesson.
    Lesson,
}

pub struct Inside {
    kind: Kind,
    /// What it shows. Drawing uses this and not the newest state: macOS only asks us for the
    /// parts that `catch_up` found, so a key that changed after that would never be drawn.
    scene: RefCell<Option<Scene>>,
    /// The sample shows a checked shot too.
    shots: Cell<bool>,
}

impl Keycaps {
    pub fn new(kind: Kind, mtm: MainThreadMarker) -> Retained<Self> {
        let keys = Self::alloc(mtm).set_ivars(Inside { kind, scene: RefCell::default(), shots: Cell::default() });
        // SAFETY: NSView's plain init is always fine to call.
        let keys: Retained<Self> = unsafe { msg_send![super(keys), init] };
        match kind {
            Kind::Overlay => {}
            Kind::Sample => fix_height(&keys, 124.0),
            Kind::Lesson => fix_height(&keys, 190.0),
        }
        keys
    }

    fn scene(&self) -> Scene {
        let state = hop::state();
        let steps = state.steps();
        let lit = match self.ivars().kind {
            Kind::Lesson => {
                let lit = state.lit(Instant::now());
                let speed = steps.iter().any(|step| step.click).then_some(0);
                let mouse = (mouse_path(&steps)[0] * 1000.0) as u32;
                let waiting = Moment { mouse, speed, ..Moment::default() };
                Lit { play: lit.play.or(Some(waiting)), ..lit }
            }
            Kind::Overlay if state.in_game => state.lit(Instant::now()),
            Kind::Overlay | Kind::Sample => SAMPLE,
        };
        let mut look = state.configs.settings().look.clone();
        if self.ivars().kind == Kind::Lesson {
            (look.direction, look.speed) = (false, false); // there is no game to move in
        }
        let shots = match self.ivars().kind {
            Kind::Overlay => state.configs.settings().shots_on,
            Kind::Sample | Kind::Lesson => self.ivars().shots.get(),
        };
        Scene { paint: Paint::new(&look), look, lit, steps, shots }
    }

    fn places(&self, scene: &Scene) -> Places {
        let area = self.bounds().inset(if self.ivars().kind == Kind::Overlay { 0.0 } else { 8.0 });
        Places::new(area, &scene.look, Extra { replay: scene.lit.play.is_some(), shots: scene.shots })
    }

    /// Draws again what changed since the last time.
    pub fn catch_up(&self) {
        let new = self.scene();
        let old = self.ivars().scene.replace(None);
        let parts = old.map_or(vec![self.bounds()], |old| changed(&self.places(&new), &old.lit, &new.lit));
        self.ivars().scene.replace(Some(new));
        for part in parts {
            self.setNeedsDisplayInRect(part);
        }
    }

    /// For the sample. Needs a `refresh` after it.
    pub fn show_shots(&self, on: bool) {
        self.ivars().shots.set(on);
    }

    /// Draws all of it again.
    pub fn refresh(&self) {
        self.ivars().scene.replace(Some(self.scene()));
        self.setNeedsDisplay(true);
    }
}

/// The colors to draw with.
struct Paint {
    color: Retained<NSColor>,
    /// Black text is easier to read on the color than white text.
    bright: bool,
    /// `None` if the user does not want to see mistakes.
    mistake: Option<Retained<NSColor>>,
    /// The rings for a good and a bad shot. `None` if the user does not want them.
    shots: Option<[Retained<NSColor>; 2]>,
}

impl Paint {
    fn new(look: &Look) -> Self {
        let part = |shift: u32| f64::from(look.color >> shift & 0xFF) / 255.0;
        let bright = 0.299 * part(16) + 0.587 * part(8) + 0.114 * part(0) > 0.6;
        Self {
            color: rgb(look.color),
            bright,
            mistake: look.mistakes.then(|| rgb(look.mistake_color)),
            shots: look.shot_ring.then(|| [rgb(look.shot_color), rgb(look.mistake_color)]),
        }
    }

    fn shot_ring(&self, shot: Shot) -> Option<&NSColor> {
        self.shots.as_ref().map(|[good, bad]| &**if shot.is_good() { good } else { bad })
    }

    /// The ring for something the user should do, or does wrong.
    fn ring(&self, asked: bool, wrong: bool) -> Option<&NSColor> {
        if wrong && self.mistake.is_some() { self.mistake.as_deref() } else { asked.then_some(&*self.color) }
    }
}

pub fn rgb(color: u32) -> Retained<NSColor> {
    let part = |shift: u32| f64::from(color >> shift & 0xFF) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(part(16), part(8), part(0), 1.0)
}

fn black(solid: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(0.0, 0.0, 0.0, solid)
}

fn white(solid: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(1.0, 1.0, 1.0, solid)
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

fn rounded(area: NSRect, corner: f64) -> Retained<NSBezierPath> {
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, corner, corner)
}

trait Inset {
    fn inset(&self, by: f64) -> Self;
}

impl Inset for NSRect {
    fn inset(&self, by: f64) -> Self {
        rect(self.origin.x + by, self.origin.y + by, self.size.width - 2.0 * by, self.size.height - 2.0 * by)
    }
}

/// Where everything in the overlay goes.
struct Places {
    /// How big one key is.
    key: f64,
    words: Option<NSRect>,
    steps: Option<NSRect>,
    /// W, A, S and D.
    keys: [NSRect; 4],
    space: Option<NSRect>,
    mouse: Option<NSRect>,
    bar: Option<NSRect>,
    dial: Option<NSRect>,
    speed: Option<NSRect>,
}

impl Places {
    /// In the middle of `area`, as big as it fits.
    fn new(area: NSRect, look: &Look, extra: Extra) -> Self {
        let shown = Shown::of(look, extra);
        let whole = shown.size();
        let scale = (area.size.width / whole.width).min(area.size.height / whole.height);
        let key = shown.key * scale;
        let step = key * (1.0 + GAP);
        let edge = key * EDGE;
        let left = area.origin.x + (area.size.width - whole.width * scale) / 2.0 + edge;
        let mut top = area.origin.y + (area.size.height + whole.height * scale) / 2.0 - edge;
        let width = whole.width * scale - 2.0 * edge;
        let words = rect(left, top - key * WORDS, width, key * WORDS);
        let steps = rect(left, top - key * (WORDS + GAP + STEPS), width, key * STEPS);
        top -= key * shown.above_keys();
        let bottom = top - 2.0 * step - key * BAR;
        // Below each other if there are two, or else in the middle.
        let center = top - key * (2.0 + GAP + shown.bottom_row()) / 2.0;
        let beside = |height: f64| rect(left, center - key * height / 2.0, key * DIAL, key * height);
        let (dial, speed) = if shown.dial && shown.speed {
            (rect(left, top - key - step, key * DIAL, key * DIAL), rect(left, bottom, key * DIAL, key * BAR))
        } else {
            (beside(DIAL), beside(LONE_SPEED))
        };
        let left = left + key * shown.before_keys();
        let right = left + 3.0 * step + key * 2.0 * GAP;
        Self {
            key,
            words: shown.words.then_some(words),
            steps: shown.steps.then_some(steps),
            keys: [(1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (2.0, 1.0)]
                .map(|(column, row)| rect(left + column * step, top - row * step - key, key, key)),
            space: shown.space.then(|| rect(left, bottom, key + 2.0 * step, key * BAR)),
            mouse: shown.mouse.then(|| rect(right, top - key - step, key * MOUSE, key + step)),
            bar: shown.mouse.then(|| rect(right, bottom, key * MOUSE, key * BAR)),
            dial: shown.dial.then_some(dial),
            speed: shown.speed.then_some(speed),
        }
    }

    /// The same place with its ring.
    fn with_ring(&self, place: NSRect) -> NSRect {
        place.inset(-self.key * EDGE)
    }
}

/// The parts that look different now than before.
fn changed(places: &Places, old: &Lit, new: &Lit) -> Vec<NSRect> {
    let step = |lit: &Lit| lit.play.map(|play| play.step);
    let key = |lit: &Lit, at: usize| (lit.keys[at], step(lit), lit.play.map(|play| play.wrong[at]));
    let space = |lit: &Lit| (lit.space, lit.play.map(|play| play.space));
    let mouse = |lit: &Lit| {
        let play = lit.play.map(|play| (play.mouse, play.step, play.wrong_turn, play.click, play.is_bad_shot()));
        (lit.clicks, lit.turn, lit.swung, lit.shot, play)
    };
    let bar = |lit: &Lit| (mouse(lit), lit.room, lit.too_fast, lit.play.map(|play| play.speed));
    let steps = |lit: &Lit| lit.play.map(|play| (play.step, play.over, play.is_wrong()));
    let mut parts: Vec<_> = (0..4).filter(|&at| key(old, at) != key(new, at)).map(|at| places.keys[at]).collect();
    if space(old) != space(new) {
        parts.extend(places.space);
    }
    if mouse(old) != mouse(new) {
        parts.extend(places.mouse);
    }
    if bar(old) != bar(new) {
        parts.extend(places.bar);
    }
    if old.course != new.course {
        parts.extend(places.dial);
    }
    if old.speed != new.speed {
        parts.extend(places.speed);
    }
    if steps(old) != steps(new) {
        parts.extend(places.steps);
    }
    let words = |lit: &Lit| {
        let play = lit.play.map(|play| {
            (play.watch, play.waits, play.wrong_turn, play.starts_over, play.hopping, play.shot, play.slid)
        });
        (steps(lit), lit.too_fast, lit.shot, play)
    };
    if words(old) != words(new) {
        parts.extend(places.words);
    }
    parts.into_iter().map(|place| places.with_ring(place)).collect()
}

/// Everything there is to draw.
struct Scene {
    look: Look,
    lit: Lit,
    steps: Vec<Step>,
    paint: Paint,
    /// There is room for words about each shot.
    shots: bool,
}

impl Scene {
    /// Draws the parts that `needed` asks for.
    fn draw(&self, places: &Places, needed: impl Fn(NSRect) -> bool) {
        let Self { lit, paint, .. } = self;
        let key = places.key;
        let wanted = |place: Option<NSRect>| place.filter(|&place| needed(places.with_ring(place)));
        let step = lit.play.and_then(|play| play.step).map(|step| self.steps[step]);
        let wrong = lit.play.map_or([false; 4], |play| play.wrong);
        if let (Some(place), Some(play)) = (wanted(places.steps), &lit.play) {
            self.draw_steps(place, key, play);
        }
        if let (Some(place), Some(play)) = (wanted(places.words), &lit.play) {
            let words = play.say(&self.steps, self.look.mistakes && lit.too_fast);
            black(0.6).setFill();
            rounded(place, key * 0.3).fill();
            let mut line = place;
            if let Some(more) = play.say_more(&self.steps) {
                line.size.height /= 2.0;
                draw_text(&more, line.inset(key * 0.04), key * 0.31, &white(0.75));
                line.origin.y += line.size.height * 0.92;
            }
            draw_text(&words, line, key * 0.36, &white(1.0));
        }
        if let (Some(place), None, Some(shot)) = (wanted(places.words), &lit.play, lit.shot) {
            // Without the mouse, the ring goes around the words.
            let ring = paint.shot_ring(shot).filter(|_| places.mouse.is_none());
            draw_shot(place, key, shot, self.look.shot_tips, ring);
        }
        for (at, name) in ["W", "A", "S", "D"].into_iter().enumerate() {
            if let Some(place) = wanted(Some(places.keys[at])) {
                let asked = step.is_some_and(|step| step.keys[at]);
                draw_key(name, place, key, key, lit.keys[at], paint, paint.ring(asked, wrong[at]));
            }
        }
        if let Some(place) = wanted(places.space) {
            let asked = lit.play.is_some_and(|play| play.space);
            draw_key("Space", place, key, key * 0.7, lit.space, paint, paint.ring(asked, false));
        }
        if let Some(place) = wanted(places.dial) {
            self.draw_dial(place, key);
        }
        if let Some(place) = wanted(places.speed) {
            draw_speed(lit.speed.unwrap_or(0), place, key);
        }
        if let Some(place) = wanted(places.mouse) {
            match &lit.play {
                Some(play) => self.draw_moving_mouse(place, key, play),
                None => self.draw_mouse(place, key),
            }
        }
        if let Some(place) = wanted(places.bar) {
            let track = place.inset(place.size.height * 0.25);
            let track = rect(place.origin.x, track.origin.y, place.size.width, track.size.height);
            match &lit.play {
                Some(Moment { speed: Some(speed), .. }) => self.draw_speed_bar(track, *speed),
                Some(play) => self.draw_path(track, play),
                None => self.draw_bar(track),
            }
            if let Some(ring) = paint.ring(false, lit.too_fast) {
                draw_ring(track, track.size.height / 2.0, key, ring);
            }
        }
    }

    /// The whole move in a row, with a ring around the step to do now.
    fn draw_steps(&self, area: NSRect, key: f64, play: &Moment) {
        // How wide each one wants to be, compared to a letter
        let words: Vec<_> = self.steps.iter().map(step_words).collect();
        let arrow = |step: &Step| if step.degrees > 0.0 { 1.0 } else { 0.0 };
        let wide = |at: usize| (words[at].chars().count() as f64 * 0.82 + arrow(&self.steps[at])) * 0.32 + 0.42;
        let gaps = key * GAP * (words.len() - 1) as f64;
        let all: f64 = (0..words.len()).map(|at| wide(at) * key).sum();
        let scale = ((area.size.width - gaps) / all).min(1.0);
        let mut x = area.origin.x + (area.size.width - gaps - all * scale) / 2.0;
        for (at, step) in self.steps.iter().enumerate() {
            let place = rect(x, area.origin.y, wide(at) * key * scale, area.size.height);
            x += place.size.width + key * GAP;
            let corner = key * 0.18;
            let over = at < play.over;
            black(if over { 0.35 } else { 0.6 }).setFill();
            rounded(place, corner).fill();
            let ink = white(if over { 0.45 } else { 1.0 });
            let letter = key * 0.38 * scale;
            // The arrow goes on the side it points to.
            let room = if step.degrees > 0.0 { letter * 1.1 } else { 0.0 };
            let side = side(step.turn);
            let text = rect(place.origin.x - side * room / 2.0, place.origin.y, place.size.width, place.size.height);
            let width = draw_text(&words[at], text, letter, &ink);
            if step.degrees > 0.0 {
                let middle = place.origin.x + place.size.width / 2.0;
                let x = middle - side * room / 2.0 + side * (width / 2.0 + letter * 0.62);
                ink.setFill();
                arrow_shape(x, place.origin.y + place.size.height / 2.0, letter * 1.9, side).fill();
            }
            let is_now = play.step == Some(at);
            if let Some(ring) = self.paint.ring(is_now, is_now && play.is_wrong()) {
                draw_ring(place, corner, key, ring);
            }
        }
    }

    /// The user from above. Up is where they look, and the arrow is where they really go.
    fn draw_dial(&self, area: NSRect, key: f64) {
        /// Half of how much the user sees, in degrees.
        const VIEW: f64 = 35.0;
        let line = (key / 24.0).max(1.0);
        let area = area.inset(line / 2.0);
        let radius = area.size.width / 2.0;
        let middle = NSPoint::new(area.origin.x + radius, area.origin.y + radius);
        let circle = NSBezierPath::bezierPathWithOvalInRect(area);
        black(0.5).setFill();
        circle.fill();
        let view = NSBezierPath::bezierPath();
        view.moveToPoint(middle);
        view.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(middle, radius, 90.0 - VIEW, 90.0 + VIEW);
        view.closePath();
        white(0.22).setFill();
        view.fill();
        circle.setLineWidth(line);
        white(0.3).setStroke();
        circle.stroke();

        let Some(course) = self.lit.course else {
            white(0.5).setFill();
            let dot = rect(middle.x, middle.y, 0.0, 0.0).inset(-key * 0.13);
            NSBezierPath::bezierPathWithOvalInRect(dot).fill();
            return;
        };
        let (left, up) = f64::from(course).to_radians().sin_cos();
        // A spot on the arrow, as if it points up.
        let at = |x: f64, y: f64| {
            NSPoint::new(middle.x + radius * (x * up - y * left), middle.y + radius * (x * left + y * up))
        };
        let arrow = NSBezierPath::bezierPath();
        arrow.moveToPoint(at(0.0, 0.78));
        arrow.lineToPoint(at(0.4, -0.5));
        arrow.lineToPoint(at(0.0, -0.26));
        arrow.lineToPoint(at(-0.4, -0.5));
        arrow.closePath();
        arrow.setLineJoinStyle(NSLineJoinStyle::Round);
        arrow.setLineWidth(key * 0.12);
        black(0.5).setStroke();
        arrow.stroke();
        self.paint.color.setFill();
        arrow.fill();
    }

    /// The mouse, with an arrow for the way the screen turns and how many degrees it was.
    fn draw_mouse(&self, area: NSRect, key: f64) {
        let (x, y) = (area.origin.x + area.size.width / 2.0, area.origin.y + area.size.height / 2.0);
        let palm = self.draw_mouse_body(x, y, key, self.lit.clicks);
        let shot = self.lit.shot.filter(|_| self.shots);
        if let Some(ring) = shot.and_then(|shot| self.paint.shot_ring(shot)) {
            draw_ring(mouse_body(x, y, key), key * MOUSE_CORNER, key, ring);
        }
        if self.lit.turn.is_some() {
            draw_text(&format!("{}°", self.lit.swung), palm, key * 0.36, &white(1.0));
        }
        for turn in [Turn::Left, Turn::Right] {
            let arrow = arrow_shape(x + side(turn) * key * 0.95, y, key, side(turn));
            // A dark edge, so it can be seen against a bright sky too.
            arrow.setLineWidth(key * 0.18);
            black(0.5).setStroke();
            arrow.stroke();
            if self.lit.turn == Some(turn) { self.paint.color.setFill() } else { white(0.3).setFill() }
            arrow.fill();
        }
    }

    /// The mouse, moving the way the user's hand should.
    fn draw_moving_mouse(&self, area: NSRect, key: f64, play: &Moment) {
        let half = key * MOUSE_WIDTH / 2.0;
        let x = area.origin.x + half + (area.size.width - 2.0 * half) * f64::from(play.mouse) / 1000.0;
        let y = area.origin.y + area.size.height / 2.0;
        // The replay clicks for the user.
        let clicks = if play.watch { [play.click, false] } else { self.lit.clicks };
        let palm = self.draw_mouse_body(x, y, key, clicks);
        let step = play.step.map(|step| self.steps[step]).filter(|step| step.degrees > 0.0);
        if let Some(step) = step {
            self.paint.color.setFill();
            arrow_shape(x, palm.origin.y + palm.size.height / 2.0, key * 1.2, side(step.turn)).fill();
        }
        let wrong = play.wrong_turn || play.is_bad_shot();
        if let Some(ring) = self.paint.ring(step.is_some() || play.click, wrong) {
            draw_ring(mouse_body(x, y, key), key * MOUSE_CORNER, key, ring);
        }
    }

    /// The mouse with its two buttons. Returns the empty part below them.
    fn draw_mouse_body(&self, x: f64, y: f64, key: f64, clicks: [bool; 2]) -> NSRect {
        let body = mouse_body(x, y, key);
        let NSRect { origin, size } = body;
        let shape = rounded(body, key * MOUSE_CORNER);
        black(0.5).setFill();
        shape.fill();
        let split = y + size.height * 0.08;
        let (half, tall) = (size.width / 2.0, origin.y + size.height - split);

        NSGraphicsContext::saveGraphicsState_class();
        shape.addClip();
        self.paint.color.setFill();
        for (button, left) in [origin.x, x].into_iter().enumerate() {
            if clicks[button] {
                NSBezierPath::fillRect(rect(left, split, half, tall));
            }
        }
        NSGraphicsContext::restoreGraphicsState_class();

        let lines = NSBezierPath::bezierPath();
        lines.moveToPoint(NSPoint::new(origin.x, split));
        lines.lineToPoint(NSPoint::new(origin.x + size.width, split));
        lines.moveToPoint(NSPoint::new(x, split));
        lines.lineToPoint(NSPoint::new(x, origin.y + size.height));
        white(0.5).setStroke();
        for path in [&shape, &lines] {
            path.setLineWidth((key / 24.0).max(1.0));
            path.stroke();
            if clicks == [true; 2] {
                black(0.5).setStroke(); // or the line between them would vanish
            }
        }
        rect(origin.x, origin.y, size.width, split - origin.y)
    }

    /// The path of the mouse in a lesson: this step, and where the mouse is.
    fn draw_path(&self, track: NSRect, play: &Moment) {
        let shape = draw_track(track);
        let height = track.size.height;
        let at = |part: f64| track.origin.x + height / 2.0 + (track.size.width - height) * part;
        if let Some(step) = play.step {
            let path = mouse_path(&self.steps);
            let (from, to) = (at(path[step].min(path[step + 1])), at(path[step].max(path[step + 1])));
            if to > from {
                self.paint.color.colorWithAlphaComponent(0.35).setFill();
                rounded(rect(from - height / 2.0, track.origin.y, to - from + height, height), height / 2.0).fill();
            }
        }
        white(0.4).setStroke();
        shape.stroke();
        let x = at(f64::from(play.mouse) / 1000.0);
        self.paint.color.setFill();
        rounded(rect(x - height / 2.0, track.origin.y, height, height).inset(height * 0.1), height / 2.0).fill();
    }

    /// How fast the user is, in a shooting lesson. Left of the line they are slow enough.
    fn draw_speed_bar(&self, track: NSRect, speed: u32) {
        let shape = draw_track(track);
        let far = |speed: u32| track.size.width * f64::from(speed.min(100)) / 100.0;
        let fill = |from: f64, to: f64, solid: f64| {
            self.paint.color.colorWithAlphaComponent(solid).setFill();
            NSBezierPath::fillRect(rect(track.origin.x + from, track.origin.y, to - from, track.size.height));
        };
        NSGraphicsContext::saveGraphicsState_class();
        shape.addClip();
        fill(0.0, far(STEADY), 0.3);
        fill(0.0, far(speed), 1.0);
        NSGraphicsContext::restoreGraphicsState_class();
        white(0.4).setStroke();
        shape.stroke();
        draw_mark(track.origin.x + far(STEADY), track);
    }

    /// How far the screen turned, from the middle to the side it turns to.
    fn draw_bar(&self, track: NSRect) {
        const FULL: f64 = 60.0; // degrees
        let shape = draw_track(track);
        let height = track.size.height;
        let half = track.size.width / 2.0;
        let middle = track.origin.x + half;
        let far = |degrees: f64| half * (degrees / FULL).clamp(0.0, 1.0);
        let swung = f64::from(self.lit.swung);
        if let Some(turn) = self.lit.turn {
            NSGraphicsContext::saveGraphicsState_class();
            shape.addClip();
            self.paint.color.setFill();
            let start = if turn == Turn::Left { middle - far(swung) } else { middle };
            NSBezierPath::fillRect(rect(start, track.origin.y, far(swung), height));
            NSGraphicsContext::restoreGraphicsState_class();
        }
        white(0.4).setStroke();
        shape.stroke();
        white(0.5).setFill();
        NSBezierPath::fillRect(rect(middle - 0.5, track.origin.y, 1.0, height));
        // The line to stay behind. Past it, the user turns so fast that it slows them down.
        if let (Some(turn), Some(room)) = (self.lit.turn, self.lit.room) {
            draw_mark(middle + side(turn) * far(swung + f64::from(room)), track);
        }
    }
}

/// -1 for left, 1 for right.
fn side(turn: Turn) -> f64 {
    if turn == Turn::Left { -1.0 } else { 1.0 }
}

/// The keys of a step, like "WA".
fn step_words(step: &Step) -> String {
    if step.is_flick() {
        return "flick".to_owned();
    } else if step.click {
        return "click".to_owned();
    } else if step.stop {
        return if step.keys().is_empty() { "let go".to_owned() } else { format!("tap {}", step.keys()) };
    }
    let keys: String = ["W", "A", "S", "D"].into_iter().zip(step.keys).filter(|key| key.1).map(|key| key.0).collect();
    match (keys.is_empty(), step.space) {
        (_, false) => keys,
        (true, true) => "Space".to_owned(),
        (false, true) => format!("{keys} + Space"),
    }
}

/// A line around the outside.
fn draw_ring(area: NSRect, corner: f64, key: f64, color: &NSColor) {
    let out = key * (SPACE_IN_RING + RING / 2.0);
    let shape = rounded(area.inset(-out), corner + out);
    // Dark on both sides, so it can be seen on any background.
    shape.setLineWidth(key * (RING + SPACE_IN_RING));
    black(0.45).setStroke();
    shape.stroke();
    shape.setLineWidth(key * RING);
    color.setStroke();
    shape.stroke();
}

fn draw_key(name: &str, area: NSRect, key: f64, text: f64, down: bool, paint: &Paint, ring: Option<&NSColor>) {
    let line = (key / 24.0).max(1.0);
    let corner = key * 0.2;
    let shape = rounded(area.inset(line / 2.0), corner);
    if down { paint.color.setFill() } else { black(0.5).setFill() }
    shape.fill();
    shape.setLineWidth(line);
    white(if down { 0.9 } else { 0.3 }).setStroke();
    shape.stroke();
    let ink = if !down { white(0.85) } else if paint.bright { black(0.9) } else { white(1.0) };
    draw_text(name, area, text * 0.42, &ink);
    if let Some(ring) = ring {
        draw_ring(area, corner, key, ring);
    }
}

/// If the user stood still when they shot, and what to do better.
fn draw_shot(area: NSRect, key: f64, shot: Shot, tips: bool, ring: Option<&NSColor>) {
    let wide = (key * 6.4).min(area.size.width);
    let place = rect(area.origin.x + (area.size.width - wide) / 2.0, area.origin.y, wide, area.size.height);
    black(0.6).setFill();
    rounded(place, key * 0.3).fill();
    let mut line = place;
    if let Some(more) = shot.say_more().filter(|_| tips) {
        line.size.height /= 2.0;
        draw_text(&more, line.inset(key * 0.04), key * 0.31, &white(0.75));
        line.origin.y += line.size.height * 0.92;
    }
    draw_text(shot.say(), line, key * 0.36, &white(1.0));
    if let Some(ring) = ring {
        draw_ring(place, key * 0.3, key, ring);
    }
}

/// How tall the speed is without the dial, compared to one key.
const LONE_SPEED: f64 = 1.3;

/// The number, as big as it fits.
fn draw_speed(speed: u32, area: NSRect, key: f64) {
    let line = (key / 24.0).max(1.0);
    let shape = rounded(area.inset(line / 2.0), key * 0.2);
    black(0.5).setFill();
    shape.fill();
    shape.setLineWidth(line);
    white(0.3).setStroke();
    shape.stroke();
    draw_text(&speed.to_string(), area, area.size.height.min(key) * 0.72, &white(1.0));
}

/// Compared to one key
const MOUSE_WIDTH: f64 = 1.05;
const MOUSE_HEIGHT: f64 = 1.6;
const MOUSE_CORNER: f64 = 0.48;

fn mouse_body(x: f64, y: f64, key: f64) -> NSRect {
    let (width, height) = (key * MOUSE_WIDTH, key * MOUSE_HEIGHT);
    rect(x - width / 2.0, y - height / 2.0, width, height)
}

/// A small triangle that points left (-1) or right (1).
fn arrow_shape(x: f64, y: f64, key: f64, side: f64) -> Retained<NSBezierPath> {
    let arrow = NSBezierPath::bezierPath();
    arrow.moveToPoint(NSPoint::new(x + side * key * 0.17, y));
    arrow.lineToPoint(NSPoint::new(x - side * key * 0.13, y + key * 0.22));
    arrow.lineToPoint(NSPoint::new(x - side * key * 0.13, y - key * 0.22));
    arrow.closePath();
    arrow.setLineJoinStyle(NSLineJoinStyle::Round);
    arrow
}

fn draw_track(track: NSRect) -> Retained<NSBezierPath> {
    let shape = rounded(track, track.size.height / 2.0);
    black(0.5).setFill();
    shape.fill();
    shape.setLineWidth(1.0);
    shape
}

/// A small upright line across the bar.
fn draw_mark(x: f64, track: NSRect) {
    let height = track.size.height;
    let mark = rect(x - height * 0.12, track.origin.y - height * 0.3, height * 0.24, height * 1.6);
    let mark = rounded(mark, height * 0.1);
    white(1.0).setFill();
    mark.fill();
    mark.setLineWidth(1.0);
    black(0.6).setStroke();
    mark.stroke();
}

/// Draws text in the middle of `area`. Returns how wide it is.
fn draw_text(text: &str, area: NSRect, size: f64, ink: &NSColor) -> f64 {
    thread_local! {
        /// Measuring text is slow, and there are only a few of them.
        static SIZES: RefCell<HashMap<(String, u64), NSSize>> = RefCell::default();
    }
    let font = NSFont::monospacedDigitSystemFontOfSize_weight(size, semibold());
    // SAFETY: constants set by AppKit before any code of ours runs.
    let names = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let style = NSDictionary::<NSString, AnyObject>::from_slices(&names, &[&*font as &AnyObject, ink as &AnyObject]);
    let words = NSString::from_str(text);
    let whole = SIZES.with_borrow_mut(|sizes| {
        if sizes.len() > 500 {
            sizes.clear(); // the user is dragging the size slider
        }
        let measured = sizes.entry((text.to_owned(), size.to_bits()));
        // SAFETY: a font and a color are what these two names ask for.
        *measured.or_insert_with(|| unsafe { words.sizeWithAttributes(Some(&style)) })
    });
    let x = area.origin.x + (area.size.width - whole.width) / 2.0;
    let y = area.origin.y + (area.size.height - whole.height) / 2.0;
    // SAFETY: as above.
    unsafe { words.drawAtPoint_withAttributes(NSPoint::new(x, y), Some(&style)) };
    whole.width
}
