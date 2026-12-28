//! Guesses how fast the user can turn right now without slowing down.
//!
//! In the air a push can only bend the flight a little each moment, and less the faster you
//! fly. Turn the screen faster than that with the key held, and the push points backwards:
//! a brake. We can't see the real speed in the game, so this flies along in its own small
//! copy of Counter-Strike's air physics. That makes it a good guess, not the truth.
//!
//! Speeds are counted in pushes: 1 is the most one push can add from a standstill.

use std::time::{Duration, Instant};

use crate::strafe::{Keys, Turn, angle_of, wrap};

/// How often the game moves the player. Games differ from 60 to 100 times a second.
pub const TICKS: f64 = 80.0;
/// Running speed, and the most speed we believe in. With a key held you are never slower
/// than running for long, because every landing gets you going again.
pub const RUN: f64 = 10.0;
const MOST: f64 = 25.0;
/// How far ahead of the screen the limit can be, in degrees.
const AHEAD: f64 = 8.0;
/// "Too fast" stays on this long, or nobody would see it.
const SHOWN: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct Flight {
    /// Where the user looks and flies, in degrees left of where they began.
    look: f64,
    x: f64,
    y: f64,
    /// Time that is not enough for a whole tick yet, in seconds.
    rest: f64,
    last: Option<Instant>,
    /// How many degrees the screen may still turn. Below zero is too far.
    room: Option<f64>,
    turn: Option<Turn>,
    too_fast: Option<Instant>,
}

impl Flight {
    /// The screen turned `right` degrees to the right with these keys down. `turning` is the
    /// way it is going. `limit` makes the guess stricter (below 1) or looser.
    pub fn step(&mut self, right: f64, turning: Option<Turn>, keys: Keys, jumping: bool, limit: f64, now: Instant) {
        let time = self.last.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f64()).min(0.05);
        self.last = Some(now);
        self.look = wrap(self.look - right);
        let push = angle_of(keys).map(|angle| self.look + angle);
        self.fly(push, jumping, time);

        let speed = self.x.hypot(self.y);
        let flight = self.y.atan2(self.x).to_degrees();
        // Turning away from the push never brakes, so only the same side has a limit.
        let pushed = push.map(|push| if wrap(push - flight) > 0.0 { Turn::Left } else { Turn::Right });
        if !jumping || speed < 1.0 || turning.is_none() || pushed != turning {
            self.room = None;
            return;
        }
        if self.turn != turning {
            (self.turn, self.room) = (turning, None);
        }
        let best = (1.0 / speed).asin().to_degrees() * TICKS * limit;
        let turned = if turning == Some(Turn::Right) { right } else { -right };
        let room = (self.room.unwrap_or(AHEAD) + best * time - turned).clamp(-AHEAD, AHEAD);
        self.room = Some(room);
        if room < 0.0 {
            self.too_fast = Some(now);
        }
    }

    fn fly(&mut self, push: Option<f64>, jumping: bool, time: f64) {
        if !jumping {
            // On the ground you just run where the keys point.
            let speed = if push.is_some() { RUN } else { 0.0 };
            let (y, x) = push.unwrap_or(0.0).to_radians().sin_cos();
            (self.x, self.y, self.rest) = (speed * x, speed * y, 0.0);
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
        if speed > 0.0 {
            let scale = speed.clamp(RUN, MOST) / speed;
            self.x *= scale;
            self.y *= scale;
        }
    }

    /// How many degrees the screen may still turn right now. `None` if there is no limit.
    pub fn room(&self) -> Option<f64> {
        self.room
    }

    /// The user turned too fast just now.
    pub fn too_fast(&self, now: Instant) -> bool {
        self.too_fast.is_some_and(|last| now < last + SHOWN)
    }
}

/// One push in the air towards `angle`. It only adds what is missing to a speed of 1 that way,
/// so it does nothing when you already fly there, and brakes when you fly the other way.
pub fn push_in_air(x: &mut f64, y: &mut f64, angle: f64) {
    let (up, along) = angle.to_radians().sin_cos();
    let add = (1.0 - *x * along - *y * up).max(0.0);
    *x += add * along;
    *y += add * up;
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Keys = [false, true, false, false];
    const D: Keys = [false, false, false, true];
    const W: Keys = [true, false, false, false];

    /// Runs forward, then jumps and swings 40 degrees left and right with A and D, this many
    /// degrees a second. Returns how much of the time it was too fast, and the speed.
    fn swing(rate: f64, seconds: f64, wrong_keys: bool) -> (f64, f64) {
        let (mut flight, start) = (Flight::default(), Instant::now());
        flight.step(0.0, None, W, false, 1.0, start);
        let (mut fast, mut left, mut turned) = (0, true, 0.0);
        let steps = (seconds * 250.0) as u32;
        for n in 1..=steps {
            let now = start + Duration::from_millis(4) * n;
            let turn = if left { Turn::Left } else { Turn::Right };
            let step = rate * 0.004;
            let keys = if left != wrong_keys { A } else { D };
            flight.step(if left { -step } else { step }, Some(turn), keys, true, 1.0, now);
            fast += u32::from(flight.too_fast(now));
            turned += step;
            if turned >= 40.0 {
                (left, turned) = (!left, 0.0);
            }
        }
        (f64::from(fast) / f64::from(steps), flight.x.hypot(flight.y))
    }

    #[test]
    fn only_turning_too_fast_is_too_fast() {
        for rate in [60.0, 150.0, 180.0] {
            let (fast, speed) = swing(rate, 6.0, false);
            assert!(fast == 0.0 && speed > RUN * 1.4, "{rate}: {fast} {speed}");
        }
        let (fast, speed) = swing(1200.0, 3.0, false);
        assert!(fast > 0.9 && speed < RUN * 1.1, "a brake: {fast} {speed}");
        let (early, _) = swing(350.0, 0.8, false);
        let (late, _) = swing(350.0, 6.0, false);
        assert!(early == 0.0 && late > 0.5, "the faster you fly, the slower you must turn: {early} {late}");
        assert_eq!(swing(1200.0, 0.2, true).0, 0.0, "away from the key it does no harm");
    }

    #[test]
    fn a_jump_from_standing_still_has_a_limit_too() {
        let (mut flight, start) = (Flight::default(), Instant::now());
        for n in 0..50 {
            flight.step(-0.6, Some(Turn::Left), A, true, 1.0, start + Duration::from_millis(4) * n);
        }
        assert!(flight.room().is_some_and(|room| room > 0.0));
    }

    #[test]
    fn no_limit_on_the_ground_or_without_keys() {
        let (mut flight, now) = (Flight::default(), Instant::now());
        flight.step(0.0, None, W, false, 1.0, now);
        flight.step(-30.0, Some(Turn::Left), A, false, 1.0, now + Duration::from_millis(4));
        assert!(flight.room().is_none());
        flight.step(-30.0, Some(Turn::Left), [false; 4], true, 1.0, now + Duration::from_millis(8));
        assert!(flight.room().is_none() && !flight.too_fast(now));
    }
}
