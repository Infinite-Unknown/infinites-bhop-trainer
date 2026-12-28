//! The pictures at the top of each tab.

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBezierPath, NSColor, NSLineCapStyle, NSLineJoinStyle, NSTextAlignment, NSTextField, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::controls::{label, semibold};
use crate::course::Course;
use crate::hop::{self, Timing};
use crate::shoot::STEADY;
use crate::strafe::Keys;

const HEIGHT: f64 = 96.0;

/// Fills the rounded background and keeps the drawing inside it.
pub fn draw_panel(area: NSRect) {
    let panel = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, 14.0, 14.0);
    NSColor::quaternarySystemFillColor().setFill();
    panel.fill();
    panel.addClip();
}

define_class!(
    /// Draws the hops: a pad for each time space is down, a jump for each gap.
    // SAFETY: NSView may be subclassed, and there is no Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    pub struct Trail;

    impl Trail {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let (timing, random) = {
                let state = hop::state();
                let settings = state.configs.settings();
                (settings.timing(), settings.random)
            };
            draw_trail(self.bounds(), timing, random);
        }
    }
);

fn draw_trail(area: NSRect, timing: Timing, random: u32) {
    const SHOWN_MS: f64 = 400.0;
    const GROUND: f64 = 22.0;
    const PAD_HEIGHT: f64 = 6.0;

    draw_panel(area);

    // Mixed-up looking, but the same every time, so the picture does not flicker.
    let mut turn = 0.0_f64;
    let mut ms = |base: u32| {
        turn += 1.0;
        let roll = ((turn * 12.9898).sin() * 43758.5453).rem_euclid(1.0) * 2.0 - 1.0;
        hop::vary(base, random, roll).as_secs_f64() * 1000.0
    };
    let scale = area.size.width / SHOWN_MS;
    let pads = NSBezierPath::bezierPath();
    let jumps = NSBezierPath::bezierPath();
    let mut x = 16.0;
    while x < area.size.width {
        let (down, up) = (ms(timing.down), ms(timing.up));
        let (pad, jump) = (down * scale, up * scale);
        let rect = NSRect::new(NSPoint::new(x, GROUND - PAD_HEIGHT), NSSize::new(pad, PAD_HEIGHT));
        let corner = (pad / 2.0).min(PAD_HEIGHT / 2.0);
        pads.appendBezierPathWithRoundedRect_xRadius_yRadius(rect, corner, corner);
        let ground = GROUND + 5.0;
        // The curve only reaches half as high as its control point.
        let peak = GROUND + 2.0 * (24.0 + up * 0.28);
        jumps.moveToPoint(NSPoint::new(x + pad, ground));
        jumps.curveToPoint_controlPoint(
            NSPoint::new(x + pad + jump, ground),
            NSPoint::new(x + pad + jump / 2.0, peak),
        );
        x += pad + jump;
    }
    jumps.setLineWidth(2.0);
    jumps.setLineCapStyle(NSLineCapStyle::Round);
    NSColor::secondaryLabelColor().setStroke();
    jumps.stroke();
    NSColor::controlAccentColor().setFill();
    pads.fill();
}

impl Trail {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: NSView's plain init is always fine to call.
        let trail: Retained<Self> = unsafe { msg_send![Self::alloc(mtm), init] };
        fix_height(&trail, HEIGHT);
        trail
    }
}

define_class!(
    /// Draws a strafe seen from above: the path bends left with A and right with D.
    // SAFETY: NSView may be subclassed, and there is no Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    pub struct Weave;

    impl Weave {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            draw_weave(self.bounds());
        }
    }
);

/// How far apart the bends are, and how far the path swings.
const BEND: f64 = 93.0;
const SWING: f64 = 20.0;
/// The size of the little key next to each bend.
const KEY: f64 = 22.0;

/// The middle of the key next to bend number `n`. It sits on the inside of the bend.
fn key_spot(n: usize) -> (f64, f64) {
    let side = if n % 2 == 0 { -1.0 } else { 1.0 };
    (BEND * (n as f64 + 0.5), HEIGHT / 2.0 - side * 4.0)
}

