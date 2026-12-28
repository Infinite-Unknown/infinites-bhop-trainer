//! Checks if the user stood still when they shot, and can stop them with a counter strafe,
//! when they let go of a key or before a click gets to the game.
//!
//! In most shooters bullets only go where you aim while you are slow. Letting go of a key is
//! not enough, because you slide. Tapping the opposite key stops you more than twice as fast.
//! Tap it too long and you run the other way.
//!
//! The speed is the guess of `course`. No macOS calls in here, so it is easy to test.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::course::Course;
use crate::strafe::Keys;

/// Slower than this is good enough to hit, in percent of running. Counter-Strike does it like
/// this for most guns.
pub const STEADY: u32 = 34;
/// From this speed on it is a run, and not only a small step.
const RUN: u32 = 70;
/// A stop that began longer ago than this has nothing to do with the shot.
const SAME_MOVE: Duration = Duration::from_millis(1000);
/// How many shots the window counts.
pub const COUNTED: usize = 10;

const NAMES: [&str; 4] = ["W", "A", "S", "D"];

/// The key that points the other way.
fn opposite(key: usize) -> usize {
    (key + 2) % 4
}

/// How a shot went.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shot {
    /// Slow enough. With how long it took from the run to the shot, in milliseconds.
    Good(Option<u32>),
    /// Still sliding, and this many milliseconds too soon. The key would have helped.
    Early(u32, Option<usize>),
    /// The tap was too long, so they already ran the other way.
    Late,
    /// They did not try to stop. The key is the one to let go of.
    Running(Option<usize>),
    InTheAir,
}

impl Shot {
    pub fn is_good(self) -> bool {
        matches!(self, Self::Good(_))
    }

    pub fn say(self) -> &'static str {
        match self {
            Self::Good(_) => "Good shot",
            Self::Early(..) => "Too early",
            Self::Late => "Too late",
            Self::Running(_) => "You were running",
            Self::InTheAir => "You were in the air",
        }
    }

    /// The number behind it, or what to do better.
    pub fn say_more(self) -> Option<String> {
        Some(match self {
            Self::Good(None) => return None,
            Self::Good(Some(ms)) => format!("Stopped and shot in {ms} ms"),
            Self::Early(_, Some(key)) => format!("Tap {} to stop faster", NAMES[key]),
            Self::Early(ms, None) => format!("Wait {ms} ms longer"),
            Self::Late => "Tap the other key shorter".to_owned(),
            Self::Running(Some(key)) => format!("Let go of {}, tap {}", NAMES[key], NAMES[opposite(key)]),
            Self::Running(None) => "Stop first".to_owned(),
            Self::InTheAir => "Land and stop first".to_owned(),
        })
    }
}

/// Follows the runs and stops, and remembers the last shots.
#[derive(Default)]
pub struct Shots {
    /// The user ran, and did not start to stop yet.
    runs: bool,
    /// When they began to stop after a run, and when they were slow enough.
    began: Option<Instant>,
    steady: Option<Instant>,
    last: Option<(Shot, Instant)>,
    /// If the last few were good, the newest at the end.
    history: VecDeque<bool>,
}

impl Shots {
    /// Call this after every step of `course`, with the keys the game has down.
    pub fn follow(&mut self, course: &Course, keys: Keys, now: Instant) {
        let speed = course.speed();
        if speed >= RUN && course.pushes_on(keys) {
            (self.runs, self.began, self.steady) = (true, None, None);
        } else if self.runs {
            (self.runs, self.began) = (false, Some(now));
        }
        if speed <= STEADY && self.began.is_some() {
            self.steady.get_or_insert(now);
        }
    }

    /// The user shot right now.
    pub fn shoot(&mut self, course: &Course, keys: Keys, quick: f64, in_the_air: bool, now: Instant) -> Shot {
        let recent = |time: Option<Instant>| time.filter(|&time| now < time + SAME_MOVE);
        let held = || {
            let mut down = (0..4).filter(|&key| keys[key]);
            down.next().filter(|_| down.next().is_none())
        };
        let shot = if in_the_air {
            Shot::InTheAir
        } else if course.speed() <= STEADY {
            let time = |began| now.saturating_duration_since(began).as_millis() as u32;
            Shot::Good(recent(self.began).map(time))
        } else if !course.pushes_on(keys) {
            let ms = course.time_until(STEADY, keys, quick).as_millis() as u32;
            Shot::Early(ms.max(1), if keys.contains(&true) { None } else { course.main_key().map(opposite) })
        } else if recent(self.steady).is_some() {
            Shot::Late
        } else {
            Shot::Running(held())
        };
        self.last = Some((shot, now));
        self.history.push_back(shot.is_good());
        if self.history.len() > COUNTED {
            self.history.pop_front();
        }
        shot
    }

    /// The last shot, if it was not longer ago than this.
    pub fn shown(&self, most: Duration, now: Instant) -> Option<Shot> {
        self.last.filter(|last| now < last.1 + most).map(|last| last.0)
    }

    /// How many of the last shots were good, and how many there were.
    pub fn score(&self) -> (usize, usize) {
        (self.history.iter().filter(|&&good| good).count(), self.history.len())
    }

