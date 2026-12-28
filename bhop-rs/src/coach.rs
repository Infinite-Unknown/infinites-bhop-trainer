//! Shows a lesson like a short video, and then checks what the user does.
//!
//! First the user watches, and every step takes one beat. Then it is their turn. They get
//! going by hopping, and then do the steps as slowly as they like. After a mistake they have
//! to stop hopping and start over, because in a real run the speed is gone too. That goes on
//! until they have had enough.
//!
//! Shooting lessons are on the ground, and there the shot itself says if it was right.
//! No macOS calls in here, so it is easy to test.

use std::time::{Duration, Instant};

use crate::learn::{Lesson, NONE, Step, mouse_path};
use crate::shoot::{STEADY, Shot};
use crate::strafe::{Keys, Turn};

/// One beat in a real run, in seconds: four strafes a second.
const BEAT: f64 = 0.25;
/// How long the finished move stays on the screen.
const END: Duration = Duration::from_millis(1200);
/// A new step does not call anything wrong for this long. First you have to see it.
const GRACE: Duration = Duration::from_millis(900);
/// Two keys can overlap for a moment. Only longer than this is a mistake.
const SLIP: Duration = Duration::from_millis(120);
/// Not hopping for longer than this means the speed is gone.
const LANDED: Duration = Duration::from_millis(300);
/// Keys this soon after a mistake are just the hands still going on.
const STILL_GOING: Duration = Duration::from_millis(500);
/// How long to hold a step without the mouse.
const HOLD: Duration = Duration::from_millis(400);
/// When hopping by hand, it is time for the next tap about now.
const NEXT_TAP: Duration = Duration::from_millis(700);
/// After no key for this long, the user does not want to practice any more.
const BORED: Duration = Duration::from_secs(15);
/// A strafe of this many degrees counts. Nobody turns exactly as far as we show it.
const ENOUGH: f64 = 12.0;

/// What the lesson shows at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moment {
    /// The user watches. Otherwise it is their turn.
    pub watch: bool,
    /// Their turn starts as soon as they hop.
    pub waits: bool,
    /// The step to do now. `None` just before the first and after the last.
    pub step: Option<usize>,
    /// How many steps are over.
    pub over: usize,
    /// Do something with Space now.
    pub space: bool,
    /// Where the mouse is, in thousandths of the path.
    pub mouse: u32,
    /// Keys that are wrong, or that are missing, and the mouse going the wrong way.
    pub wrong: Keys,
    pub wrong_turn: bool,
    /// The user is back at the first step because of a mistake.
    pub starts_over: bool,
    pub by_hand: bool,
    pub hopping: bool,
    /// Click now.
    pub click: bool,
    /// How the last shot of a shooting lesson went.
    pub shot: Option<Shot>,
    /// The user stopped, but without the other key.
    pub slid: bool,
    /// How fast the user is, in percent of running. Only in a shooting lesson.
    pub speed: Option<u32>,
}

impl Moment {
    /// The user did this step wrong, and has not started over yet.
    pub fn is_wrong(&self) -> bool {
        self.wrong_turn || self.wrong.contains(&true) || self.is_bad_shot()
    }

    pub fn is_bad_shot(&self) -> bool {
        self.shot.is_some_and(|shot| !shot.is_good())
    }

    /// What to tell the user. `too_fast` is about the mouse.
    pub fn say(&self, steps: &[Step], too_fast: bool) -> String {
        let Some(step) = self.step.and_then(|step| steps.get(step)) else {
            let text = match self {
                Self { watch: true, over: 0, .. } => "Watch",
                Self { watch: true, .. } => "Now you!",
                Self { waits: true, by_hand: true, .. } => "Get ready: tap Space",
                Self { waits: true, .. } => "Get ready: hold Space",
                Self { over: 0, .. } => "Click Show me",
                Self { shot: Some(Shot::Good(Some(ms))), .. } => return format!("Good! Stopped and shot in {ms} ms"),
                _ => "Good!",
            };
            return text.to_owned();
        };
        if self.slid {
            return format!("You only slid. {}", capital(&step.say(false)));
        }
        if let Some(shot) = self.shot.filter(|_| self.is_bad_shot()) {
            let more = shot.say_more().map(|more| format!(". {more}")).unwrap_or_default();
            return format!("{}{more}", shot.say());
        }
        let start = match self {
            Self { watch: true, .. } => "Watch",
            Self { wrong_turn: true, .. } => "Wrong way",
            _ if self.is_wrong() => "Wrong key",
            _ if too_fast => return "Too fast, turn slower".to_owned(),
            Self { starts_over: true, .. } => "Start over",
            _ => "Your turn",
        };
        format!("{start}: {}", step.say(self.by_hand))
    }

