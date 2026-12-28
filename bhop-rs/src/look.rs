//! What the overlay shows, and how it looks. No macOS calls in here.

use crate::coach::Moment;
use crate::shoot::Shot;
use crate::strafe::{Keys, Turn};

/// Smallest and biggest size of one key, in points.
pub const SIZES: (u32, u32) = (24, 96);
/// Least and most solid, in percent.
pub const SOLID: (u32, u32) = (20, 100);

/// Shortest and longest time to show how a shot went, in milliseconds.
pub const SHOT_TIMES: (u32, u32) = (500, 4000);

/// Strictest and loosest "too fast" line, in percent.
pub const LIMITS: (u32, u32) = (50, 200);

/// Everything the user can change about the overlay. It is the same for all configs.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub on: bool,
    pub size: u32,
    pub solid: u32,
    /// The color of a key that is down, as 0xRRGGBB.
    pub color: u32,
    pub space: bool,
    /// The mouse, with arrows for the way the screen turns and a bar for how far.
    pub mouse: bool,
    /// A dial with an arrow for the way the user really moves.
    pub direction: bool,
    /// A number for how fast.
    pub speed: bool,
    /// How strict the "too fast" line is, in percent. More lets the user turn faster.
    pub limit: u32,
    /// Put a ring around mistakes, in this color.
    pub mistakes: bool,
    pub mistake_color: u32,
    /// How to show a checked shot: with words, with a ring around the mouse, or both.
    pub shot_words: bool,
    pub shot_ring: bool,
    /// Say what to do better too.
    pub shot_tips: bool,
    /// The ring of a good shot. A bad one has the color of a mistake.
    pub shot_color: u32,
    pub shot_time: u32,
    /// The middle of the overlay on the screen. `None` until the user moves it somewhere.
    pub place: Option<(i32, i32)>,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            on: true,
            size: 48,
            solid: 100,
            color: 0xFF_FFFF,
            space: true,
            mouse: true,
            direction: true,
            speed: true,
            limit: 100,
            mistakes: true,
            mistake_color: 0xFF_3B30,
            shot_words: true,
            shot_ring: true,
            shot_tips: true,
            shot_color: 0xFF_FFFF,
            shot_time: 1500,
            place: None,
        }
    }
}

impl Look {
    /// Checked shots need words. A ring alone is only enough if there is a mouse to put it on.
    pub fn says_shots(&self) -> bool {
        self.shot_words || !self.shot_ring || !self.mouse
    }
}

/// What the game sees right now, and what a replay shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lit {
    /// W, A, S and D.
    pub keys: Keys,
    pub space: bool,
    /// The left and right mouse buttons.
    pub clicks: [bool; 2],
    pub turn: Option<Turn>,
    /// How many degrees the screen turned that way so far.
    pub swung: u32,
    /// How many more degrees the screen can turn without slowing down. `None` if any.
    pub room: Option<i32>,
    pub too_fast: bool,
    /// The way the user moves, in degrees left of where they look. `None` if they stand still
    /// or do not want to see it.
    pub course: Option<i32>,
    pub speed: Option<u32>,
    /// How the last shot went, for a moment.
    pub shot: Option<Shot>,
    /// A replay that is running.
    pub play: Option<Moment>,
}

impl Lit {
    /// True if this differs from `old` in more than how far the mouse went.
    pub fn is_news(&self, old: &Self) -> bool {
        let steady = |lit: &Self| {
            let play = lit.play.map(|play| Moment { mouse: 0, speed: None, ..play });
            Self { swung: 0, room: lit.room.map(|_| 0), course: lit.course.map(|_| 0), speed: None, play, ..*lit }
        };
        steady(self) != steady(old)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_news_but_degrees_are_not() {
        let play = Moment { step: Some(1), over: 1, mouse: 300, ..Moment::default() };
        let old = Lit {
            turn: Some(Turn::Left),
            swung: 10,
            room: Some(5),
            course: Some(20),
            speed: Some(100),
            play: Some(play),
            ..Lit::default()
        };
        let mouse = Some(Moment { mouse: 320, ..play });
        let moved = Lit { swung: 14, room: Some(2), course: Some(-4), speed: Some(112), play: mouse, ..old };
        assert!(!moved.is_news(&old));
        for news in [
            Lit { space: true, ..moved },
            Lit { turn: Some(Turn::Right), ..moved },
            Lit { too_fast: true, ..moved },
            Lit { course: None, ..moved },
            Lit { clicks: [true, false], ..moved },
            Lit { play: Some(Moment { step: Some(2), over: 2, ..play }), ..moved },
            Lit { play: Some(Moment { wrong_turn: true, ..play }), ..moved },
        ] {
            assert!(news.is_news(&old));
        }
    }
}
