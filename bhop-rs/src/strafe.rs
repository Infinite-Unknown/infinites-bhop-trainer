//! Picks the movement keys that match the mouse, the way air strafing works in Counter-Strike.
//!
//! In the air, speed only comes from pushing at a right angle to the way you are flying, to
//! the same side you are turning. So turning left needs the key that points left of your
//! flight, and turning right the one that points right of it. Flying forward that is A and D.
//! Flying sideways it is W and S. At 45 degrees it is two keys at once.
//!
//! Pushing against your flight is a brake, and a strong one. That matters when the user goes
//! from one direction to another: they still fly the old way for a moment, so the keys have
//! to match that and not the new direction. See `Shift`.
//!
//! No macOS calls in here, so it is easy to test.

use std::time::{Duration, Instant};

use crate::swing::{Job, Style, Swing};

/// The four directions, in the order used everywhere: forward, left, back, right.
pub const NAMES: [&str; 4] = ["Forward", "Left", "Back", "Right"];
/// The keys the game moves with, in the same order: W, A, S, D.
pub const GAME_KEYS: [u16; 4] = [13, 0, 1, 2];

/// With the mouse still for this long, you are not turning any more.
const REST: Duration = Duration::from_millis(100);
/// How often to look again while something is moving by itself.
const TICK: Duration = Duration::from_millis(4);
/// With no direction held for this long, we no longer know where the user flies.
const COAST: Duration = Duration::from_millis(500);
/// From a standstill, push the plain direction this long before swinging the screen.
const RUN_UP: Duration = Duration::from_millis(200);

/// Which of W, A, S and D are down.
pub type Keys = [bool; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    Left,
    Right,
}

impl Turn {
    pub fn other(self) -> Self {
        if self == Self::Left { Self::Right } else { Self::Left }
    }
}

/// How far the held keys point forward and left. Opposite keys cancel out.
fn axes(held: Keys) -> (i8, i8) {
    let axis = |plus: bool, minus: bool| i8::from(plus) - i8::from(minus);
    (axis(held[0], held[2]), axis(held[1], held[3]))
}

/// The game keys to press while flying the `held` way and turning the `turn` way.
/// Not turning presses the direction itself, which gets you moving from a standstill.
pub fn keys_for(held: Keys, turn: Option<Turn>) -> Keys {
    let (forward, left) = axes(held);
    // Turn the direction a quarter circle towards the side the mouse is going.
    let (forward, left) = match turn {
        None => (forward, left),
        Some(Turn::Left) => (-left, forward),
        Some(Turn::Right) => (left, -forward),
    };
    [forward > 0, left > 0, forward < 0, left < 0]
}

/// The direction these keys point to, in degrees left of where the user looks.
pub fn angle_of(keys: Keys) -> Option<f64> {
    let (forward, left) = axes(keys);
    (forward != 0 || left != 0).then(|| f64::from(left).atan2(f64::from(forward)).to_degrees())
}

/// The keys that point to `angle`, which is a step of 45 degrees.
fn keys_at(angle: f64) -> Keys {
    let (left, forward) = angle.to_radians().sin_cos();
    [forward > 0.1, left > 0.1, forward < -0.1, left < -0.1]
}

/// The same angle, from -180 to 180.
pub fn wrap(angle: f64) -> f64 {
    (angle + 180.0).rem_euclid(360.0) - 180.0
}

/// The user switched direction in the air, and does not fly that way yet.
///
/// All angles are in degrees, left is positive, and they are measured from where the user
/// looks. So when the screen turns right, the flight goes further to the left.
struct Shift {
    /// Where the user is really flying.
    flight: f64,
    /// Which side to bend the flight to: 1 left, -1 right.
    side: f64,
    /// Where the keys push now.
    push: f64,
    /// This push slows us down, but we chose to finish it.
    costly: bool,
    /// When the keys last changed.
    since: Instant,
}

impl Shift {
    /// This close to the new direction, the change is done.
    const DONE: f64 = 10.0;
    /// Pushing this far from the flight does not slow it down yet...
    const FREE: f64 = 98.0;
    /// ...and this is far enough for the next pair of keys, whatever that costs.
    const ANY: f64 = 142.0;
    /// How long to wait for the mouse before we give up speed, and until the cost no longer
    /// matters at all, in seconds.
    const WAIT: f64 = 0.4;
    const WAIT_END: f64 = 0.8;
    /// A push bends the flight until it is this far from the push.
    const FULL: f64 = 86.0;
    /// How fast a push bends the flight, in degrees a second. Guessing too low is safe.
    const BEND: f64 = 300.0;