    /// A second line, for when it is not clear how to go on.
    pub fn say_more(&self, steps: &[Step]) -> Option<String> {
        if self.waits {
            return Some(if self.by_hand { "Again each time you land" } else { "Then do the move" }.to_owned());
        }
        self.is_wrong().then(|| match (steps[0].is_run(), self.by_hand, self.hopping) {
            (true, ..) => return format!("Press {} to start over", steps[0].keys()),
            (_, false, true) => "Let go of Space",
            (_, false, false) => "Hold Space to start over",
            (_, true, true) => "Stop tapping Space",
            (_, true, false) => "Tap Space to start over",
        }.to_owned())
    }
}

/// The same words with a big first letter.
fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

/// What the user does, for `Coach::follow`.
#[derive(Clone, Copy, Default)]
pub struct Doing {
    pub keys: Keys,
    /// They keep hopping. By hand that means the last tap was not long ago.
    pub hopping: bool,
    /// They just tapped Space by hand.
    pub tapped: bool,
    /// How far the screen just turned to the right, in degrees.
    pub right: f64,
    /// The way it is going, without the small wobbles.
    pub turning: Option<Turn>,
    /// They want to know about mistakes. Otherwise only the right moves matter.
    pub strict: bool,
    /// They just shot, and it went like this.
    pub shot: Option<Shot>,
    /// How fast they are, in percent of running.
    pub speed: u32,
}

/// A lesson that is on the screen: first the replay, then the user's turn.
pub struct Coach {
    pub steps: Vec<Step>,
    pub by_hand: bool,
    path: Vec<f64>,
    began: Instant,
    beat: Duration,
    practice: Option<Practice>,
}

impl Coach {
    pub fn new(lesson: &Lesson, now: Instant) -> Self {
        let steps = lesson.steps();
        let beat = Duration::from_secs_f64(BEAT * 100.0 / f64::from(lesson.speed.max(1)));
        // A moment to look before it starts
        let began = now + beat.clamp(Duration::from_millis(500), Duration::from_secs(1));
        // On the ground nobody hops, so Space stays as it is.
        let by_hand = lesson.by_hand && steps.iter().any(|step| !step.is_on_the_ground());
        Self { path: mouse_path(&steps), steps, by_hand, began, beat, practice: None }
    }

    pub fn is_about_shooting(&self) -> bool {
        self.steps.iter().any(|step| step.click)
    }

