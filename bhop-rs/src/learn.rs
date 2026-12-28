//! What there is to learn: a short tutorial, and moves that change direction. `coach` shows
//! it and checks what the user does.
//!
//! A move is five steps. Strafe one way twice, let go of the keys and flick the screen so the
//! flight points the new way, then strafe that way twice.
//! No macOS calls in here, so it is easy to test.

use crate::hop::Input;
use crate::strafe::{Keys, Turn, angle_of, keys_for, wrap};

/// Every way to fly, with the keys that point there.
pub const WAYS: [(&str, Keys); 8] = [
    ("Forward", [true, false, false, false]),
    ("Left", [false, true, false, false]),
    ("Back", [false, false, true, false]),
    ("Right", [false, false, false, true]),
    ("Forward left", [true, true, false, false]),
    ("Forward right", [true, false, false, true]),
    ("Back left", [false, true, true, false]),
    ("Back right", [false, false, true, true]),
];
/// Slowest and fastest replay, in percent of a real run.
pub const SPEEDS: (u32, u32) = (10, 150);
/// How far to turn in one strafe, in degrees.
const STRAFE: f64 = 40.0;
/// One page of the tutorial.
pub struct Page {
    pub title: &'static str,
    pub text: &'static str,
    steps: &'static [Step],
}

pub const NONE: Keys = [false; 4];
const RUN: Step =
    Step { keys: WAYS[0].1, any_keys: false, space: false, turn: Turn::Left, degrees: 0.0, stop: false, click: false };
const RUN_AND_JUMP: Step = Step { space: true, ..RUN };
const JUMP: Step = Step { keys: NONE, ..RUN_AND_JUMP };
const HOP: Step = Step { any_keys: true, ..JUMP };
const LEFT: Step = Step { keys: WAYS[1].1, degrees: STRAFE, ..RUN };
const RIGHT: Step = Step { keys: WAYS[3].1, turn: Turn::Right, ..LEFT };
const RUN_LEFT: Step = Step { keys: WAYS[1].1, ..RUN };
const RUN_RIGHT: Step = Step { keys: WAYS[3].1, ..RUN };
const LET_GO: Step = Step { keys: NONE, stop: true, ..RUN };
const TAP_LEFT: Step = Step { stop: true, ..RUN_LEFT };
const TAP_RIGHT: Step = Step { stop: true, ..RUN_RIGHT };
const CLICK: Step = Step { keys: NONE, any_keys: true, click: true, ..RUN };

pub const PAGES: [Page; 6] = [
    Page {
        title: "What is bhop?",
        text: "Bhop is short for bunny hop. The ground slows you down, but the air does not. \
               So you jump again the moment you land, and you keep your speed.",
        steps: &[HOP, HOP, HOP, HOP],
    },
    Page {
        title: "Start with a run",
        text: "Hold W to run, then hop with Space. As soon as you are in the air, let go of W. \
               You don't need it up there.",
        steps: &[RUN, RUN_AND_JUMP, JUMP, JUMP],
    },
    Page {
        title: "Turn left in the air",
        text: "Hold A and move the mouse left, slow and smooth. The key and the mouse go the same \
               way. This is called a strafe, and it makes you faster.",
        steps: &[LEFT],
    },
    Page {
        title: "Now the other side",
        text: "Hold D and move the mouse right. Don't hold A and D together. They cancel each \
               other out.",
        steps: &[RIGHT],
    },
    Page {
        title: "Put it together",
        text: "Run, jump, then swing: A and left, D and right, again and again while you keep \
               hopping. Every swing adds a little speed.",
        steps: &[RUN_AND_JUMP, LEFT, RIGHT, LEFT, RIGHT],
    },
    Page {
        title: "Don't turn too fast",
        text: "The faster you fly, the slower you have to turn. Stay behind the small line on the \
               bar. Can you do it? Then go to Advanced and change direction.",
        steps: &[LEFT, RIGHT, LEFT, RIGHT],
    },
];

/// The tutorial about shooting.
pub const SHOOTING: [Page; 4] = [
    Page {
        title: "Stop before you shoot",
        text: "Run and shoot, and your bullets fly everywhere. Stand still, and they go where you \
               aim. So run, let go, wait until you stand, then click.",
        steps: &[RUN_RIGHT, LET_GO, CLICK],
    },
    Page {
        title: "Stop with the other key",
        text: "Letting go is slow, because you slide. Let go of D and tap A for a moment. Now you \
               stop more than twice as fast. This is called a counter strafe.",
        steps: &[RUN_RIGHT, TAP_LEFT, CLICK],
    },
    Page {
        title: "Now the other side",
        text: "Run with A, let go, tap D, click. Tap it, don't hold it. Hold it too long, and you \
               run the other way.",
        steps: &[RUN_LEFT, TAP_RIGHT, CLICK],
    },
    Page {
        title: "Both ways",
        text: "Run out, stop, shoot, then run back and do it again. This is how good players peek \
               around a corner. Make it clean first. Fast comes by itself.",
        steps: &[RUN_RIGHT, TAP_LEFT, CLICK, RUN_LEFT, TAP_RIGHT, CLICK],
    },
];

