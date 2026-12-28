//! Guesses which way the user really moves, and how fast.
//!
//! In the air you keep flying the old way, even when you look somewhere else. We can't see
//! the player in the game, so this moves along with the same keys and mouse, by the rules of
//! Counter-Strike's air physics. It can't know about walls, slopes and exact landings, so it
//! is a guess. `flight` guesses too, but it plays safe to never cry wolf about a turn. This
//! one follows everything, also when the user brakes.
//!
//! Speeds are counted in pushes, like in `flight`.

use std::time::{Duration, Instant};

use crate::flight::{RUN, TICKS, push_in_air};
use crate::strafe::{Keys, angle_of, wrap};

/// The number on the counter for running. Then 150 is one and a half times as fast.
pub const RUNNING: u32 = 100;
/// The most the counter shows, so it always fits.
const MOST: f64 = 99.9;
/// Slower than this is standing still.
const STILL: f64 = 0.3;
/// On the ground: how much of your speed you lose in a second, the speed below which that does
/// not get less any more, and how much a key adds in a second.
const FRICTION: f64 = 5.2;
const SLOW: f64 = 3.2;
const PULL: f64 = 55.0;
/// With those three, the opposite key takes this long from running to standing, in
/// milliseconds. Guides for Counter-Strike 2 say 110 to 125.
pub const STOP: u32 = 121;
/// How long hops that are slower than running need to get you going, in seconds. You only
/// touch the ground now and then.
const HOP_GRIP: f64 = 0.35;

#[derive(Clone, Default)]
pub struct Course {
    /// Where the user looks, in degrees left of where they began.
    look: f64,
    x: f64,
    y: f64,
    /// The keys since the last step.
    keys: Keys,
    /// Time that is not enough for a whole tick yet, in seconds.
    rest: f64,
    last: Option<Instant>,
}

