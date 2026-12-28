//! Guesses which way the user really moves, and how fast.
//!
//! In the air you keep flying the old way, even when you look somewhere else. We can't see
//! the player in the game, so this moves along with the same keys and mouse, by the rules of
//! Counter-Strike's air physics. It can't know about walls, slopes and exact landings, so it
//! is a guess. `flight` guesses too, but it plays safe to never cry wolf about a turn. This
//! one follows everything, also when the user brakes.
//!
//! Speeds are counted in pushes, like in `flight`.

use std::time::Instant;

use crate::flight::{RUN, TICKS, push_in_air};
use crate::strafe::{Keys, angle_of, wrap};

/// The number on the counter for running. Then 150 is one and a half times as fast.
pub const RUNNING: u32 = 100;
/// The most the counter shows, so it always fits.
const MOST: f64 = 99.9;
/// Slower than this is standing still.
const STILL: f64 = 0.3;
/// How long the ground needs to change your speed, in seconds.
const GRIP: f64 = 0.12;
/// The same for hops that are slower than running. You only touch the ground now and then.
const HOP_GRIP: f64 = 0.35;

#[derive(Default)]
pub struct Course {
    /// Where the user looks, in degrees left of where they began.
    look: f64,
    x: f64,
    y: f64,
    /// Time that is not enough for a whole tick yet, in seconds.
    rest: f64,
    last: Option<Instant>,
}

impl Course {
    /// The screen turned `right` degrees to the right with these keys down.
    pub fn step(&mut self, right: f64, keys: Keys, jumping: bool, now: Instant) {
        let time = self.last.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f64()).min(0.05);
        self.last = Some(now);
        self.look = wrap(self.look - right);
        let push = angle_of(keys).map(|angle| self.look + angle);
        if !jumping {
            self.rest = 0.0;
            self.run(push, time / GRIP);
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
            self.run(push, time / HOP_GRIP);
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

    /// On the ground you run where the keys point, or stop. `part` is how much of the way
    /// there we get now.
    fn run(&mut self, push: Option<f64>, part: f64) {
        let speed = if push.is_some() { RUN } else { 0.0 };
        let (y, x) = push.unwrap_or(0.0).to_radians().sin_cos();
        let part = part.min(1.0);
        self.x += (speed * x - self.x) * part;
        self.y += (speed * y - self.y) * part;
        if push.is_none() && !self.moving() {
            (self.x, self.y) = (0.0, 0.0);
        }
    }

    pub fn moving(&self) -> bool {
        self.x.hypot(self.y) > STILL
    }

    /// Which way the user moves, in degrees left of where they look. `None` if they stand.
    pub fn angle(&self) -> Option<f64> {
        self.moving().then(|| wrap(self.y.atan2(self.x).to_degrees() - self.look))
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
                self.0.step(right * 0.004, keys, jumping, self.1);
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