/// The three parts of the Learn tab, in the order they are there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    /// The tutorial in `PAGES`.
    Simple,
    /// Moves that change direction.
    Advanced,
    /// The tutorial in `SHOOTING`.
    Shooting,
}

pub const LEVELS: [Level; 3] = [Level::Simple, Level::Advanced, Level::Shooting];

/// What the user wants to learn. The ways are places in `WAYS`.
#[derive(Clone, Debug, PartialEq)]
pub struct Lesson {
    /// The two keys work in the game.
    pub on: bool,
    pub level: Level,
    /// The user hops by hand while a lesson is on the screen, and we leave Space alone.
    pub by_hand: bool,
    /// The place in `PAGES`, and in `SHOOTING`.
    pub page: usize,
    pub shot: usize,
    pub from: usize,
    pub to: usize,
    pub speed: u32,
    /// The key that starts and stops it, and the one that goes on to the next.
    pub keys: [Input; 2],
}

impl Default for Lesson {
    fn default() -> Self {
        // [ and ], because games and chats hardly ever use them.
        Self {
            on: true,
            level: Level::Simple,
            by_hand: false,
            page: 0,
            shot: 0,
            from: 0,
            to: 1,
            speed: 25,
            keys: [Input::Key(33), Input::Key(30)],
        }
    }
}

/// One thing to do: hold these keys and turn this far.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub keys: Keys,
    /// The keys do not matter.
    pub any_keys: bool,
    /// This step is about the jump.
    pub space: bool,
    pub turn: Turn,
    /// Can be 0, when the mouse does nothing.
    pub degrees: f64,
    /// Stop running, with these keys or without any.
    pub stop: bool,
    /// Click with the left mouse button.
    pub click: bool,
}

impl Step {
    /// Only the mouse moves.
    pub fn is_flick(&self) -> bool {
        self.keys == NONE && self.degrees > 0.0
    }

    /// Running on the ground, before the first hop.
    pub fn is_run(&self) -> bool {
        self.is_on_the_ground() && !self.stop && !self.click
    }

    /// Nothing to do with hopping.
    pub fn is_on_the_ground(&self) -> bool {
        self.degrees == 0.0 && !self.space
    }

    /// The keys of this step, like "W + A".
    pub fn keys(&self) -> String {
        let names = ["W", "A", "S", "D"].into_iter().zip(self.keys).filter(|key| key.1).map(|key| key.0);
        names.collect::<Vec<_>>().join(" + ")
    }

    /// What to do, in a few words.
    pub fn say(&self, by_hand: bool) -> String {
        let side = if self.turn == Turn::Left { "left" } else { "right" };
        let keys = self.keys();
        match self {
            Self { click: true, .. } => "click now".to_owned(),
            Self { stop: true, keys: NONE, .. } => "let go and slide".to_owned(),
            Self { stop: true, .. } => format!("let go, tap {keys}"),
            _ if self.is_flick() => format!("no keys, flick {side}"),
            _ if self.degrees > 0.0 => format!("hold {keys}, mouse {side}"),
            _ if self.is_run() => format!("hold {keys}"),
            Self { any_keys: true, .. } => if by_hand { "tap Space" } else { "hold Space" }.to_owned(),
            Self { keys: NONE, .. } if by_hand => "let go of W, tap Space".to_owned(),
            Self { keys: NONE, .. } => "let go of W, keep Space".to_owned(),
            _ if by_hand => format!("hold {keys}, tap Space"),
            _ => format!("hold {keys} and Space"),
        }
    }
}

impl Lesson {
    pub fn steps(&self) -> Vec<Step> {
        if let Some(page) = self.page() {
            return page.steps.to_vec();
        }
        let angle = |way: usize| angle_of(WAYS[way].1).unwrap_or(0.0);
        let strafe = |way: usize, turn| Step { keys: keys_for(WAYS[way].1, Some(turn)), turn, ..LEFT };
        // The flight stays as it is, so to have it on the left the screen has to go right.
        let change = wrap(angle(self.to) - angle(self.from));
        if change == 0.0 {
            return [Turn::Left, Turn::Right, Turn::Left, Turn::Right].map(|turn| strafe(self.from, turn)).to_vec();
        }
        let turn = if change > 0.0 || change == -180.0 { Turn::Right } else { Turn::Left };
        let back = turn.other();
        let flick = Step { keys: NONE, turn, degrees: change.abs(), ..LEFT };
        vec![strafe(self.from, turn), strafe(self.from, back), flick, strafe(self.to, turn), strafe(self.to, back)]
    }