    fn new(flight: f64, target: f64, turn: Option<Turn>, now: Instant) -> Self {
        let rest = wrap(target - flight);
        // Turning around works on either side, so keep pushing the way we already are.
        let side = match turn {
            Some(Turn::Left) if rest.abs() > 150.0 => 1.0,
            Some(Turn::Right) if rest.abs() > 150.0 => -1.0,
            _ => rest.signum(),
        };
        Self { flight, side, push: flight, costly: false, since: now }
    }

    /// Moves on by `time`, in which the screen turned `turned` degrees to the right.
    /// Returns false once the user flies the way they want.
    fn step(&mut self, target: f64, turned: f64, time: f64, now: Instant) -> bool {
        self.flight = wrap(self.flight + turned);
        let rest = wrap(target - self.flight);
        if rest.abs() <= Self::DONE {
            return false;
        }
        if rest * self.side < 0.0 && rest.abs() < 165.0 {
            self.side = -self.side; // the other way around is shorter now
            self.since = now;
        }
        // Push as far to the side as we can without braking. The longer the user keeps the
        // mouse still, the more speed we give up to get there.
        let waited = now.saturating_duration_since(self.since).as_secs_f64();
        let hurry = ((waited - Self::WAIT) / (Self::WAIT_END - Self::WAIT)).clamp(0.0, 1.0);
        let most = Self::FREE + (Self::ANY - Self::FREE) * hurry;
        let ahead = wrap(self.push - self.flight) * self.side;
        if !(self.costly && (Self::FREE..Self::ANY).contains(&ahead)) {
            let push = ((self.flight * self.side + most) / 45.0).floor() * 45.0 * self.side;
            self.costly = wrap(push - self.flight) * self.side > Self::FREE;
            if wrap(push - self.push).abs() > 1.0 {
                self.push = push;
                self.since = now;
            }
        }
        let over = wrap(self.push - self.flight) * self.side - Self::FULL;
        self.flight = wrap(self.flight + self.side * over.clamp(0.0, Self::BEND * time));
        true
    }
}

/// How the user wants to strafe.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// We move the screen, and the user only aims. Otherwise the user does all of it.
    pub auto: bool,
    pub style: Style,
    pub pixels_per_degree: f64,
    /// Space is down, so the user is in the air nearly all of the time.
    pub jumping: bool,
    /// Keys to hold as well, to stop the user on the ground.
    pub brake: Keys,
}

#[derive(Default)]
pub struct Strafer {
    /// The strafe keys the user is holding.
    pub held: Keys,
    /// The real W, A, S and D, when the user presses those too.
    real: Keys,
    /// The game must not see the real ones for now, and these it thinks are up already.
    frozen: bool,
    lifted: Keys,
    /// What the game should have down now, and what we have pressed in it.
    wanted: Keys,
    sent: Keys,
    turn: Option<Turn>,
    /// How far the mouse has gone against the current turn.
    against: i64,
    last_move: Option<Instant>,
    /// How far the user moved the mouse since the last step, in pixels.
    moved: i64,
    /// How fast the user turns to the right, in degrees a second, smoothed out.
    hand: f64,
    /// The same for the whole screen, with our own swings.
    screen: f64,
    /// How far the screen turned to the right in the last step, and since it changed sides,
    /// in degrees.
    stepped: f64,
    swung: f64,
    /// Where the held keys point.
    target: Option<f64>,
    shift: Option<Shift>,
    /// Where the user was flying when they let go of all strafe keys, and when that was.
    coast: Option<(f64, Instant)>,
    /// When to start swinging the screen, and whether that is still to come.
    swing_from: Option<Instant>,
    waiting: bool,
    swing: Swing,
    last_step: Option<Instant>,
}

impl Strafer {
    pub fn active(&self) -> bool {
        self.held.contains(&true)
    }

    /// True while we need to know about every mouse movement.
    pub fn wants_mouse(&self) -> bool {
        self.active() || self.coast.is_some()
    }

    /// Which of W, A, S and D the user holds.
    pub fn real(&self) -> Keys {
        self.real
    }

    /// Which of W, A, S and D the game has down.
    pub fn down(&self) -> Keys {
        std::array::from_fn(|key| self.sent[key] || (self.real[key] && !self.lifted[key]))
    }

    /// Which way the screen is turning right now.
    pub fn turning(&self) -> Option<Turn> {
        const STILL: f64 = 12.0; // degrees a second
        let turn = if self.screen > 0.0 { Turn::Right } else { Turn::Left };
        (self.screen.abs() > STILL).then_some(turn)
    }

    /// How far the screen turned to the right in the last step, in degrees.
    pub fn stepped(&self) -> f64 {
        self.stepped
    }