    /// Forgets the run, but not the score.
    pub fn stop(&mut self) {
        *self = Self { history: std::mem::take(&mut self.history), ..Self::default() };
    }
}

/// Taps the opposite key when the user lets go of one, until they stand.
#[derive(Default)]
pub struct Stopper {
    /// Since when the user holds each key.
    held: [Option<Instant>; 4],
    /// Since when we hold each key.
    tapping: [Option<Instant>; 4],
}

impl Stopper {
    /// A key has to be held this long, or it was only a touch. If the user may be typing it
    /// has to be longer than anybody holds a letter, because an extra one would be bad.
    const HELD: Duration = Duration::from_millis(100);
    const HELD_TYPING: Duration = Duration::from_millis(300);

    /// `real` is what the user holds. Returns the keys to hold for them. `most` is the
    /// longest a stop can take. How long it really takes depends on how fast they are.
    pub fn step(&mut self, real: Keys, course: &Course, typing: bool, most: Duration, now: Instant) -> Keys {
        let least = if typing { Self::HELD_TYPING } else { Self::HELD };
        for key in 0..4 {
            if real[key] {
                self.held[key].get_or_insert(now);
                continue;
            }
            let long = self.held[key].take().is_some_and(|since| now >= since + least);
            if long && !real[opposite(key)] && course.along(key) > f64::from(STEADY) / 100.0 {
                self.tapping[opposite(key)] = Some(now);
            }
        }
        for key in 0..4 {
            let stands = course.along(opposite(key)) <= 0.02;
            let users_turn = real[key] || real[opposite(key)];
            if self.tapping[key].is_some_and(|since| stands || users_turn || now >= since + most) {
                self.tapping[key] = None;
            }
        }
        self.tapping.map(|since| since.is_some())
    }

    /// Stops the user whatever they hold, because the game does not see their keys now.
    pub fn halt(&mut self, course: &Course, most: Duration, now: Instant) -> Keys {
        for (key, tapping) in self.tapping.iter_mut().enumerate() {
            let speed = course.along(opposite(key));
            *tapping = match *tapping {
                None => (speed > 0.1).then_some(now),
                since => since.filter(|&since| speed > 0.02 && now < since + most),
            };
        }
        self.held = [None; 4];
        self.tapping.map(|since| since.is_some())
    }

    pub fn is_busy(&self) -> bool {
        self.tapping.iter().any(Option::is_some)
    }
}

/// A click that waits until the user is slow enough.
#[derive(Clone, Copy)]
pub struct Click {
    began: Instant,
    /// When the game got it.
    sent: Option<Instant>,
    /// The finger is up again, but the game does not know that yet.
    let_go: bool,
    /// The movement keys belong to the user, and not to us.
    pub hands_off: bool,
    /// The user did something with the movement keys since the click. So they know what they
    /// want, and get them back right after the shot.
    pub changed: bool,
}

impl Click {
    /// Games can miss a click that is shorter than this.
    const SHORTEST: Duration = Duration::from_millis(30);

    pub fn new(now: Instant) -> Self {
        Self { began: now, sent: None, let_go: false, hands_off: false, changed: false }
    }

    pub fn waits(&self) -> bool {
        self.sent.is_none()
    }

    /// Says what the game should get now: the button going down or up. `steady` is being slow
    /// enough, and `most` is how long to wait for that.
    pub fn step(&mut self, steady: bool, most: Duration, now: Instant) -> Option<bool> {
        match self.sent {
            None if steady || now >= self.began + most => {
                self.sent = Some(now);
                Some(true)
            }
            Some(sent) if self.let_go && now >= sent + Self::SHORTEST => Some(false),
            _ => None,
        }
    }

    /// The finger went down again before the game got the first click.
    pub fn press_again(&mut self) {
        self.let_go = false;
    }

    /// The finger went up. Returns true if the game must not see that yet.
    pub fn release(&mut self, now: Instant) -> bool {
        self.let_go = self.sent.is_none_or(|sent| now < sent + Self::SHORTEST);
        self.let_go
    }

    /// The game has the button down, and only we can let go of it.
    pub fn owes_release(&self) -> bool {
        self.sent.is_some() && self.let_go
    }

    /// The same finger clicks again, right after the first click.
    pub fn send_again(&mut self, now: Instant) {
        (self.sent, self.let_go) = (Some(now), false);
    }