    /// The page to show. `None` for Advanced, which has none.
    pub fn page(&self) -> Option<&'static Page> {
        match self.level {
            Level::Simple => PAGES.get(self.page),
            Level::Advanced => None,
            Level::Shooting => SHOOTING.get(self.shot),
        }
    }

    /// Goes on to the next page or way to end up. Starts over after the last one.
    pub fn next(&mut self) {
        self.go(1);
    }

    pub fn back(&mut self) {
        // All the way around, less one
        self.go(match self.level {
            Level::Simple => PAGES.len(),
            Level::Advanced => WAYS.len(),
            Level::Shooting => SHOOTING.len(),
        } - 1);
    }

    fn go(&mut self, by: usize) {
        match self.level {
            Level::Simple => self.page = (self.page + by) % PAGES.len(),
            Level::Shooting => self.shot = (self.shot + by) % SHOOTING.len(),
            Level::Advanced => {
                self.to = (self.to + by) % WAYS.len();
                if self.to == self.from {
                    self.to = (self.to + by) % WAYS.len();
                }
            }
        }
    }
}

/// Where the mouse is before every step and after the last one, from 0 (left) to 1 (right).
pub fn mouse_path(steps: &[Step]) -> Vec<f64> {
    let mut at = 0.0;
    let mut path = vec![at];
    path.extend(steps.iter().map(|step| {
        at += if step.turn == Turn::Right { step.degrees } else { -step.degrees };
        at
    }));
    let (left, right) = path.iter().fold((0.0_f64, 0.0_f64), |(left, right), &at| (left.min(at), right.max(at)));
    let middle = path.iter().map(|_| 0.5);
    if left == right { middle.collect() } else { path.iter().map(|at| (at - left) / (right - left)).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: Keys = WAYS[0].1;
    const A: Keys = WAYS[1].1;
    const S: Keys = WAYS[2].1;
    const D: Keys = WAYS[3].1;

    fn lesson(from: usize, to: usize) -> Lesson {
        Lesson { level: Level::Advanced, from, to, ..Lesson::default() }
    }

    #[test]
    fn forward_to_left() {
        let steps: Vec<_> = lesson(0, 1).steps().iter().map(|step| (step.keys, step.turn, step.degrees)).collect();
        assert_eq!(
            steps,
            [
                (D, Turn::Right, 40.0),
                (A, Turn::Left, 40.0),
                (NONE, Turn::Right, 90.0),
                (W, Turn::Right, 40.0),
                (S, Turn::Left, 40.0),
            ]
        );
        let path: Vec<_> = mouse_path(&lesson(0, 1).steps()).iter().map(|at| (at * 130.0).round() as i32).collect();
        assert_eq!(path, [0, 40, 0, 90, 130, 90], "as far as a real mouse would go");
        assert_eq!(lesson(0, 2).steps()[2].degrees, 180.0);
        assert_eq!(lesson(0, 5).steps()[2].turn, Turn::Left);
        assert_eq!(lesson(0, 0).steps().len(), 4, "the same way twice is just strafing");
    }

    #[test]
    fn next_goes_through_all_other_ways() {
        let mut lesson = lesson(2, 1);
        let ways: Vec<_> = (0..7)
            .map(|_| {
                lesson.next();
                lesson.to
            })
            .collect();
        assert_eq!(ways, [3, 4, 5, 6, 7, 0, 1]);
        lesson.back();
        assert_eq!(lesson.to, 0);

        let mut lesson = Lesson::default();
        lesson.back();
        assert_eq!(lesson.page, PAGES.len() - 1);
        lesson.next();
        assert_eq!((lesson.page, lesson.to), (0, 1));
        lesson.level = Level::Shooting;
        lesson.back();
        assert_eq!((lesson.page, lesson.shot, lesson.steps().len()), (0, SHOOTING.len() - 1, 6));
    }

    #[test]
    fn every_page_has_something_to_show() {
        let shooting = (0..SHOOTING.len()).map(|shot| Lesson { level: Level::Shooting, shot, ..Lesson::default() });
        for lesson in (0..PAGES.len()).map(|page| Lesson { page, ..Lesson::default() }).chain(shooting) {
            let steps = lesson.steps();
            assert!((1..=6).contains(&steps.len()), "more do not fit next to each other");
            assert!(mouse_path(&steps).iter().all(|at| (0.0..=1.0).contains(at)));
        }
    }
}