    /// How many degrees the screen turned since it last changed sides.
    pub fn swung(&self) -> f64 {
        self.swung.abs()
    }

    /// The mouse moved sideways by `dx`; left is negative. It has to go `filter` the other
    /// way before we switch sides, so a wobbly hand does not.
    pub fn mouse_moved(&mut self, dx: i64, filter: u32, now: Instant) {
        self.moved += dx;
        if dx == 0 || !self.active() {
            return;
        }
        let side = if dx < 0 { Turn::Left } else { Turn::Right };
        if self.turn == Some(side) {
            self.against = 0;
        } else {
            if self.against.signum() != dx.signum() {
                self.against = 0;
            }
            self.against += dx;
            if self.against.unsigned_abs() < u64::from(filter) {
                return;
            }
            self.turn = Some(side);
            self.against = 0;
        }
        self.last_move = Some(now);
    }

    /// When `step` has to run again even if the user does nothing. `None` if it does not.
    pub fn next_step(&self, now: Instant) -> Option<Instant> {
        if self.shift.is_some() || self.swing.busy() || self.waiting || self.turning().is_some() {
            return Some(now + TICK);
        }
        self.turn.and(self.last_move).map(|moved| moved + REST)
    }

    /// Works out the keys for right now; `changes` then says what to press. Returns how far
    /// to move the mouse sideways, in pixels. `roll` gives random numbers from -1 to 1.
    pub fn step(&mut self, rules: &Rules, now: Instant, roll: fn() -> f64) -> i64 {
        let time = self.last_step.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f64()).min(0.05);
        self.last_step = Some(now);
        if self.last_move.is_some_and(|moved| now >= moved + REST) {
            self.turn = None;
            self.against = 0;
            self.last_move = None;
        }
        let turned = self.moved as f64 / rules.pixels_per_degree;
        self.moved = 0;
        self.new_direction(turned, rules, now);

        // Move the screen, if that is our job.
        if self.target.is_none() || !rules.auto {
            self.swing_from = None;
        }
        let ready = rules.jumping && self.swing_from.is_some_and(|from| now >= from);
        self.waiting = rules.jumping && !ready && self.swing_from.is_some();
        let job = match &self.shift {
            _ if !ready => Job::Rest,
            Some(shift) => Job::Bend(shift.side),
            None => Job::Weave,
        };
        let pixels = self.swing.step(job, &rules.style, rules.pixels_per_degree, now, roll);
        let ours = pixels as f64 / rules.pixels_per_degree;

        if let (Some(shift), Some(target)) = (&mut self.shift, self.target)
            && !shift.step(target, turned + ours, time, now)
        {
            self.shift = None;
        }