impl Course {
    /// The screen turned `right` degrees to the right since the last step, and from now on
    /// these keys are down. In a game with a `quick` of 2 the ground stops you twice as fast.
    pub fn step(&mut self, right: f64, keys: Keys, jumping: bool, quick: f64, now: Instant) {
        let time = self.last.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f64()).min(0.05);
        self.last = Some(now);
        self.look = wrap(self.look - right);
        let keys = std::mem::replace(&mut self.keys, keys);
        let push = angle_of(keys).map(|angle| self.look + angle);
        if !jumping {
            self.rest = 0.0;
            self.walk(push, time * quick);
            return;
        }
        self.rest += time * TICKS;
        while self.rest >= 1.0 {
            self.rest -= 1.0;
            if let Some(push) = push {
                push_in_air(&mut self.x, &mut self.y, push);
            }
        }
        let speed = self.x.hypot(self.y);
        if push.is_some() && speed < RUN * 0.9 {
            let (y, x) = push.unwrap_or(0.0).to_radians().sin_cos();
            let part = (time / HOP_GRIP).min(1.0);
            self.x += (RUN * x - self.x) * part;
            self.y += (RUN * y - self.y) * part;
        } else if push.is_some() && speed < RUN {
            // Nearly there, so only the speed grows. The keys must not bend a good strafe.
            self.scale(1.0 + (RUN / speed - 1.0) * (time / HOP_GRIP).min(1.0));
        } else if speed > MOST {
            self.scale(MOST / speed);
        }
    }

    fn scale(&mut self, by: f64) {
        self.x *= by;
        self.y *= by;
    }

    /// On the ground, friction slows you down and a key pulls you its way, up to running.
    fn walk(&mut self, push: Option<f64>, mut time: f64) {
        while time > 0.0 {
            let tick = time.min(0.002);
            time -= tick;
            let speed = self.x.hypot(self.y);
            if speed > 0.0 {
                self.scale((1.0 - speed.max(SLOW) * FRICTION * tick / speed).max(0.0));
            }
            if let Some(push) = push {
                let (y, x) = push.to_radians().sin_cos();
                let add = (RUN - self.x * x - self.y * y).clamp(0.0, PULL * tick);
                self.x += add * x;
                self.y += add * y;
            }
        }
    }

    pub fn moving(&self) -> bool {
        self.x.hypot(self.y) > STILL
    }

    /// True if it changes by itself, so it needs another step soon. Somebody who turns around
    /// stands still for a moment too, but a key is still down then.
    pub fn is_busy(&self) -> bool {
        self.moving() || self.keys.contains(&true)
    }

    /// Which way the user moves, in degrees left of where they look. `None` if they stand.
    pub fn angle(&self) -> Option<f64> {
        self.moving().then(|| wrap(self.y.atan2(self.x).to_degrees() - self.look))
    }

    /// How fast the user moves the way this key (W, A, S or D) points. 1 is running, and below
    /// zero is the other way.
    pub fn along(&self, key: usize) -> f64 {
        let way = key as f64 * 90.0; // left of where they look
        self.angle().map_or(0.0, |angle| self.x.hypot(self.y) / RUN * (angle - way).to_radians().cos())
    }

    /// The key that points where the user goes, or nearly.
    pub fn main_key(&self) -> Option<usize> {
        self.angle().map(|angle| (angle / 90.0).round().rem_euclid(4.0) as usize)
    }

    /// True if these keys keep the user going the way they already move.
    pub fn pushes_on(&self, keys: Keys) -> bool {
        angle_of(keys).zip(self.angle()).is_some_and(|(push, angle)| wrap(push - angle).abs() < 80.0)
    }

    /// True if these keys slow the user down, so they counter strafe.
    pub fn pushes_back(&self, keys: Keys) -> bool {
        angle_of(keys).zip(self.angle()).is_some_and(|(push, angle)| wrap(push - angle).abs() > 100.0)
    }

    /// How long it takes to get this slow on the ground with these keys. Half a second at most.
    pub fn time_until(&self, slow: u32, keys: Keys, quick: f64) -> Duration {
        let mut later = self.clone();
        let push = angle_of(keys).map(|angle| later.look + angle);
        let ms = (0..500).find(|_| {
            let there = later.speed() <= slow;
            later.walk(push, quick / 1000.0);
            there
        });
        Duration::from_millis(ms.unwrap_or(500))
    }

    /// The speed for every millisecond after running to the right, with these keys. 1 is running.
    /// It ends when the user stands.
    pub fn slow_down(keys: Keys, quick: f64, ms: u32) -> Vec<f64> {
        let mut course = Self { y: -RUN, ..Self::default() };
        let speeds = (0..ms).map(|_| {
            let speed = course.x.hypot(course.y) / RUN;
            course.walk(angle_of(keys), quick / 1000.0);
            speed
        });
        let mut speeds: Vec<_> = speeds.collect();
        // From the lowest on they would run the other way.
        let stands = speeds.iter().position(|&speed| speed < 0.02).unwrap_or(speeds.len());
        speeds.iter_mut().skip(stands).for_each(|speed| *speed = 0.0);
        speeds
    }

    /// The number for the counter.
    pub fn speed(&self) -> u32 {
        (self.x.hypot(self.y) / RUN * f64::from(RUNNING)).round() as u32
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const W: Keys = [true, false, false, false];
    const A: Keys = [false, true, false, false];
    const S: Keys = [false, false, true, false];
    const D: Keys = [false, false, false, true];
    const NONE: Keys = [false; 4];

    /// Something that moves along, 250 times a second.
    struct Player(Course, Instant);

    impl Player {
        /// Runs forward until up to speed.
        fn running() -> Self {
            let mut player = Self(Course::default(), Instant::now());
            player.go(1.0, 0.0, W, false);
            player
        }

        /// Turns this many degrees a second to the right.
        fn go(&mut self, seconds: f64, right: f64, keys: Keys, jumping: bool) {
            for _ in 0..(seconds * 250.0) as u32 {
                self.1 += Duration::from_millis(4);
                self.0.step(right * 0.004, keys, jumping, 1.0, self.1);
            }
        }

        fn angle(&self) -> f64 {
            self.0.angle().unwrap()
        }
    }

    #[test]
    fn running_goes_where_the_keys_point_and_letting_go_stops() {
        for (keys, angle) in [(W, 0.0), (A, 90.0), (D, -90.0)] {
            let mut player = Player::running();
            player.go(1.0, 0.0, keys, false);
            assert!((player.angle() - angle).abs() < 1.0, "{}", player.angle());
            assert!(player.0.speed().abs_diff(RUNNING) <= 1);
        }
        let mut player = Player::running();
        player.go(1.0, 0.0, NONE, false);
        assert_eq!((player.0.angle(), player.0.speed()), (None, 0));
    }

    #[test]
    fn the_other_key_stops_you_as_fast_as_the_guides_say() {
        let time = |keys, slow| Player::running().0.time_until(slow, keys, 1.0).as_millis();
        assert!((70..=85).contains(&time(S, 34)) && (110..=130).contains(&time(S, 0)), "{} {}", time(S, 34), time(S, 0));
        assert!((195..=215).contains(&time(NONE, 34)) && (370..=415).contains(&time(NONE, 0)), "{}", time(NONE, 0));
        assert_eq!(time(S, 0), u128::from(STOP));
        let player = Player::running().0;
        assert!(player.time_until(0, S, 2.0).as_millis().abs_diff(u128::from(STOP / 2)) <= 1);
        assert!((player.along(0) - 1.0).abs() < 0.01 && (player.along(2) + 1.0).abs() < 0.01 && player.along(1).abs() < 0.01);
        assert!(player.pushes_on(W) && !player.pushes_on(S) && !player.pushes_on(A) && player.main_key() == Some(0));
    }

    #[test]
    fn looking_around_in_the_air_does_not_change_the_flight() {
        let mut player = Player::running();
        player.go(0.5, 180.0, NONE, true); // a quarter circle to the right
        assert!((player.angle() - 90.0).abs() < 1.0, "we now fly to the left: {}", player.angle());
        assert!(player.0.speed().abs_diff(RUNNING) <= 1);
        player.go(1.0, 180.0, NONE, true);
        assert!((player.angle() + 90.0).abs() < 1.0, "and now to the right: {}", player.angle());
    }

    #[test]
    fn good_strafes_get_faster_and_the_flight_follows_the_screen() {
        let mut player = Player::running();
        for _ in 0..8 {
            player.go(0.25, -120.0, A, true);
            player.go(0.25, 120.0, D, true);
            assert!(player.angle().abs() < 45.0, "{}", player.angle());
        }
        let fast = player.0.speed();
        assert!((140..200).contains(&fast), "{fast}"); // v² grows by about 0.5 a tick
        // The wrong key for each turn is a brake.
        for _ in 0..4 {
            player.go(0.25, -120.0, D, true);
            player.go(0.25, 120.0, A, true);
        }
        assert!(player.0.speed() < fast, "{}", player.0.speed());
    }

    #[test]
    fn pushing_back_brakes_and_then_goes_the_other_way() {
        let mut player = Player::running();
        player.go(0.02, 0.0, S, true);
        assert!(player.0.speed() < RUNNING / 4, "{}", player.0.speed());
        player.go(2.0, 0.0, S, true);
        assert!(player.angle().abs() > 179.0 && player.0.speed().abs_diff(RUNNING) <= 2);
    }

    #[test]
    fn the_counter_never_gets_too_long() {
        let mut player = Player::running();
        player.go(200.0, -30.0, A, true);
        assert!((500..1000).contains(&player.0.speed()), "{}", player.0.speed());
    }
}