    /// We have to look again soon.
    pub fn is_busy(&self) -> bool {
        self.waits() || self.let_go
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Keys = [false; 4];
    const A: Keys = [false, true, false, false];
    const D: Keys = [false, false, false, true];
    const W: Keys = [true, false, false, false];

    struct Player {
        course: Course,
        shots: Shots,
        now: Instant,
    }

    impl Player {
        /// Runs to the right until up to speed.
        fn running() -> Self {
            let mut player = Self { course: Course::default(), shots: Shots::default(), now: Instant::now() };
            player.go(D, 1000);
            player
        }

        fn go(&mut self, keys: Keys, ms: u32) {
            for _ in 0..ms {
                self.now += Duration::from_millis(1);
                self.course.step(0.0, keys, false, 1.0, self.now);
                self.shots.follow(&self.course, keys, self.now);
            }
        }

        fn shoot(&mut self, keys: Keys) -> Shot {
            self.shots.shoot(&self.course, keys, 1.0, false, self.now)
        }
    }

    #[test]
    fn a_counter_strafe_is_good_between_too_early_and_too_late() {
        let after = |ms| {
            let mut player = Player::running();
            player.go(A, ms);
            player.shoot(A)
        };
        assert!(matches!(after(40), Shot::Early(25..=45, None)), "{:?}", after(40));
        for ms in [85, 120, 170] {
            assert_eq!(after(ms), Shot::Good(Some(ms - 1)), "after {ms}");
        }
        assert_eq!(after(260), Shot::Late);
        assert!(matches!(after(1400), Shot::Running(Some(1))), "that is a new run: {:?}", after(1400));
    }

    #[test]
    fn only_letting_go_takes_much_longer() {
        let mut player = Player::running();
        player.go(NONE, 100);
        assert!(matches!(player.shoot(NONE), Shot::Early(90..=130, Some(1))), "{:?}", player.shoot(NONE));
        player.go(NONE, 120);
        assert_eq!(player.shoot(NONE), Shot::Good(Some(219)));
        player.go(NONE, 2000);
        assert_eq!(player.shoot(NONE), Shot::Good(None), "just standing there");
    }

    #[test]
    fn running_and_flying_are_bad_and_the_score_counts_the_last_ten() {
        let mut player = Player::running();
        assert_eq!(player.shoot(D), Shot::Running(Some(3)));
        assert_eq!(player.shots.shoot(&player.course, D, 1.0, true, player.now), Shot::InTheAir);
        assert_eq!(player.shots.score(), (0, 2));
        player.go(NONE, 1000);
        for _ in 0..9 {
            player.shoot(NONE);
        }
        assert_eq!(player.shots.score(), (9, 10));
        let second = Duration::from_secs(1);
        assert!(player.shots.shown(second, player.now).is_some());
        assert!(player.shots.shown(second, player.now + second).is_none());
        player.shots.stop();
        assert_eq!(player.shots.score(), (9, 10));
    }

    /// Runs with the first keys, holds the next ones, and says for how long the other keys
    /// were tapped, and how fast the player still is in the end.
    fn stop(first: Keys, ms: u32, then: Keys) -> ([u32; 4], u32) {
        stop_typing(first, ms, then, false)
    }

    fn stop_typing(first: Keys, ms: u32, then: Keys, typing: bool) -> ([u32; 4], u32) {
        let (mut course, mut stopper, mut now) = (Course::default(), Stopper::default(), Instant::now());
        let mut tapped = [0; 4];
        for n in 0..ms + 200 {
            let real = if n < ms { first } else { then };
            now += Duration::from_millis(1);
            let ours = stopper.step(real, &course, typing, Duration::from_millis(200), now);
            course.step(0.0, std::array::from_fn(|key| real[key] || ours[key]), false, 1.0, now);
            (0..4).for_each(|key| tapped[key] += u32::from(ours[key]));
        }
        assert!(!stopper.is_busy());
        (tapped, course.speed())
    }

    #[test]
    fn stops_for_the_user() {
        let (tapped, speed) = stop(D, 1000, NONE);
        assert!((110..140).contains(&tapped[1]) && tapped[3] == 0 && speed <= 3, "{tapped:?} {speed}");
        let (tapped, _) = stop([true, false, false, true], 1000, NONE);
        assert!(tapped[1] > 60 && tapped[2] > 60, "both ways at once: {tapped:?}");
        let (tapped, speed) = stop([true, false, false, true], 1000, W);
        assert!(tapped[1] > 60 && tapped[2] == 0 && speed > 75, "still going forward: {tapped:?} {speed}");
    }

    #[test]
    fn leaves_the_users_own_moves_and_the_chat_alone() {
        assert_eq!(stop(D, 1000, A).0, [0; 4], "they counter strafe by hand");
        assert_eq!(stop(D, 60, NONE).0, [0; 4], "only a touch");
        assert_eq!(stop_typing(D, 200, NONE, true).0, [0; 4], "that could be a letter");
        assert!(stop_typing(D, 1000, NONE, true).0[1] > 100, "but nobody types like this");
    }

    #[test]
    fn a_slower_run_gets_a_shorter_tap() {
        // After this many ms of running they are this fast, and need this long to stand.
        for (ms, fast, least, most) in [(110, 45, 40, 70), (150, 57, 60, 85), (250, 77, 85, 105), (1000, 100, 110, 130)] {
            let mut course = Course::default();
            let start = Instant::now();
            for n in 0..=ms {
                course.step(0.0, D, false, 1.0, start + Duration::from_millis(n));
            }
            assert!(course.speed().abs_diff(fast) <= 3, "{ms}: {}", course.speed());
            let (tapped, speed) = stop(D, ms as u32, NONE);
            assert!((least..=most).contains(&tapped[1]) && speed <= 3, "{ms}: {tapped:?} {speed}");
        }
    }
}