        // The user can turn faster than our swing goes back. Then the screen turns their way.
        if time > 0.0 {
            self.hand += (turned / time - self.hand) * (time / 0.03).min(1.0);
            self.screen += ((turned + ours) / time - self.screen) * (time / 0.03).min(1.0);
        }
        self.stepped = turned + ours;
        self.swung += self.stepped;
        // Small moves the other way do not count, until they really are the way it turns.
        match self.turning() {
            Some(Turn::Left) if self.swung <= 0.0 => {}
            Some(Turn::Right) if self.swung >= 0.0 => {}
            _ => self.swung = 0.0,
        }
        let swing_speed = 2.0 * rules.style.angle * rules.style.swings;
        let turn = if !rules.auto {
            self.turn
        } else if job == Job::Rest {
            None
        } else if self.hand > self.swing.side() * swing_speed {
            Some(Turn::Right)
        } else {
            Some(Turn::Left)
        };
        self.wanted = match &self.shift {
            Some(shift) => keys_at(shift.push),
            None => keys_for(self.held, turn),
        };
        for key in 0..4 {
            self.wanted[key] |= rules.brake[key];
        }
        pixels
    }

    /// Notices when the user holds other keys than before.
    fn new_direction(&mut self, turned: f64, rules: &Rules, now: Instant) {
        if let Some((flight, since)) = &mut self.coast {
            *flight = wrap(*flight + turned);
            if now >= *since + COAST {
                self.coast = None;
            }
        }
        if !rules.jumping {
            self.shift = None; // on the ground every key simply goes its own way
        }
        let target = angle_of(self.held);
        if target == self.target {
            return;
        }
        let flight = match (&self.shift, self.target) {
            (Some(shift), _) => Some(shift.flight),
            (None, Some(target)) => Some(target),
            (None, None) => self.coast.map(|coast| coast.0),
        };
        self.target = target;
        self.shift = None;
        self.coast = None;
        match (target, flight) {
            (Some(target), Some(flight)) if rules.jumping => {
                self.shift = Some(Shift::new(flight, target, self.turn, now));
                self.swing_from.get_or_insert(now);
            }
            (Some(_), _) => {
                self.swing_from.get_or_insert(now + RUN_UP);
            }
            (None, flight) => self.coast = flight.map(|flight| (flight, now)),
        }
    }

    /// The user pressed or let go of a strafe key.
    pub fn hold(&mut self, direction: usize, down: bool) {
        self.held[direction] = down;
    }

    /// The user pressed or let go of the real W, A, S or D. Returns true if the game must
    /// not see it, because we still need that key down, or up.
    pub fn real_key(&mut self, key: usize, down: bool) -> bool {
        let was_down = std::mem::replace(&mut self.real[key], down);
        if down {
            // This also hides a held key that keeps re-sending itself.
            self.lifted[key] |= self.frozen && !was_down;
            return self.lifted[key];
        }
        std::mem::take(&mut self.lifted[key]) || self.sent[key]
    }

    /// Hides the real keys from the game, or gives back the ones the user still holds.
    /// `changes` then says what to press.
    pub fn freeze(&mut self, on: bool) {
        self.frozen = on;
    }

    /// Turns the screen one full circle to the left (1) or right (-1).
    pub fn spin(&mut self, side: f64, now: Instant) {
        self.swing.spin(side, now);
    }

    /// Lets go of everything. `changes` then says which keys to release.
    pub fn stop(&mut self) {
        *self = Self { sent: self.sent, ..Self::default() };
    }

    /// The key presses (true) and releases (false) that bring the game up to date.
    /// Releases come first, so opposite keys are never down together.
    pub fn changes(&mut self) -> Vec<(u16, bool)> {
        let mut changes = Vec::new();
        for down in [false, true] {
            for key in 0..4 {
                if self.wanted[key] == down && self.sent[key] != down {
                    self.sent[key] = down;
                    // The user's own finger may still be on it.
                    if down || !self.real[key] || self.lifted[key] {
                        changes.push((GAME_KEYS[key], down));
                    }
                }
                if !self.real[key] || self.wanted[key] {
                    continue;
                }
                if self.frozen && !down && !self.lifted[key] {
                    self.lifted[key] = true;
                    changes.push((GAME_KEYS[key], false));
                } else if !self.frozen && down && self.lifted[key] {
                    self.lifted[key] = false;
                    changes.push((GAME_KEYS[key], true));
                }
            }
        }
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: Keys = [true, false, false, false];
    const A: Keys = [false, true, false, false];
    const S: Keys = [false, false, true, false];
    const D: Keys = [false, false, false, true];

    fn both(a: Keys, b: Keys) -> Keys {
        std::array::from_fn(|i| a[i] || b[i])
    }

    #[test]
    fn straight_directions() {
        for (held, left, right) in [(W, A, D), (S, D, A), (A, S, W), (D, W, S)] {
            assert_eq!(keys_for(held, None), held);
            assert_eq!(keys_for(held, Some(Turn::Left)), left);
            assert_eq!(keys_for(held, Some(Turn::Right)), right);
        }
    }

    #[test]
    fn diagonal_directions() {
        for (held, left, right) in [
            (both(W, A), both(A, S), both(W, D)),
            (both(W, D), both(W, A), both(S, D)),
            (both(S, A), both(S, D), both(W, A)),
            (both(S, D), both(W, D), both(S, A)),
        ] {
            assert_eq!(keys_for(held, None), held);
            assert_eq!(keys_for(held, Some(Turn::Left)), left);
            assert_eq!(keys_for(held, Some(Turn::Right)), right);
        }
        assert_eq!(keys_for(both(W, S), Some(Turn::Left)), [false; 4], "opposites cancel out");
    }

    /// The angle a set of keys points to, in degrees left of where you look.
    fn angle(keys: Keys) -> f64 {
        let axis = |plus: bool, minus: bool| f64::from(i8::from(plus) - i8::from(minus));
        axis(keys[1], keys[3]).atan2(axis(keys[0], keys[2])).to_degrees()
    }

    /// Flies for half a second with Source's own air movement (sv_airaccelerate 100, 100
    /// ticks), turning `rate` degrees each tick. Returns the end speed and how far off course it ended.
    fn fly(held: Keys, turn: Turn, rate: f64, pressed: Keys) -> (f64, f64) {
        let turn = if turn == Turn::Left { rate } else { -rate };
        let (mut look, course) = (0.0_f64, angle(held));
        let (mut x, mut y) = (300.0 * course.to_radians().cos(), 300.0 * course.to_radians().sin());
        for _ in 0..50 {
            look += turn;
            let wish = (look + angle(pressed)).to_radians();
            let room = 30.0 - (x * wish.cos() + y * wish.sin());
            let push = room.clamp(0.0, 100.0 * 260.0 * 0.01);
            x += push * wish.cos();
            y += push * wish.sin();
        }
        let off = (y.atan2(x).to_degrees() - look - course + 540.0).rem_euclid(360.0) - 180.0;
        (x.hypot(y), off.abs())
    }

    #[test]
    fn gains_the_most_speed_in_source_physics() {
        let holds = [W, A, S, D, both(W, A), both(W, D), both(S, A), both(S, D)];
        for held in holds {
            for (turn, rate) in [Turn::Left, Turn::Right].into_iter().flat_map(|turn| [0.5, 1.0, 2.0, 4.0].map(|rate| (turn, rate))) {
                let best = keys_for(held, Some(turn));
                let (ours, off) = fly(held, turn, rate, best);
                assert!(ours > 310.0 && off < 10.0, "{held:?} {turn:?} {rate}: {ours}, {off} off course");
                for other in holds.into_iter().filter(|&other| other != best) {
                    let (speed, _) = fly(held, turn, rate, other);
                    assert!(speed < ours - 5.0, "{other:?} is as good at {held:?} {turn:?} {rate}");
                }
            }
        }
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// The user moves the screen, and is not jumping.
    const BY_HAND: Rules = Rules {
        auto: false,
        style: Style { angle: 20.0, swings: 4.0, natural: false },
        pixels_per_degree: 10.0,
        jumping: false,
        brake: [false; 4],
    };

    fn no_luck() -> f64 {
        0.0
    }

    /// Steps by hand, then says which keys change.
    fn at(s: &mut Strafer, now: Instant) -> Vec<(u16, bool)> {
        assert_eq!(s.step(&BY_HAND, now, no_luck), 0, "the screen is the user's");
        s.changes()
    }

    #[test]
    fn keys_follow_the_mouse() {
        let (mut s, t) = (Strafer::default(), Instant::now());
        s.mouse_moved(-50, 2, t);
        assert!(at(&mut s, t).is_empty(), "nothing happens without a strafe key");
        s.hold(0, true);
        assert_eq!(at(&mut s, t), [(13, true)]);
        s.mouse_moved(-5, 2, t);
        assert_eq!(at(&mut s, t), [(13, false), (0, true)]);
        s.mouse_moved(-5, 2, t);
        assert!(at(&mut s, t).is_empty());
        s.mouse_moved(5, 2, t);
        assert_eq!(at(&mut s, t), [(0, false), (2, true)], "the old key goes up first");
        s.hold(0, false);
        assert_eq!(at(&mut s, t), [(2, false)]);
    }

    #[test]
    fn small_wobbles_do_not_switch() {
        let (mut s, t) = (Strafer::default(), Instant::now());
        s.hold(0, true);
        s.mouse_moved(-9, 3, t);
        at(&mut s, t);
        for dx in [1, 1, -1, 2, -4, 1, 1] {
            s.mouse_moved(dx, 3, t);
            assert!(at(&mut s, t).is_empty());
        }
        s.mouse_moved(1, 3, t); // the third step in a row the other way
        assert_eq!(at(&mut s, t), [(0, false), (2, true)]);
    }

    #[test]
    fn a_still_mouse_goes_back_to_the_direction() {
        let (mut s, t) = (Strafer::default(), Instant::now());
        s.hold(1, true);
        assert_eq!((at(&mut s, t), s.next_step(t)), (vec![(0, true)], None));
        s.mouse_moved(4, 2, t);
        assert_eq!(at(&mut s, t), [(0, false), (13, true)]);
        assert!(at(&mut s, t + ms(99)).is_empty());
        s.mouse_moved(4, 2, t + ms(99));
        assert!(at(&mut s, t + ms(150)).is_empty(), "it moved again, so the wait starts over");
        assert_eq!(s.next_step(t), Some(t + ms(199)));
        assert_eq!(at(&mut s, t + ms(199)), [(13, false), (0, true)]);
        assert_eq!(s.next_step(t), None);
    }

    #[test]
    fn on_the_ground_a_new_direction_counts_at_once() {
        let (mut s, t) = (Strafer::default(), Instant::now());
        s.hold(0, true);
        s.mouse_moved(5, 2, t);
        assert_eq!(at(&mut s, t), [(2, true)]);
        s.hold(1, true); // forward and left: 45 degrees
        assert_eq!(at(&mut s, t), [(13, true)], "W joins D");
        s.hold(0, false); // now just left: sideways
        assert_eq!(at(&mut s, t), [(2, false)], "only W is left");
    }

    #[test]
    fn plays_nice_with_the_real_keys() {
        let (mut s, t) = (Strafer::default(), Instant::now());
        assert!(!s.real_key(1, true), "the game sees the real A go down");
        s.hold(0, true);
        s.mouse_moved(-5, 2, t);
        assert_eq!(at(&mut s, t), [(0, true)]);
        s.mouse_moved(5, 2, t);
        assert_eq!(at(&mut s, t), [(2, true)], "A stays down: the user's finger is on it");
        s.mouse_moved(-5, 2, t);
        at(&mut s, t);
        assert!(s.real_key(1, false), "we still need A, so hide the release");
        s.hold(0, false);
        assert_eq!(at(&mut s, t), [(0, false)]);
    }

    #[test]
    fn stop_releases_what_we_pressed() {
        let (mut s, t) = (Strafer::default(), Instant::now());
        s.hold(0, true);
        s.hold(1, true);
        s.mouse_moved(-5, 2, t);
        assert_eq!(at(&mut s, t), [(0, true), (1, true)]);
        s.stop();
        assert_eq!(at(&mut s, t), [(0, false), (1, false)]);
        assert!(at(&mut s, t).is_empty() && s.next_step(t).is_none());
    }

    /// How a game moves you in the air: ticks a second, the most speed one push can add up
    /// to, how much it adds each tick, and how fast you start.
    #[derive(Clone, Copy)]
    struct Physics(u64, f64, f64, f64);
    /// Counter-Strike on a bhop server, Counter-Strike as it comes, and a Roblox bhop game.
    const GAMES: [Physics; 3] = [Physics(100, 30.0, 260.0, 300.0), Physics(64, 30.0, 46.0, 300.0), Physics(100, 2.7, 2.7, 40.0)];

    /// A pretend player in a pretend game.
    struct Player {
        strafer: Strafer,
        rules: Rules,
        /// How far the mouse really goes in one degree. We may have been told wrong.
        real_scale: f64,
        physics: Physics,
        look: f64,
        /// The part of `look` that the user did.
        aim: f64,
        x: f64,
        y: f64,
        start: Instant,
        ms: u64,
        /// The slowest we got, and how many pixels we moved the mouse.
        slowest: f64,
        ours: i64,
    }

    impl Player {
        fn new(rules: Rules, physics: Physics) -> Self {
            let start = Instant::now();
            let (x, y) = (physics.3, 0.0);
            let real_scale = rules.pixels_per_degree;
            Self { strafer: Strafer::default(), rules, real_scale, physics, look: 0.0, aim: 0.0, x, y, start, ms: 0, slowest: x, ours: 0 }
        }

        fn speed(&self) -> f64 {
            self.x.hypot(self.y)
        }

        /// Already flying this way when it starts.
        fn flying(mut self, way: Keys) -> Self {
            let way = angle_of(way).unwrap().to_radians();
            (self.x, self.y) = (self.x * way.cos(), self.x * way.sin());
            self
        }

        /// The flight direction, seen from where the user looks (or aims).
        fn flight(&self, from: f64) -> f64 {
            wrap(self.y.atan2(self.x).to_degrees() - from)
        }

        /// Holds the keys for this long. `hand` is how far the user turns left, in degrees,
        /// after each moment (in seconds since this began).
        fn fly(&mut self, held: Keys, ms: u64, hand: impl Fn(f64) -> f64) {
            for (key, down) in held.into_iter().enumerate() {
                self.strafer.hold(key, down);
            }
            self.slowest = self.speed();
            let (began, mut done) = (self.ms, 0);
            for _ in 0..ms {
                self.ms += 1;
                let now = self.start + Duration::from_millis(self.ms);
                if self.ms % 8 == 0 {
                    let left = hand((self.ms - began) as f64 / 1000.0);
                    let pixels = (-left * self.real_scale).round() as i64;
                    self.strafer.mouse_moved(pixels - done, 2, now);
                    self.look -= (pixels - done) as f64 / self.real_scale;
                    self.aim -= (pixels - done) as f64 / self.real_scale;
                    done = pixels;
                }
                if self.ms % 4 == 0 {
                    let pixels = self.strafer.step(&self.rules, now, dice);
                    self.ours += pixels;
                    self.look -= pixels as f64 / self.real_scale;
                    self.strafer.changes();
                }
                if self.ms % (1000 / self.physics.0) == 0 {
                    self.tick();
                }
            }
        }

        fn tick(&mut self) {
            let Some(push) = angle_of(self.strafer.sent) else { return };
            let wish = (self.look + push).to_radians();
            let Physics(_, most, step, _) = self.physics;
            let add = (most - self.x * wish.cos() - self.y * wish.sin()).clamp(0.0, step);
            self.x += add * wish.cos();
            self.y += add * wish.sin();
            self.slowest = self.slowest.min(self.speed());
        }
    }

    /// Looks random, but is the same in every run.
    fn dice() -> f64 {
        use std::cell::Cell;
        thread_local!(static SEED: Cell<u32> = const { Cell::new(1) });
        SEED.with(|seed| {
            seed.set(seed.get().wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
            f64::from(seed.get() >> 8) / f64::from(u32::MAX >> 8) * 2.0 - 1.0
        })
    }

    /// A hand that swings the screen this far to both sides, three and a half times a second.
    fn waving(angle: f64) -> impl Fn(f64) -> f64 {
        move |time| angle * (time * 3.5 * std::f64::consts::PI).sin()
    }

    fn all_changes() -> impl Iterator<Item = (Keys, Keys)> {
        let holds = [W, A, S, D, both(W, A), both(W, D), both(S, A), both(S, D)];
        holds.into_iter().flat_map(move |from| holds.map(|to| (from, to))).filter(|(from, to)| from != to)
    }

    const JUMPING: Rules = Rules { jumping: true, ..BY_HAND };
    const AUTO: Rules = Rules { auto: true, ..JUMPING };

    /// Flies one way, then another, in every game and every combination. Returns the least
    /// speed kept, in percent, and how far off course the worst one ended, in degrees.
    fn worst_change(rules: Rules, scale: f64, hand: fn(f64, f64) -> f64) -> (f64, f64) {
        let (mut kept, mut off) = (f64::MAX, 0.0_f64);
        for ((from, to), physics) in all_changes().flat_map(|change| GAMES.map(|game| (change, game))) {
            let turn = wrap(angle_of(to).unwrap() - angle_of(from).unwrap());
            let mut p = Player::new(rules, physics).flying(from);
            p.real_scale *= scale;
            p.fly(from, 1150, |time| hand(time, 0.0));
            let before = p.speed();
            p.fly(to, 1500, |time| hand(time, turn));
            kept = kept.min(p.slowest / before * 100.0);
            off = off.max(wrap(p.flight(p.aim) - angle_of(to).unwrap()).abs());
        }
        (kept, off)
    }

    #[test]
    fn changing_direction_keeps_the_speed() {
        // The hand swings the screen, and turns it to bring the flight to the new side.
        let (kept, off) = worst_change(JUMPING, 1.0, |time, turn| waving(20.0)(time) - turn * (time / 0.15).min(1.0));
        assert!(kept > 90.0 && off < 25.0, "with a flick: {kept}% {off}");
        // Only swinging works too. It takes longer, most of all when turning around.
        let (kept, _) = worst_change(JUMPING, 1.0, |time, _| waving(20.0)(time));
        assert!(kept > 75.0, "only swinging: {kept}%");
        // The mouse can go twice as far as we were told, or half as far.
        for scale in [0.5, 2.0] {
            let (kept, _) = worst_change(JUMPING, scale, |time, _| waving(20.0)(time));
            assert!(kept > 60.0, "told wrong by {scale}: {kept}%");
        }
        let (kept, off) = worst_change(AUTO, 1.0, |_, _| 0.0);
        assert!(kept > 90.0 && off < 30.0, "auto: {kept}% {off}");
        let natural = Rules { style: Style { natural: true, ..AUTO.style }, ..AUTO };
        let (kept, off) = worst_change(natural, 1.0, |_, _| 0.0);
        assert!(kept > 90.0 && off < 40.0, "auto, natural: {kept}% {off}");
    }

    #[test]
    fn auto_gains_speed_and_goes_where_the_user_aims() {
        for (natural, physics) in [false, true].into_iter().flat_map(|natural| GAMES.map(|game| (natural, game))) {
            let rules = Rules { style: Style { natural, ..AUTO.style }, ..AUTO };
            for held in [W, A, S, D, both(W, A), both(S, D)] {
                // Turning a quarter circle a second, with a shaky hand.
                for aim in [0.0, 90.0, -90.0] {
                    let mut p = Player::new(rules, physics).flying(held);
                    p.fly(held, 2000, |time| aim * time + 0.3 * (time * 50.0).sin());
                    let off = wrap(p.flight(p.aim) - angle_of(held).unwrap()).abs();
                    let gain = p.speed() / physics.3;
                    assert!(gain > 1.03 && off < 30.0, "{held:?} {natural} {aim}: {gain} {off}");
                    assert!((p.aim - aim * 2.0).abs() < 1.0);
                    p.fly([false; 4], 400, |_| 0.0);
                    assert_eq!(p.ours, 0, "all of our own movement is taken back");
                    assert!((p.look - p.aim).abs() < 0.001 && p.strafer.sent == [false; 4]);
                    assert!(p.strafer.next_step(p.start).is_none(), "nothing left to do");
                }
            }
        }
    }

    #[test]
    fn auto_only_moves_the_screen_in_a_jump() {
        let mut p = Player::new(Rules { jumping: false, ..AUTO }, GAMES[0]);
        p.fly(W, 500, waving(20.0));
        p.fly(W, 200, |_| 0.0);
        assert_eq!((p.ours, p.strafer.sent), (0, W), "just walks");
        assert!(p.strafer.next_step(p.start).is_none(), "and rests");
        p.rules.jumping = true;
        p.fly(W, 100, |_| 0.0);
        assert!(p.look.abs() > 3.0);
        p.strafer.stop();
        assert!(p.strafer.changes().len() == 1 && p.strafer.next_step(p.start).is_none());
    }

    /// The farthest point of every swing in five seconds, left is positive.
    fn turning_points(natural: bool) -> Vec<f64> {
        let mut p = Player::new(Rules { style: Style { natural, ..AUTO.style }, ..AUTO }, GAMES[0]);
        let (mut points, mut last, mut way) = (Vec::new(), 0.0, 0.0);
        for _ in 0..1250 {
            p.fly(W, 4, |_| 0.0);
            if p.look != last {
                let now = (p.look - last).signum();
                if way == -now {
                    points.push(last);
                }
                (way, last) = (now, p.look);
            }
        }
        points
    }

    #[test]
    fn swings_are_even_or_natural() {
        let even = turning_points(false);
        assert!((17..=20).contains(&even.len()), "about four a second: {}", even.len());
        assert!(even.iter().all(|point| (point.abs() - 20.0).abs() < 1.0), "{even:?}");

        let natural = turning_points(true);
        assert!(natural.iter().all(|point| (11.5..=20.5).contains(&point.abs())), "{natural:?}");
        assert!(natural.windows(2).all(|pair| pair[0] * pair[1] < 0.0), "left, then right, then left");
        let mut sizes: Vec<_> = natural.iter().map(|point| point.abs().round() as i32).collect();
        sizes.sort_unstable();
        sizes.dedup();
        assert!(sizes.len() >= 5, "all different: {sizes:?}");
        let middle = natural.iter().sum::<f64>() / natural.len() as f64;
        assert!(middle.abs() < 3.0, "around the middle: {middle}");
    }

    /// A player who does exactly what the lesson says.
    #[test]
    fn lessons_teach_moves_that_keep_the_speed() {
        use crate::learn::{Lesson, Level, WAYS};
        for ((from, to), physics) in (0..8).flat_map(|from| (0..8).map(move |to| (from, to))).flat_map(|ways| GAMES.map(|game| (ways, game))) {
            let mut p = Player::new(JUMPING, physics).flying(WAYS[from].1);
            for round in 0..2 {
                // There, and then back again
                let there = Lesson { level: Level::Advanced, from, to, ..Lesson::default() }.steps();
                let back = Lesson { level: Level::Advanced, from: to, to: from, ..Lesson::default() }.steps();
                for (n, step) in there.into_iter().chain(back).enumerate() {
                    let before = p.speed();
                    p.slowest = before;
                    p.strafer.sent = step.keys;
                    // 200 degrees a second, and a flick is three times faster.
                    let is_flick = step.is_flick();
                    let each = if is_flick { 6.0 } else { 2.0 };
                    let turns = (step.degrees / each).round() as u32;
                    for _ in 0..turns {
                        p.look += if step.turn == Turn::Left { each } else { -each };
                        p.tick();
                    }
                    assert!(p.slowest > before * 0.97, "{from} to {to}, {step:?}: {} of {before}", p.slowest);
                    if !is_flick {
                        // The first two strafes of each half go the old way.
                        let way = if from == to || matches!(n, 0 | 1 | 8 | 9) { from } else { to };
                        let off = wrap(p.flight(p.look) - angle_of(WAYS[way].1).unwrap()).abs();
                        assert!(off < 25.0, "{from} to {to}, {step:?}: {off} off course");
                    }
                }
                assert!(p.speed() > physics.3 * 1.05, "{from} to {to}, round {round}: {}", p.speed());
            }
        }
    }

    #[test]
    fn the_test_spin_is_one_full_circle() {
        let (mut s, t) = (Strafer::default(), Instant::now());
        s.spin(-1.0, t);
        let moved: i64 = (0..600).map(|n| s.step(&BY_HAND, t + ms(n * 4), no_luck)).sum();
        assert_eq!(moved, 3600, "to the right, ten pixels for each degree");
        assert!(s.next_step(t).is_none());
    }
}
