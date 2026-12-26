//! Moves the screen left and right for the user, like a hand on the mouse would.
//!
//! It only ever adds its own movement on top of the user's, and takes all of it back at the
//! end. So the user can aim as usual, and always ends up looking where they aimed.
//!
//! Angles are in degrees, and left is positive.

use std::time::{Duration, Instant};

/// How fast the screen goes back to the middle at the end, in degrees a second.
const HOME_SPEED: f64 = 250.0;
/// How long the quick look back takes while changing direction.
const FLICK: Duration = Duration::from_millis(90);
/// The least a swing must reach to change direction. Keys only come in steps of 45 degrees.
const LEAST_REACH: f64 = 23.0;
/// The least speed for a swing that changes direction, in degrees a second.
const LEAST_SPEED: f64 = 200.0;
/// How long the test spin takes.
const SPIN: Duration = Duration::from_millis(1500);

/// How the user wants the screen to move.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// How far to swing to each side.
    pub angle: f64,
    /// How many times a second to go from one side to the other.
    pub swings: f64,
    /// Every swing a bit different and with a soft start and end.
    pub natural: bool,
}

/// What the screen should be doing right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Job {
    /// Go back to where the user is aiming, and stay there.
    Rest,
    /// Swing evenly from side to side.
    Weave,
    /// Change the flight direction: slow swings to this side (1 left, -1 right), quick ones back.
    Bend(f64),
}

/// One movement from one angle to another.
#[derive(Clone, Copy)]
struct Leg {
    from: f64,
    to: f64,
    start: Instant,
    time: Duration,
    soft: bool,
}

impl Leg {
    fn at(&self, now: Instant) -> f64 {
        let part = now.saturating_duration_since(self.start).as_secs_f64() / self.time.as_secs_f64().max(0.001);
        let part = part.min(1.0);
        let part = if self.soft { (1.0 - (part * std::f64::consts::PI).cos()) / 2.0 } else { part };
        self.from + (self.to - self.from) * part
    }

    fn done(&self, now: Instant) -> bool {
        now >= self.start + self.time
    }

    /// 1 when going left, -1 when going right.
    fn side(&self) -> f64 {
        (self.to - self.from).signum()
    }
}

pub struct Swing {
    job: Job,
    leg: Option<Leg>,
    /// How far we have turned the screen away from where the user is aiming.
    angle: f64,
    /// The same in mouse pixels, right is positive. Counting whole pixels means that going
    /// back to the middle takes back exactly what we added.
    pixels: i64,
    spinning: bool,
}

impl Default for Swing {
    fn default() -> Self {
        Self { job: Job::Rest, leg: None, angle: 0.0, pixels: 0, spinning: false }
    }
}

impl Swing {
    /// True while the screen is moving or still has to go back.
    pub fn busy(&self) -> bool {
        self.leg.is_some() || self.job != Job::Rest
    }

    /// Which way the screen is swinging: 1 left, -1 right, 0 not at all.
    pub fn side(&self) -> f64 {
        self.leg.map_or(0.0, |leg| leg.side())
    }

    /// Turns the screen one full circle, to show that the "full turn" setting is right.
    pub fn spin(&mut self, side: f64, now: Instant) {
        *self = Self { spinning: true, ..Self::default() };
        let start = now + Duration::from_millis(500);
        self.leg = Some(Leg { from: 0.0, to: 360.0 * side, start, time: SPIN, soft: true });
    }

    /// Moves on to `now`. Returns how far the mouse has to move sideways, in pixels.
    /// `roll` gives random numbers from -1 to 1.
    pub fn step(&mut self, job: Job, style: &Style, pixels_per_degree: f64, now: Instant, roll: fn() -> f64) -> i64 {
        if self.spinning && self.leg.is_some_and(|leg| leg.done(now)) {
            let last = -(self.leg.map_or(0.0, |leg| leg.to) * pixels_per_degree).round() as i64 - self.pixels;
            *self = Self::default();
            return last;
        }
        if !self.spinning {
            let changed = job != self.job;
            self.job = job;
            if changed || self.leg.is_some_and(|leg| leg.done(now)) {
                self.angle = self.leg.map_or(self.angle, |leg| leg.at(now));
                self.leg = self.next(changed, style, now, roll);
            }
        }
        if let Some(leg) = self.leg {
            self.angle = leg.at(now);
        }
        let pixels = -(self.angle * pixels_per_degree).round() as i64;
        let move_by = pixels - self.pixels;
        self.pixels = pixels;
        move_by
    }

    /// Plans the next movement.
    fn next(&self, changed: bool, style: &Style, now: Instant, roll: fn() -> f64) -> Option<Leg> {
        let speed = 2.0 * style.angle * style.swings;
        // From 0 to 1.
        let chance = |most: f64| if style.natural { (roll() + 1.0) / 2.0 * most } else { 0.0 };
        let last = self.leg.map_or(0.0, |leg| leg.side());
        let (to, time) = match self.job {
            Job::Rest => {
                if self.angle == 0.0 {
                    return None;
                }
                (0.0, self.angle.abs() / HOME_SPEED)
            }
            Job::Weave => {
                let side = if last == 0.0 { if roll() < 0.0 { -1.0 } else { 1.0 } } else { -last };
                let to = side * style.angle * (1.0 - chance(0.4));
                (to, (to - self.angle).abs() / speed * (1.0 + chance(0.4) - chance(0.2)))
            }
            Job::Bend(side) => {
                let reach = style.angle.max(LEAST_REACH);
                // The quick look back comes first, unless we are already there.
                let there = self.angle * side < 12.0 - reach;
                let back = if changed { !there } else { last == side };
                if back {
                    (-side * reach, FLICK.as_secs_f64() * (1.0 + chance(0.3)))
                } else {
                    let to = side * reach * (1.0 - chance(0.1));
                    (to, (to - self.angle).abs() / speed.max(LEAST_SPEED))
                }
            }
        };
        let soft = style.natural || self.job == Job::Rest;
        Some(Leg { from: self.angle, to, start: now, time: Duration::from_secs_f64(time.max(0.02)), soft })
    }
}