    /// How many beats have passed, with the part of the one that is running.
    fn beats(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.began).as_secs_f64() / self.beat.as_secs_f64()
    }

    fn is_shown(&self, now: Instant) -> bool {
        now >= self.began + self.beat * self.steps.len() as u32 + END
    }

    /// Outside of the game there is nothing to practice.
    pub fn is_over(&self, in_game: bool, now: Instant) -> bool {
        let bored = |practice: &Practice| practice.mistake.is_none() && now >= practice.last_action + BORED;
        let bored = self.practice.as_ref().is_some_and(bored);
        self.is_shown(now) && (!in_game || bored)
    }

    /// Follows what the user does in the game, once it is their turn.
    pub fn follow(&mut self, doing: Doing, now: Instant) {
        if self.is_shown(now) {
            let practice = self.practice.get_or_insert_with(|| Practice::new(&self.steps, now));
            practice.follow(&self.steps, self.by_hand, doing, now);
        }
    }

    pub fn moment(&self, now: Instant) -> Moment {
        let thousandths = |at: f64| (at.clamp(0.0, 1.0) * 1000.0).round() as u32;
        // Between the place before this step and the one after it
        let mouse = |step: usize, part: f64| {
            let (from, to) = (self.path[step], self.path[(step + 1).min(self.steps.len())]);
            thousandths(from + (to - from) * part.min(1.0))
        };
        if let Some(practice) = &self.practice {
            let step = (practice.finished.is_none() && !practice.waits).then_some(practice.step);
            let over = if practice.finished.is_some() { self.steps.len() } else { practice.step };
            let part = step.map_or(0.0, |step| practice.turned / self.steps[step].degrees.max(1.0));
            let Mistake { wrong, turn: wrong_turn, shot, slid } =
                practice.mistake.map(|mistake| mistake.0).unwrap_or_default();
            return Moment {
                watch: false,
                waits: practice.waits,
                step,
                over,
                space: practice.asks_for_space(&self.steps, self.by_hand, now),
                mouse: mouse(over, part),
                wrong,
                wrong_turn,
                starts_over: practice.starts_over && step == Some(0),
                by_hand: self.by_hand,
                hopping: practice.hopping,
                click: step.is_some_and(|step| self.steps[step].click) && practice.mistake.is_none(),
                shot: shot.or(practice.good_shot),
                slid,
                speed: self.is_about_shooting().then_some(practice.speed),
            };
        }
        let over = (self.beats(now) as usize).min(self.steps.len());
        let step = (now >= self.began && over < self.steps.len()).then_some(over);
        let part = self.beats(now).fract();
        let ease = (1.0 - (part * std::f64::consts::PI).cos()) / 2.0;
        let doing = step.map(|step| self.steps[step]);
        let hops = doing.is_some_and(|step| !step.is_on_the_ground());
        // Sliding to a stop takes all of the beat, and the other key about half of it.
        let speed = match doing {
            Some(Step { stop: true, keys: NONE, .. }) => 100.0 * (1.0 - part),
            Some(Step { stop: true, .. }) => 100.0 * (1.0 - part / 0.5).max(0.0),
            Some(Step { click: false, .. }) => 100.0,
            _ => 0.0,
        };
        Moment {
            watch: true,
            step,
            over,
            // By hand it is one tap on every beat.
            space: hops && (!self.by_hand || part < 0.5),
            mouse: mouse(over, if step.is_some() { ease } else { 0.0 }),
            by_hand: self.by_hand,
            click: doing.is_some_and(|step| step.click) && part < 0.6,
            speed: self.is_about_shooting().then_some(speed as u32),
            ..Moment::default()
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Mistake {
    wrong: Keys,
    turn: bool,
    shot: Option<Shot>,
    slid: bool,
}

/// The user's turn.
struct Practice {
    /// Nothing counts until the user hops.
    waits: bool,
    step: usize,
    began: Instant,
    /// How far the user turned the right way in this step, with the right keys and without.
    turned: f64,
    without: f64,
    /// Since when a step without the mouse is done right.
    held: Option<Instant>,
    /// Since when something is wrong.
    wrong: Option<Instant>,
    /// It was wrong for too long. The user sees why until they start over.
    mistake: Option<(Mistake, Instant)>,
    starts_over: bool,
    /// When the last step was done.
    finished: Option<Instant>,
    keys: Keys,
    hopping: bool,
    /// Since when they are not hopping, but should be.
    landed: Option<Instant>,
    last_tap: Option<Instant>,
    last_action: Instant,
    speed: u32,
    good_shot: Option<Shot>,
}

impl Practice {
    fn new(steps: &[Step], now: Instant) -> Self {
        Self {
            // A lesson that starts with a run gets going with the run.
            waits: !steps[0].is_run(),
            step: 0,
            began: now,
            turned: 0.0,
            without: 0.0,
            held: None,
            wrong: None,
            mistake: None,
            starts_over: false,
            finished: None,
            keys: NONE,
            hopping: false,
            landed: None,
            last_tap: None,
            last_action: now,
            speed: 0,
            good_shot: None,
        }
    }

    /// Back to the first step.
    fn restart(&mut self, steps: &[Step], now: Instant) {
        *self = Self {
            keys: self.keys,
            hopping: self.hopping,
            last_tap: self.last_tap,
            last_action: self.last_action,
            speed: self.speed,
            ..Self::new(steps, now)
        };
    }

    fn follow(&mut self, steps: &[Step], by_hand: bool, doing: Doing, now: Instant) {
        let pressed = (0..4).any(|key| doing.keys[key] && !self.keys[key]);
        let takes_off = doing.hopping && !self.hopping;
        if doing.keys != self.keys || takes_off || doing.tapped {
            self.last_action = now;
        }
        if doing.tapped {
            self.last_tap = Some(now);
        }
        (self.keys, self.hopping, self.speed) = (doing.keys, doing.hopping, doing.speed);

        if let Some((_, since)) = self.mistake {
            let goes = if steps[0].is_run() { pressed && now >= since + STILL_GOING } else { takes_off };
            if !goes {
                return;
            }
            self.restart(steps, now);
            self.starts_over = true;
        } else if let Some(since) = self.finished {
            if now < since + END {
                return;
            }
            self.restart(steps, now);
        }
        if self.waits {
            if !doing.hopping {
                return;
            }
            (self.waits, self.began) = (false, now);
        }
        // From the first hop on they have to keep hopping.
        let flies = !steps[0].is_run() || steps[..self.step].iter().any(|step| step.space);
        if flies && !doing.hopping {
            if now >= *self.landed.get_or_insert(now) + LANDED {
                self.restart(steps, now);
            }
            return;
        }
        self.landed = None;

        if steps.iter().any(|step| step.click) && self.follow_shot(steps, doing, now) {
            return;
        }
        let step = &steps[self.step];
        let is_last = self.step + 1 == steps.len();
        if self.is_done(step, is_last, by_hand, doing, now) {
            self.go_on(is_last, now);
            return;
        }
        if doing.strict {
            self.look_for_mistakes(step, doing, now);
        }
    }

    fn go_on(&mut self, is_last: bool, now: Instant) {
        (self.began, self.last_action) = (now, now);
        (self.turned, self.without, self.held, self.wrong) = (0.0, 0.0, None, None);
        if is_last { self.finished = Some(now) } else { self.step += 1 }
    }

    /// The parts of a shooting lesson where the user stops and shoots. How long they take is up
    /// to the ground, so only the speed and the shot count. Returns false if this step is
    /// like any other.
    fn follow_shot(&mut self, steps: &[Step], doing: Doing, now: Instant) -> bool {
        let step = &steps[self.step];
        let mut mistake = Mistake { shot: doing.shot.filter(|shot| !shot.is_good()), ..Mistake::default() };
        if step.stop && mistake.shot.is_none() {
            let steady = doing.speed <= STEADY;
            if if step.keys == NONE { steady } else { doing.keys == step.keys } {
                self.go_on(false, now);
            } else if steady && doing.keys == NONE {
                mistake = Mistake { slid: true, wrong: step.keys, ..mistake };
            }
        }
        if mistake != Mistake::default() {
            if doing.strict { self.mistake = Some((mistake, now)) } else { self.restart(steps, now) }
            return true;
        }
        if steps[self.step].click && doing.shot.is_some() {
            self.good_shot = doing.shot;
            self.go_on(self.step + 1 == steps.len(), now);
        }
        !step.is_run()
    }

    fn is_done(&mut self, step: &Step, is_last: bool, by_hand: bool, doing: Doing, now: Instant) -> bool {
        let right_keys = step.any_keys || doing.keys == step.keys;
        if step.space && by_hand {
            return right_keys && doing.tapped;
        }
        if step.degrees == 0.0 {
            if !right_keys || (step.space && !doing.hopping) {
                self.held = None;
                return false;
            }
            return now >= *self.held.get_or_insert(now) + HOLD;
        }
        let forward = if step.turn == Turn::Right { doing.right } else { -doing.right };
        if right_keys || step.is_flick() {
            self.turned = (self.turned + forward).max(0.0);
            self.without = 0.0;
        } else {
            self.without = (self.without + forward).max(0.0);
        }
        // Going on to the next step early is fine, after enough of this one.
        let enough = if step.is_flick() { step.degrees * 0.6 } else { ENOUGH };
        let went_on = doing.keys != step.keys || doing.turning == Some(step.turn.other());
        let all = if is_last { step.degrees * 0.75 } else { step.degrees };
        self.turned >= all || (self.turned >= enough && went_on)
    }

    fn look_for_mistakes(&mut self, step: &Step, doing: Doing, now: Instant) {
        // Turning the right way, but without the key
        let forgot = self.without >= ENOUGH;
        let mistake = Mistake {
            wrong: std::array::from_fn(|key| {
                !step.any_keys && (if step.keys[key] { forgot && !doing.keys[key] } else { doing.keys[key] })
            }),
            turn: step.degrees > 0.0 && doing.turning == Some(step.turn.other()),
            ..Mistake::default()
        };
        if mistake == Mistake::default() || now < self.began + GRACE {
            self.wrong = None;
        } else if now >= *self.wrong.get_or_insert(now) + SLIP {
            self.mistake = Some((mistake, now));
        }
    }

    fn asks_for_space(&self, steps: &[Step], by_hand: bool, now: Instant) -> bool {
        if self.waits {
            return true;
        }
        if self.mistake.is_some() {
            return !steps[0].is_run() && !self.hopping;
        }
        let step = &steps[self.step];
        if self.finished.is_some() || step.is_on_the_ground() {
            return false;
        }
        if by_hand { step.space || self.last_tap.is_none_or(|last| now >= last + NEXT_TAP) } else { !self.hopping }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course::Course;
    use crate::learn::{Level, WAYS};
    use crate::shoot::Shots;

    const W: Keys = WAYS[0].1;
    const A: Keys = WAYS[1].1;
    const S: Keys = WAYS[2].1;
    const D: Keys = WAYS[3].1;

    fn lesson() -> Lesson {
        Lesson { level: Level::Advanced, from: 0, to: 1, ..Lesson::default() }
    }

    fn page(page: usize) -> Lesson {
        Lesson { page, ..Lesson::default() }
    }

    /// A user who takes their turn, after watching.
    struct User {
        coach: Coach,
        now: Instant,
        hopping: bool,
    }

    impl User {
        fn new(lesson: &Lesson) -> Self {
            let start = Instant::now();
            let mut user =
                Self { coach: Coach::new(lesson, start), now: start + Duration::from_secs(20), hopping: false };
            user.act(NONE, 0.0, 10);
            user
        }

        /// Already hopping.
        fn ready(lesson: &Lesson) -> Self {
            let mut user = Self::new(lesson);
            user.hopping = true;
            user.act(NONE, 0.0, 10);
            user
        }

        /// Holds keys and turns the screen this many degrees to the right, over some time.
        fn act(&mut self, keys: Keys, right: f64, ms: u64) -> Moment {
            let turning = (right != 0.0).then_some(if right > 0.0 { Turn::Right } else { Turn::Left });
            for _ in 0..ms / 10 {
                self.now += Duration::from_millis(10);
                let right = right / (ms / 10) as f64;
                let doing = Doing { keys, hopping: self.hopping, right, turning, strict: true, ..Doing::default() };
                self.coach.follow(doing, self.now);
            }
            self.coach.moment(self.now)
        }

        fn tap(&mut self, keys: Keys) -> Moment {
            self.hopping = true;
            let doing = Doing { keys, hopping: true, tapped: true, strict: true, ..Doing::default() };
            self.coach.follow(doing, self.now);
            self.coach.moment(self.now)
        }

        fn say(&self) -> String {
            self.coach.moment(self.now).say(&self.coach.steps, false)
        }

        fn say_more(&self) -> Option<&'static str> {
            self.coach.moment(self.now).say_more(&self.coach.steps).map(|words| &*words.leak())
        }
    }

    #[test]
    fn it_waits_until_the_user_hops() {
        let mut user = User::new(&lesson());
        assert_eq!((user.say(), user.say_more()), ("Get ready: hold Space".to_owned(), Some("Then do the move")));
        let still = user.act(A, -60.0, 5000);
        assert!(still.waits && still.space && !still.is_wrong(), "nothing counts yet");
        user.hopping = true;
        user.act(NONE, 0.0, 10);
        assert_eq!((user.say(), user.say_more()), ("Your turn: hold D, mouse right".to_owned(), None));
        user.act(D, 40.0, 200);
        assert_eq!(user.say(), "Your turn: hold A, mouse left");
        // Letting go of Space stops the run. That is not a mistake, just start again.
        user.hopping = false;
        user.act(A, -5.0, 200);
        assert_eq!(user.say(), "Your turn: hold A, mouse left", "a short slip is fine");
        user.act(NONE, 0.0, 200);
        assert_eq!(user.say(), "Get ready: hold Space");
    }

    #[test]
    fn a_good_try() {
        let mut user = User::ready(&lesson());
        assert_eq!(user.say(), "Your turn: hold D, mouse right");
        // Nobody turns exactly 40 degrees, and the keys overlap a bit.
        user.act(D, 25.0, 200);
        user.act([false, true, false, true], 2.0, 40);
        assert_eq!(user.say(), "Your turn: hold A, mouse left");
        user.act(A, -50.0, 300);
        assert_eq!(user.say(), "Your turn: no keys, flick right");
        user.act(A, 10.0, 200); // let go a bit late
        user.act(NONE, 60.0, 200);
        user.act(W, 30.0, 700);
        let end = user.act(S, -35.0, 900);
        assert_eq!((end.step, end.over, user.say()), (None, 5, "Good!".to_owned()));
        user.act(NONE, 0.0, 1300);
        assert_eq!(user.say(), "Your turn: hold D, mouse right", "and again, still hopping");
    }

    #[test]
    fn a_mistake_starts_over() {
        let mut user = User::ready(&lesson());
        user.act(D, 25.0, 200);
        user.act(A, -25.0, 200);
        // Strafing on instead of the flick is the wrong order.
        let flick = user.act(D, 20.0, 1100);
        assert_eq!((flick.step, flick.wrong, flick.is_wrong()), (Some(2), D, true));
        assert_eq!(user.say(), "Wrong key: no keys, flick right");
        // It stays on the screen, whatever happens to the mouse and the keys.
        user.act(D, -30.0, 3000);
        assert_eq!((user.act(A, 90.0, 60_000).step, user.say_more()), (Some(2), Some("Let go of Space")));
        user.hopping = false;
        let stopped = user.act(NONE, 0.0, 5000);
        assert!(stopped.is_wrong() && stopped.space);
        assert_eq!(user.say_more(), Some("Hold Space to start over"));
        assert!(!user.coach.is_over(true, user.now + BORED));
        user.hopping = true;
        user.act(NONE, 0.0, 10);
        assert_eq!(user.say(), "Start over: hold D, mouse right");
        user.act(D, 25.0, 200);
        assert_eq!(user.act(A, -5.0, 100).step, Some(1));
        assert_eq!(user.say(), "Your turn: hold A, mouse left");
    }

    #[test]
    fn it_says_what_was_wrong() {
        for (keys, right, wrong, says) in [
            (A, 0.0, A, "Wrong key: hold D, mouse right"),
            (D, -40.0, NONE, "Wrong way: hold D, mouse right"),
            (NONE, 40.0, D, "Wrong key: hold D, mouse right"), // forgot the key
        ] {
            let mut user = User::ready(&lesson());
            assert_eq!(user.act(keys, right, 1200).wrong, wrong);
            assert_eq!(user.say(), says);
        }
    }

    #[test]
    fn running_and_jumping() {
        let mut user = User::new(&page(1));
        assert_eq!(user.say(), "Your turn: hold W", "this one starts with a run");
        user.act(W, 0.0, 420);
        assert_eq!(user.say(), "Your turn: hold W and Space");
        assert_eq!(user.act(W, 0.0, 2000).step, Some(1), "waits for the hop");
        user.hopping = true;
        user.act(W, 0.0, 420);
        assert_eq!(user.say(), "Your turn: let go of W, keep Space");
        assert!(!user.act(W, 0.0, 800).is_wrong(), "time to read it and let go");
        assert_eq!(user.act(W, 0.0, 300).wrong, W, "W is not needed in the air");
        user.hopping = false;
        user.act(NONE, 0.0, 600);
        assert_eq!(user.say_more(), Some("Press W to start over"));
        user.act(W, 0.0, 10);
        assert_eq!(user.say(), "Start over: hold W");
        user.act(W, 0.0, 420);
        user.hopping = true;
        user.act(W, 0.0, 420);
        user.act(NONE, 0.0, 900);
        assert_eq!(user.say(), "Good!");

        let mut user = User::ready(&page(0));
        assert!(!user.act(W, 0.0, 1300).is_wrong(), "only the hopping matters on page one");
    }

    #[test]
    fn hopping_by_hand() {
        let mut user = User::new(&Lesson { by_hand: true, ..page(0) });
        assert_eq!((user.say(), user.say_more()), ("Get ready: tap Space".to_owned(), Some("Again each time you land")));
        assert_eq!(user.tap(NONE).step, Some(1), "the tap that gets you going counts");
        assert_eq!(user.act(NONE, 0.0, 600).step, Some(1), "every step needs its own tap");
        for _ in 0..3 {
            user.tap(NONE);
            user.act(NONE, 0.0, 600);
        }
        assert_eq!(user.say(), "Good!");

        let mut user = User::new(&Lesson { by_hand: true, ..lesson() });
        assert!(!user.tap(NONE).space);
        assert!(user.act(D, 30.0, 700).space, "time to tap again");
        assert!(!user.tap(D).space);
        user.act(A, 30.0, 1100);
        assert_eq!((user.say(), user.say_more()), ("Wrong way: hold A, mouse left".to_owned(), Some("Stop tapping Space")));
        user.hopping = false;
        user.act(NONE, 0.0, 100);
        assert_eq!(user.say_more(), Some("Tap Space to start over"));
        user.tap(NONE);
        assert_eq!(user.say(), "Start over: hold D, mouse right");
    }

    #[test]
    fn with_mistakes_off_only_the_right_moves_count() {
        let mut user = User::ready(&lesson());
        let doing = Doing { keys: A, hopping: true, ..Doing::default() };
        for _ in 0..300 {
            user.now += Duration::from_millis(10);
            user.coach.follow(doing, user.now);
        }
        assert_eq!(user.say(), "Your turn: hold D, mouse right");
    }

    #[test]
    fn it_ends_when_the_user_stops() {
        let mut user = User::ready(&lesson());
        assert!(user.coach.is_over(false, user.now), "no turn outside of the game");
        user.act(D, 5.0, 100);
        let later = |seconds| user.now + Duration::from_secs(seconds);
        assert!(!user.coach.is_over(true, later(14)) && user.coach.is_over(true, later(15)));
    }

    #[test]
    fn the_replay_keeps_time() {
        let start = Instant::now();
        let coach = Coach::new(&Lesson { speed: 50, ..lesson() }, start); // half a second each
        let at = |ms| coach.moment(start + Duration::from_millis(ms));
        assert_eq!((at(0).step, at(0).mouse), (None, 0));
        assert_eq!((at(500).step, at(500).mouse), (Some(0), 0));
        assert_eq!((at(750).step, at(750).mouse), (Some(0), 154), "half of the way to 40 of 130");
        assert_eq!((at(1000).step, at(1000).mouse, at(1000).over), (Some(1), 308, 1));
        assert_eq!((at(3100).step, at(3100).mouse, at(3100).over), (None, 692, 5));
        let say = |ms| at(ms).say(&coach.steps, false);
        assert_eq!([say(0), say(600), say(3100)], ["Watch", "Watch: hold D, mouse right", "Now you!"]);
        assert!(at(600).space && at(900).space, "Space stays down");
        let by_hand = Coach::new(&Lesson { speed: 50, by_hand: true, ..lesson() }, start);
        let space = |ms| by_hand.moment(start + Duration::from_millis(ms)).space;
        assert_eq!((space(600), space(900), space(1100)), (true, false, true), "one tap on each beat");
    }

    /// Somebody in a shooting lesson, with real ground under their feet.
    struct Shooter {
        coach: Coach,
        course: Course,
        shots: Shots,
        now: Instant,
    }

    impl Shooter {
        fn new(shot: usize) -> Self {
            let start = Instant::now();
            let coach = Coach::new(&Lesson { level: Level::Shooting, shot, by_hand: true, ..Lesson::default() }, start);
            let now = start + Duration::from_secs(20);
            let mut shooter = Self { coach, course: Course::default(), shots: Shots::default(), now };
            shooter.go(NONE, 10);
            shooter
        }

        /// Holds the keys this long, and then shoots or does not.
        fn act(&mut self, keys: Keys, ms: u32, shoots: bool) -> Moment {
            for n in 0..ms / 5 {
                self.now += Duration::from_millis(5);
                self.course.step(0.0, keys, false, 1.0, self.now);
                self.shots.follow(&self.course, keys, self.now);
                let shoots = shoots && n + 1 == ms / 5;
                let shot = shoots.then(|| self.shots.shoot(&self.course, keys, 1.0, false, self.now));
                let doing = Doing { keys, strict: true, shot, speed: self.course.speed(), ..Doing::default() };
                self.coach.follow(doing, self.now);
            }
            self.coach.moment(self.now)
        }

        fn go(&mut self, keys: Keys, ms: u32) -> Moment {
            self.act(keys, ms, false)
        }

        fn shoot(&mut self, keys: Keys, ms: u32) -> Moment {
            self.act(keys, ms, true)
        }

        fn say(&self) -> String {
            self.coach.moment(self.now).say(&self.coach.steps, false)
        }
    }

    #[test]
    fn a_counter_strafe_and_a_shot() {
        let mut user = Shooter::new(1);
        assert_eq!(user.say(), "Your turn: hold D");
        assert!(!user.coach.by_hand && !user.go(NONE, 10).space, "Space has nothing to do here");
        assert_eq!(user.go(D, 1200).step, Some(1), "they can run as long as they like");
        assert_eq!(user.say(), "Your turn: let go, tap A");
        assert!(user.go(A, 40).click);
        assert_eq!(user.say(), "Your turn: click now");
        assert_eq!(user.shoot(A, 60).over, 3);
        assert_eq!(user.say(), "Good! Stopped and shot in 95 ms");
        user.go(NONE, 1500);
        assert_eq!(user.say(), "Your turn: hold D", "and again");

        // As slow as they like: a short tap, a break, and then the shot
        user.go(D, 600);
        user.go(A, 100);
        user.go(NONE, 1500);
        assert_eq!(user.shoot(NONE, 10).over, 3);
    }

    #[test]
    fn shooting_mistakes_say_what_was_wrong() {
        let after = |keys, ms| {
            let mut user = Shooter::new(1);
            user.go(D, 700);
            let moment = user.shoot(keys, ms);
            assert!(moment.is_wrong(), "{moment:?}");
            assert_eq!(moment.say_more(&user.coach.steps).unwrap(), "Press D to start over");
            (user.say(), user)
        };
        assert_eq!(after(D, 50).0, "You were running. Let go of D, tap A");
        assert!(after(A, 30).0.starts_with("Too early. Wait "));
        assert_eq!(after(A, 280).0, "Too late. Tap the other key shorter");
        assert_eq!(after(NONE, 100).0, "Too early. Tap A to stop faster");
        let (slid, mut user) = after(NONE, 400);
        assert_eq!(slid, "You only slid. Let go, tap A");
        user.go(D, 200);
        assert_eq!(user.say(), slid, "still going on");
        user.go(NONE, 400);
        user.go(D, 20);
        assert_eq!(user.say(), "Start over: hold D");
    }

    #[test]
    fn letting_go_is_enough_in_the_first_shooting_lesson() {
        let mut user = Shooter::new(0);
        user.go(D, 700);
        assert_eq!(user.say(), "Your turn: let go and slide");
        assert!(user.shoot(NONE, 100).is_bad_shot());
        user.go(NONE, 600);
        user.go(D, 700);
        assert!(user.go(NONE, 250).click);
        assert_eq!(user.shoot(NONE, 10).over, 3);
    }

    #[test]
    fn both_ways_and_the_replay() {
        let mut user = Shooter::new(3);
        user.go(D, 600);
        user.shoot(A, 100);
        assert_eq!(user.say(), "Your turn: hold A");
        user.go(A, 700);
        assert_eq!(user.shoot(D, 100).over, 6);

        let start = Instant::now();
        let coach = Coach::new(&Lesson { level: Level::Shooting, shot: 1, speed: 25, ..Lesson::default() }, start);
        let at = |ms: u64| coach.moment(start + Duration::from_millis(1000 + ms));
        assert_eq!((at(500).speed, at(500).space, at(500).click), (Some(100), false, false));
        assert_eq!((at(1600).step, at(1600).speed), (Some(1), Some(0)));
        assert!(at(2100).click && !at(2900).click);
    }
}