fn draw_weave(area: NSRect) {
    draw_panel(area);
    let path = NSBezierPath::bezierPath();
    let middle = area.size.height / 2.0;
    path.moveToPoint(NSPoint::new(0.0, middle));
    let steps = area.size.width as usize / 2;
    for x in (1..=steps).map(|step| step as f64 * 2.0) {
        let y = middle - (x / BEND * std::f64::consts::PI).sin() * SWING * 1.6;
        path.lineToPoint(NSPoint::new(x, y));
    }
    path.setLineWidth(4.0);
    path.setLineCapStyle(NSLineCapStyle::Round);
    NSColor::controlAccentColor().setStroke();
    path.stroke();
}

impl Weave {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: NSView's plain init is always fine to call.
        let weave: Retained<Self> = unsafe { msg_send![Self::alloc(mtm), init] };
        fix_height(&weave, HEIGHT);
        // The path starts by dipping, which is a bend to the left when flying to the right.
        for (n, key) in ["A", "D", "A", "D"].into_iter().enumerate() {
            let letter: Retained<NSTextField> = label(&NSString::from_str(key), 15.0, semibold(), mtm);
            letter.setAlignment(NSTextAlignment::Center);
            let (x, y) = key_spot(n);
            let corner = NSPoint::new(x - KEY / 2.0, y - KEY / 2.0);
            letter.setFrame(NSRect::new(corner, NSSize::new(KEY, KEY)));
            weave.addSubview(&letter);
        }
        weave
    }
}

define_class!(
    /// Draws a counter strafe: the speed falls much faster with the other key.
    // SAFETY: NSView may be subclassed, and there is no Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    pub struct Stop;

    impl Stop {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let quick = hop::state().configs.settings().quick();
            draw_stop(self.bounds(), quick);
        }
    }
);

/// Where the user lets go, and how much time fits in the picture.
const LET_GO: f64 = 120.0;
const STOP_MS: f64 = 420.0;

fn draw_stop(area: NSRect, quick: f64) {
    draw_panel(area);
    let (low, high) = (14.0, 72.0);
    let height = |speed: f64| low + (high - low) * speed;
    let steady = height(f64::from(STEADY) / 100.0);
    // In here you hit.
    NSColor::controlAccentColor().colorWithAlphaComponent(0.16).setFill();
    NSBezierPath::fillRect(NSRect::new(NSPoint::ZERO, NSSize::new(area.size.width, steady)));

    const NONE: Keys = [false; 4];
    let left = area.size.width - LET_GO;
    // The real curves for this game, from running to the right until standing.
    let curve = |keys: Keys| {
        let path = NSBezierPath::bezierPath();
        path.moveToPoint(NSPoint::new(0.0, high));
        for (ms, speed) in Course::slow_down(keys, quick, STOP_MS as u32).into_iter().enumerate() {
            path.lineToPoint(NSPoint::new(LET_GO + left * ms as f64 / STOP_MS, height(speed)));
        }
        path.setLineCapStyle(NSLineCapStyle::Round);
        path.setLineJoinStyle(NSLineJoinStyle::Round);
        path
    };
    let slide = curve(NONE);
    slide.setLineWidth(2.0);
    NSColor::tertiaryLabelColor().setStroke();
    slide.stroke();
    let stop = curve([false, true, false, false]);
    stop.setLineWidth(4.0);
    NSColor::controlAccentColor().setStroke();
    stop.stroke();
}

impl Stop {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: NSView's plain init is always fine to call.
        let stop: Retained<Self> = unsafe { msg_send![Self::alloc(mtm), init] };
        fix_height(&stop, HEIGHT);
        for (text, x, y, width) in [
            ("hold D", 12.0, 48.0, 90.0),
            ("tap A", 98.0, 34.0, 50.0),
            ("only let go", 258.0, 44.0, 100.0),
            ("shoot here", 12.0, 9.0, 90.0),
        ] {
            let words = label(&NSString::from_str(text), 12.0, semibold(), mtm);
            words.setTextColor(Some(&NSColor::secondaryLabelColor()));
            words.setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(width, 18.0)));
            stop.addSubview(&words);
        }
        stop
    }
}

pub fn fix_height(view: &NSView, height: f64) {
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    view.heightAnchor().constraintEqualToConstant(height).setActive(true);
}
