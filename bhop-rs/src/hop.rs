//! Decides when to hop. No macOS calls in here, so it is easy to test.

use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::coach::{Coach, Doing};
use crate::configs::Configs;
use crate::course::Course;
use crate::flight::Flight;
use crate::learn::{Lesson, Step};
use crate::look::{Lit, Look};
use crate::strafe::{GAME_KEYS, Rules, Strafer};
use crate::swing::Style;

const ESCAPE: Input = Input::Key(53);
pub const SPACE: Input = Input::Key(49);

/// Shortest and longest time a slider can pick, in milliseconds.
pub const MIN_MS: u32 = 10;
pub const MAX_MS: u32 = 100;
/// The most a time can randomly change, in percent.
pub const MAX_RANDOM: u32 = 50;
/// The most sideways mouse movement a strafe can ignore, in pixels.
pub const MAX_FILTER: u32 = 20;
/// How far the screen can swing to each side, in degrees, and how many times a second.
pub const ANGLES: (u32, u32) = (5, 45);
pub const SWINGS: (u32, u32) = (1, 8);
/// The least and most mouse movement that can turn the screen a full circle, in pixels.
pub const FULL_TURNS: (u32, u32) = (200, 60_000);
/// How many buttons fit in the window, not counting Space.
pub const MAX_BUTTONS: usize = 6;

/// How long each tap is pressed, and the gap after it, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub down: u32,
    pub up: u32,
}

/// Ready-made speeds. The window lists these, then "Custom".
pub const PRESETS: [(&str, Timing); 3] = [
    ("Slow", Timing { down: 50, up: 50 }),
    ("Normal", Timing { down: 25, up: 25 }),
    ("Fast", Timing { down: 15, up: 15 }),
];
const NORMAL: usize = 1;
/// The speed number that means "use the custom timing".
pub const CUSTOM: usize = PRESETS.len();

/// A key, or a mouse button counted from 0 the way macOS does ("Mouse 4" is 3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Key(u16),
    Mouse(u16),
}

/// What a hop button does when pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// Hop while it is down.
    Hold,
    /// Press to start, press again to stop.
    Toggle,
}

/// Everything the user can change in one config.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub speed: usize,
    pub custom: Timing,
    /// Each press and gap is up to this many percent shorter or longer.
    pub random: u32,
    pub space_on: bool,
    pub space_mode: Mode,
    pub buttons: Vec<(Input, Mode)>,
    pub strafe_on: bool,
    /// The keys to hold to strafe forward, left, back and right.
    pub strafe_keys: [Input; 4],
    /// How far the mouse must go the other way before the strafe switches sides.
    pub strafe_filter: u32,
    /// Move the screen for the user too.
    pub strafe_auto: bool,
    pub strafe_angle: u32,
    pub strafe_swings: u32,
    pub strafe_natural: bool,
    /// How far the mouse goes to turn the screen a full circle, in pixels.
    pub full_turn: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            speed: NORMAL,
            custom: PRESETS[NORMAL].1,
            random: 20,
            space_on: true,
            space_mode: Mode::Hold,
            buttons: vec![(Input::Mouse(3), Mode::Hold)],
            strafe_on: true,
            strafe_keys: [126, 123, 125, 124].map(Input::Key), // the arrow keys
            strafe_filter: 2,
            strafe_auto: false,
            strafe_angle: 20,
            strafe_swings: 4,
            strafe_natural: true,
            full_turn: 3600, // Roblox with its sensitivity at 0.2
        }
    }
}

impl Settings {
    /// The press and gap times in use right now, before any randomness.
    pub fn timing(&self) -> Timing {
        PRESETS.get(self.speed).map_or(self.custom, |preset| preset.1)
    }

    /// How `input` hops, or `None` if it is not a hop button.
    fn mode(&self, input: Input) -> Option<Mode> {
        if input == SPACE {
            return self.space_on.then_some(self.space_mode);
        }
        self.buttons.iter().find(|button| button.0 == input).map(|button| button.1)
    }

    /// Which direction `input` strafes, if it is a strafe key.
    fn strafe_direction(&self, input: Input) -> Option<usize> {
        self.strafe_keys.iter().position(|&key| key == input)
    }
}

/// `ms` made up to `percent` shorter or longer. `roll` picks where, from -1 to 1.
pub fn vary(ms: u32, percent: u32, roll: f64) -> Duration {
    let change = f64::from(percent) / 100.0 * roll.clamp(-1.0, 1.0);
    Duration::from_secs_f64(f64::from(ms) / 1000.0 * (1.0 + change))
}

/// What to do with a key or button the user just used.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reply {
    /// Let the game have it.
    Pass,
    /// Hide it from the game.
    Hide,
    /// Hide it. It was a pick we were waiting for or it changed the lesson, so save.
    Picked,
}

/// What the next key or button the user presses will be used for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    /// A new hop button.
    HopButton,
    /// The strafe key for this direction.
    StrafeKey(usize),
    /// The key that starts and stops the lesson (0) or goes on to the next (1).
    LessonKey(usize),
}

/// Finding out how far the mouse goes in one full turn. The user does one by hand.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Measure {
    #[default]
    Off,
    /// Waiting for the user to hold the forward strafe key.
    Ready,
    /// Turning now, and this many pixels so far.
    Turning(i64),
}

/// A press we hid from the game that has not been let go yet.
struct Held {
    input: Input,
    hops: bool,
}

/// One tap to send.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tap {
    pub timing: Timing,
    pub random: u32,
}

#[derive(Default)]
pub struct State {
    pub configs: Configs,
    /// True once macOS lets us watch the keyboard.
    pub ready: bool,
    pub in_game: bool,
    /// Waiting for the user to press the key or button they want.
    pub picking: Option<Pick>,
    pub quit: bool,
    pub strafe: Strafer,
    pub measure: Measure,
    pub look: Look,
    pub lesson: Lesson,
    coach: Option<Coach>,
    flight: Flight,
    course: Course,
    /// We have Space down in the game right now.
    pub tapping: bool,
    /// What we last asked the overlay to show, and when.
    shown: Option<(Lit, Instant)>,
    /// The left and right mouse buttons that are down, for the overlay.
    clicks: [bool; 2],
    held: Vec<Held>,
    /// The user's finger is on Space, even if we don't use it to hop.
    space_down: bool,
    /// The last time the user hopped by hand, and if that is news for the coach.
    last_tap: Option<Instant>,
    new_tap: bool,
    /// All toggle buttons flip this one switch, so any of them can stop the hopping.
    toggled: bool,
    /// A press that has not had its first tap yet. It is a yes/no, not a count, so a
    /// very quick second press can never leave an extra hop behind.
    pending: bool,
}

impl State {
    /// True while the user wants to keep hopping.
    pub fn hopping(&self) -> bool {
        self.toggled || self.held.iter().any(|held| held.hops)
    }

    /// True while the user keeps jumping, with our taps or by holding Space in the game.
    fn jumping(&self) -> bool {
        self.space_down || self.hopping()
    }

    /// The user hops by hand now, and we leave Space alone.
    fn hops_by_hand(&self) -> bool {
        self.coach.as_ref().is_some_and(|coach| coach.by_hand)
    }

    /// True while the user is hopping, also between two taps by hand.
    fn in_the_air(&self, now: Instant) -> bool {
        const ONE_HOP: Duration = Duration::from_millis(1300);
        self.jumping() || self.last_tap.is_some_and(|last| now < last + ONE_HOP)
    }

    /// The next tap, if there should be one.
    fn take_tap(&mut self) -> Option<Tap> {
        let wanted = self.pending || self.hopping();
        self.pending = false;
        let settings = self.configs.settings();
        wanted.then(|| Tap { timing: settings.timing(), random: settings.random })
    }

    /// Lets go of everything.
    pub fn stop(&mut self) {
        self.held.clear();
        self.strafe.stop();
        self.toggled = false;
        self.pending = false;
        self.space_down = false;
        self.last_tap = None;
        self.clicks = [false; 2];
        self.course = Course::default();
        if self.measure != Measure::Off {
            self.measure = Measure::Ready;
        }
    }

    /// Works out the strafe keys for right now. Returns how far to move the mouse sideways.
    pub fn steer(&mut self, now: Instant, roll: fn() -> f64) -> i64 {
        let jumping = self.jumping();
        let settings = self.configs.settings();
        let rules = Rules {
            auto: settings.strafe_auto,
            style: Style {
                angle: settings.strafe_angle.into(),
                swings: settings.strafe_swings.into(),
                natural: settings.strafe_natural,
            },
            pixels_per_degree: f64::from(settings.full_turn) / 360.0,
            jumping,
        };
        let pixels = self.strafe.step(&rules, now, roll);
        if self.shows_overlay() {
            let (down, turned, turning) = (self.strafe.down(), self.strafe.stepped(), self.strafe.turning());
            let hopping = self.in_the_air(now);
            self.flight.step(turned, turning, down, hopping, f64::from(self.look.limit) / 100.0, now);
            self.course.step(turned, down, hopping, now);
            if let Some(coach) = &mut self.coach {
                let strict = self.look.mistakes;
                let tapped = std::mem::take(&mut self.new_tap);
                coach.follow(Doing { keys: down, hopping, tapped, right: turned, turning, strict }, now);
            }
        }
        if self.coach.as_ref().is_some_and(|coach| coach.is_over(self.in_game, now)) {
            self.coach = None;
        }
        pixels
    }

    /// True while we need to know about every mouse movement.
    pub fn wants_mouse(&self) -> bool {
        let shown = self.look.on && (self.look.mouse || self.shows_course()) && self.in_game;
        let moving = self.strafe.down().contains(&true) || self.jumping() || self.follows_course();
        self.strafe.wants_mouse()
            || matches!(self.measure, Measure::Turning(_))
            || (shown && moving)
            || (self.coach.is_some() && self.in_game)
    }

    /// When `steer` has to run again even if the user does nothing. `None` if it does not.
    fn next_steer(&self, now: Instant) -> Option<Instant> {
        let shows = self.coach.is_some()
            || (self.shows_overlay() && (self.flight.too_fast(now) || self.follows_course()));
        let frame = shows.then(|| now + Duration::from_millis(16));
        self.strafe.next_step(now).into_iter().chain(frame).min()
    }

    /// The user wants to see which way or how fast they move.
    fn shows_course(&self) -> bool {
        self.look.direction || self.look.speed
    }

    /// The user moves and wants to see it, so it changes even without a key or the mouse.
    fn follows_course(&self) -> bool {
        self.shows_course() && self.course.moving()
    }

    /// Shows the move from the beginning.
    pub fn show_move(&mut self, now: Instant) {
        self.coach = Some(Coach::new(&self.lesson, now));
        self.new_tap = false;
        if self.lesson.by_hand {
            // From now on Space belongs to the user.
            self.held.retain(|held| held.input != SPACE);
            self.toggled = false;
        }
    }

    pub fn stop_showing(&mut self) {
        self.coach = None;
    }

    pub fn is_showing(&self) -> bool {
        self.coach.is_some()
    }

    /// The steps of the move on the screen, or else of the one the user picked.
    pub fn steps(&self) -> Vec<Step> {
        self.coach.as_ref().map_or_else(|| self.lesson.steps(), |coach| coach.steps.clone())
    }

    /// True while the overlay should be on the screen in the game.
    pub fn shows_overlay(&self) -> bool {
        self.in_game && (self.look.on || self.coach.is_some())
    }

    /// True if the overlay has to draw again. Keys count at once. How far the mouse went only
    /// counts about 30 times a second; nobody sees more, and drawing costs power.
    pub fn has_news(&mut self, now: Instant) -> bool {
        const PAUSE: Duration = Duration::from_millis(33);
        // Bhop's own window shows the replay too.
        if !self.shows_overlay() && self.coach.is_none() {
            self.shown = None;
            return false;
        }
        let lit = self.lit(now);
        let news = self.shown.is_none_or(|(old, since)| lit.is_news(&old) || (lit != old && now >= since + PAUSE));
        if news {
            self.shown = Some((lit, now));
        }
        news
    }

    /// What the overlay has to show right now.
    pub fn lit(&self, now: Instant) -> Lit {
        Lit {
            keys: self.strafe.down(),
            space: self.tapping || (self.space_down && !self.owns(SPACE)),
            clicks: self.clicks,
            turn: self.strafe.turning(),
            swung: self.strafe.swung() as u32,
            room: self.flight.room().map(|room| room as i32),
            too_fast: self.flight.too_fast(now),
            course: self.course.angle().filter(|_| self.look.direction).map(|angle| angle.round() as i32),
            speed: self.look.speed.then(|| self.course.speed()),
            play: self.coach.as_ref().map(|coach| coach.moment(now)),
        }
    }

    /// We may have missed some keys going up or down, so look at which ones really are down.
    pub fn recheck(&mut self, is_down: impl Fn(Input) -> bool) {
        self.held.retain(|held| is_down(held.input));
        self.space_down &= is_down(SPACE);
        if matches!(self.measure, Measure::Turning(_)) {
            self.measure = Measure::Ready; // we missed a part, so start over
        }
        let keys = self.configs.settings().strafe_keys;
        for (direction, key) in keys.into_iter().enumerate() {
            if self.strafe.held[direction] && !is_down(key) {
                self.strafe.hold(direction, false);
            }
        }
        for (key, code) in GAME_KEYS.into_iter().enumerate() {
            self.strafe.real_key(key, self.in_game && is_down(Input::Key(code)));
        }
    }

    /// `repeat` is macOS re-sending a held key. `command` is the Cmd key being down.
    pub fn press(&mut self, input: Input, repeat: bool, command: bool) -> Reply {
        if let Some(pick) = self.picking
            && !repeat
            && !command
        {
            return self.pick(pick, input);
        }
        if self.owns(input) {
            return Reply::Hide;
        }
        self.space_down |= input == SPACE && self.in_game;
        if input == SPACE && self.in_game && !command && (self.hops_by_hand() || !self.configs.settings().space_on) {
            if !repeat {
                (self.last_tap, self.new_tap) = (Some(Instant::now()), true);
            }
            return Reply::Pass;
        }
        let Some(mode) = self.configs.settings().mode(input) else {
            return self.press_strafe(input, repeat, command);
        };
        // A held key re-sending itself must not flip a toggle.
        if !self.in_game || command || (repeat && mode == Mode::Toggle) {
            return Reply::Pass;
        }
        self.held.push(Held { input, hops: mode == Mode::Hold });
        if mode == Mode::Toggle {
            self.toggled = !self.toggled;
        }
        self.pending |= self.hopping();
        Reply::Hide
    }

    /// A press that is not a hop button.
    fn press_strafe(&mut self, input: Input, repeat: bool, command: bool) -> Reply {
        let settings = self.configs.settings();
        if !self.in_game || command {
            return Reply::Pass;
        }
        if self.measure == Measure::Ready && !repeat && input == settings.strafe_keys[0] {
            self.measure = Measure::Turning(0);
            self.held.push(Held { input, hops: false });
            return Reply::Hide;
        }
        if settings.strafe_on
            && let Some(direction) = settings.strafe_direction(input)
        {
            self.strafe.hold(direction, true);
            return Reply::Hide;
        }
        if self.lesson.on
            && !repeat
            && let Some(key) = self.lesson.keys.iter().position(|&key| key == input)
        {
            if key == 1 {
                self.lesson.next();
            }
            if key == 0 && self.is_showing() {
                self.stop_showing();
            } else {
                self.show_move(Instant::now());
            }
            self.held.push(Held { input, hops: false });
            return Reply::Picked;
        }
        if let Some(key) = game_key(input) {
            self.strafe.real_key(key, true);
        }
        Reply::Pass
    }

    /// The mouse moved sideways by `dx` pixels; left is negative.
    pub fn mouse_moved(&mut self, dx: i64, now: Instant) {
        if let Measure::Turning(so_far) = &mut self.measure {
            *so_far += dx;
            return;
        }
        let filter = self.configs.settings().strafe_filter;
        self.strafe.mouse_moved(dx, filter, now);
    }

    /// The left (0) or right (1) mouse button. We only look, the game always gets it.
    pub fn click(&mut self, button: usize, down: bool) {
        self.clicks[button] = down && self.in_game;
    }

    pub fn release(&mut self, input: Input) -> Reply {
        if input == SPACE {
            self.space_down = false;
        }
        if let Measure::Turning(turned) = self.measure
            && input == self.configs.settings().strafe_keys[0]
        {
            self.held.retain(|held| held.input != input);
            return self.measured(turned);
        }
        if let Some(direction) = self.held_direction(input) {
            self.strafe.hold(direction, false);
            return Reply::Hide;
        }
        if let Some(key) = game_key(input)
            && self.strafe.real_key(key, false)
        {
            return Reply::Hide;
        }
        let was_ours = self.owns(input);
        self.held.retain(|held| held.input != input);
        if was_ours { Reply::Hide } else { Reply::Pass }
    }

    /// The user finished their full turn. Does one too, so they can see if it is right.
    fn measured(&mut self, turned: i64) -> Reply {
        let pixels = u32::try_from(turned.unsigned_abs()).unwrap_or(u32::MAX);
        if pixels < FULL_TURNS.0 {
            self.measure = Measure::Ready; // that was no full turn
            return Reply::Hide;
        }
        self.measure = Measure::Off;
        self.configs.settings_mut().full_turn = pixels.min(FULL_TURNS.1);
        self.strafe.spin(if turned < 0 { 1.0 } else { -1.0 }, Instant::now());
        Reply::Picked
    }

    /// True while `input` is down and its press was hidden from the game.
    pub fn owns(&self, input: Input) -> bool {
        self.held.iter().any(|held| held.input == input) || self.held_direction(input).is_some()
    }

    fn held_direction(&self, input: Input) -> Option<usize> {
        self.configs.settings().strafe_direction(input).filter(|&at| self.strafe.held[at])
    }

    fn pick(&mut self, pick: Pick, input: Input) -> Reply {
        let settings = self.configs.settings_mut();
        if input != ESCAPE {
            let is_hop_button = input == SPACE || settings.buttons.iter().any(|b| b.0 == input);
            let strafes = settings.strafe_direction(input);
            let teaches = self.lesson.keys.iter().position(|&key| key == input);
            match pick {
                // One key can't do two jobs, so keep waiting for a different one.
                Pick::HopButton if input == SPACE || strafes.is_some() || teaches.is_some() => return Reply::Hide,
                Pick::StrafeKey(_) if is_hop_button || teaches.is_some() => return Reply::Hide,
                Pick::LessonKey(_) if is_hop_button || strafes.is_some() || game_key(input).is_some() => {
                    return Reply::Hide;
                }
                Pick::LessonKey(job) => {
                    if let Some(other) = teaches {
                        self.lesson.keys[other] = self.lesson.keys[job];
                    }
                    self.lesson.keys[job] = input;
                }
                Pick::HopButton => {
                    if !is_hop_button && settings.buttons.len() < MAX_BUTTONS {
                        settings.buttons.push((input, Mode::Hold));
                    }
                }
                Pick::StrafeKey(direction) => {
                    // If another direction has this key, the two trade places.
                    if let Some(other) = strafes {
                        settings.strafe_keys[other] = settings.strafe_keys[direction];
                    }
                    settings.strafe_keys[direction] = input;
                }
            }
            self.held.push(Held { input, hops: false }); // so letting go of it is hidden too
        }
        self.picking = None;
        Reply::Picked
    }
}

/// Which of W, A, S and D this is, if any.
fn game_key(input: Input) -> Option<usize> {
    GAME_KEYS.iter().position(|&key| input == Input::Key(key))
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
static WAKE: Condvar = Condvar::new();
static TURNING: Condvar = Condvar::new();

pub fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Changes the state, then wakes the hop loop if it has something to do.
pub fn update<T>(change: impl FnOnce(&mut State) -> T) -> T {
    let mut state = state();
    let result = change(&mut state);
    if state.pending || state.quit {
        WAKE.notify_one();
    }
    if state.next_steer(Instant::now()).is_some() {
        TURNING.notify_one();
    }
    result
}

/// Sleeps until a strafe needs us, then returns when to steer next.
pub fn wait_for_steer() -> Instant {
    let mut state = state();
    loop {
        if let Some(next) = state.next_steer(Instant::now()) {
            return next;
        }
        state = TURNING.wait(state).unwrap_or_else(PoisonError::into_inner);
    }
}

/// Sleeps until it is time for a tap. `None` means quit.
pub fn wait_for_tap() -> Option<Tap> {
    let mut state = state();
    loop {
        if state.quit {
            return None;
        }
        if let Some(tap) = state.take_tap() {
            return Some(tap);
        }
        state = WAKE.wait(state).unwrap_or_else(PoisonError::into_inner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUSE_4: Input = Input::Mouse(3);
    const MOUSE_5: Input = Input::Mouse(4);
    const E: Input = Input::Key(14);
    const F: Input = Input::Key(3);

    /// In the game, with Mouse 4 and Mouse 5 set to hold, and E and F set to toggle.
    fn in_game() -> State {
        let buttons = vec![
            (MOUSE_4, Mode::Hold),
            (MOUSE_5, Mode::Hold),
            (E, Mode::Toggle),
            (F, Mode::Toggle),
        ];
        let settings = Settings { buttons, ..Settings::default() };
        let mut state = State { in_game: true, ..State::default() };
        *state.configs.settings_mut() = settings;
        state
    }

    fn down(state: &mut State, input: Input) -> Reply {
        state.press(input, false, false)
    }

    /// The strafe key presses and releases that are due.
    fn keys(state: &mut State) -> Vec<(u16, bool)> {
        assert_eq!(state.steer(Instant::now(), || 0.0), 0);
        state.strafe.changes()
    }

    fn click(state: &mut State, input: Input) {
        assert_eq!(down(state, input), Reply::Hide);
        assert_eq!(state.release(input), Reply::Hide);
    }

    #[test]
    fn holding_hops_until_let_go() {
        for input in [SPACE, MOUSE_4] {
            let mut s = in_game();
            assert_eq!(down(&mut s, input), Reply::Hide);
            assert!(s.take_tap().is_some() && s.owns(input));
            assert_eq!(s.press(input, true, false), Reply::Hide);
            assert!(s.take_tap().is_some());
            assert_eq!(s.release(input), Reply::Hide);
            assert!(s.take_tap().is_none() && !s.owns(input));
        }
    }

    #[test]
    fn quick_press_still_gets_one_tap() {
        let mut s = in_game();
        click(&mut s, SPACE);
        assert!(s.take_tap().is_some());
        assert!(s.take_tap().is_none());
    }

    #[test]
    fn quick_second_press_leaves_no_extra_hop() {
        let mut s = in_game();
        down(&mut s, SPACE);
        assert!(s.take_tap().is_some());
        // Let go and press again before the loop looks.
        s.release(SPACE);
        down(&mut s, SPACE);
        assert!(s.take_tap().is_some());
        s.release(SPACE);
        assert!(s.take_tap().is_none());
    }

    #[test]
    fn two_held_buttons_hop_until_both_are_up() {
        let mut s = in_game();
        down(&mut s, MOUSE_4);
        down(&mut s, MOUSE_5);
        s.release(MOUSE_4);
        assert!(s.hopping());
        s.release(MOUSE_5);
        assert!(!s.hopping());
    }

    #[test]
    fn toggle_starts_and_stops() {
        let mut s = in_game();
        assert_eq!(down(&mut s, E), Reply::Hide);
        // Holding the key must not flip it back and forth.
        assert_eq!(s.press(E, true, false), Reply::Hide);
        s.release(E);
        assert!(s.hopping());
        click(&mut s, E);
        assert!(!s.hopping());
    }

    #[test]
    fn any_toggle_button_can_stop_it() {
        let mut s = in_game();
        click(&mut s, E);
        assert!(s.hopping());
        click(&mut s, F);
        assert!(!s.hopping());
    }

    #[test]
    fn hold_buttons_do_not_stop_a_toggle() {
        let mut s = in_game();
        click(&mut s, E);
        click(&mut s, MOUSE_4);
        click(&mut s, SPACE);
        assert!(s.hopping());
    }

    #[test]
    fn space_can_toggle_or_be_off() {
        let mut s = in_game();
        s.configs.settings_mut().space_mode = Mode::Toggle;
        click(&mut s, SPACE);
        assert!(s.hopping());
        click(&mut s, SPACE);
        assert!(!s.hopping());

        s.stop();
        s.configs.settings_mut().space_on = false;
        assert_eq!(down(&mut s, SPACE), Reply::Pass);
        assert_eq!(s.release(SPACE), Reply::Pass);
        assert!(s.take_tap().is_none());
        assert_eq!(down(&mut s, MOUSE_4), Reply::Hide, "other buttons still work");
    }

    #[test]
    fn does_nothing_outside_the_game_or_with_command() {
        let mut outside = State { in_game: false, ..in_game() };
        for input in [SPACE, MOUSE_4, E] {
            assert_eq!(down(&mut outside, input), Reply::Pass);
            assert_eq!(outside.release(input), Reply::Pass);
            assert_eq!(in_game().press(input, false, true), Reply::Pass);
        }
        assert!(outside.take_tap().is_none());
        assert_eq!(down(&mut in_game(), Input::Key(13)), Reply::Pass, "W is not a hop button");
    }

    #[test]
    fn stop_lets_go_of_everything() {
        let mut s = in_game();
        down(&mut s, E);
        down(&mut s, SPACE);
        s.stop();
        assert!(s.take_tap().is_none());
    }

    #[test]
    fn adding_buttons() {
        let mut s = State { in_game: true, picking: Some(Pick::HopButton), ..State::default() };
        assert_eq!(down(&mut s, SPACE), Reply::Hide); // already in the list, keeps waiting
        assert!(s.picking.is_some());
        assert_eq!(down(&mut s, E), Reply::Picked);
        assert_eq!(s.configs.settings().buttons, [(MOUSE_4, Mode::Hold), (E, Mode::Hold)]);
        assert!(!s.hopping(), "adding must not start hopping");
        assert_eq!(s.release(E), Reply::Hide);

        for input in [ESCAPE, E] {
            s.picking = Some(Pick::HopButton);
            assert_eq!(down(&mut s, input), Reply::Picked);
            s.release(input);
            assert_eq!(s.configs.settings().buttons.len(), 2, "Esc and repeats add nothing");
        }
        for code in 100..120 {
            s.picking = Some(Pick::HopButton);
            down(&mut s, Input::Key(code));
        }
        assert_eq!(s.configs.settings().buttons.len(), MAX_BUTTONS);
    }

    const UP: Input = Input::Key(126);
    const LEFT: Input = Input::Key(123);
    const A: Input = Input::Key(0);

    #[test]
    fn arrow_keys_strafe_only_in_the_game() {
        let mut s = in_game();
        assert_eq!(down(&mut s, UP), Reply::Hide);
        assert_eq!(keys(&mut s), [(13, true)]);
        s.mouse_moved(-9, Instant::now());
        assert_eq!(keys(&mut s), [(13, false), (0, true)]);
        assert!(!s.hopping() && s.take_tap().is_none(), "strafing alone does not hop");
        assert_eq!(s.press(UP, true, false), Reply::Hide);
        assert_eq!(s.release(UP), Reply::Hide);
        assert_eq!(keys(&mut s), [(0, false)]);

        s.configs.settings_mut().strafe_on = false;
        assert_eq!(down(&mut s, UP), Reply::Pass);
        let mut outside = State { in_game: false, ..in_game() };
        assert_eq!(down(&mut outside, UP), Reply::Pass);
        assert_eq!(in_game().press(UP, false, true), Reply::Pass, "Cmd+Up is not for us");
        assert!(keys(&mut s).is_empty() && keys(&mut outside).is_empty());
    }

    #[test]
    fn hopping_and_strafing_together() {
        let mut s = in_game();
        down(&mut s, SPACE);
        down(&mut s, UP);
        s.mouse_moved(9, Instant::now());
        assert!(s.hopping());
        assert_eq!(keys(&mut s), [(2, true)]);
        s.stop();
        assert!(!s.hopping());
        assert_eq!(keys(&mut s), [(2, false)]);
    }

    #[test]
    fn real_a_is_not_cut_short() {
        let mut s = in_game();
        assert_eq!(down(&mut s, A), Reply::Pass);
        down(&mut s, UP);
        s.mouse_moved(-9, Instant::now());
        keys(&mut s);
        assert_eq!(s.release(A), Reply::Hide, "the strafe still needs A");
        s.release(UP);
        assert_eq!(keys(&mut s), [(0, false)]);
    }

    #[test]
    fn after_a_freeze_only_real_holds_go_on() {
        let mut s = in_game();
        for input in [SPACE, MOUSE_4, UP, LEFT] {
            down(&mut s, input);
        }
        keys(&mut s);
        s.recheck(|input| input == SPACE || input == UP || input == A);
        assert!(s.lit(Instant::now()).keys[1], "the real A went down while we were frozen");
        assert!(s.hopping() && s.owns(SPACE) && !s.owns(MOUSE_4));
        assert_eq!(s.strafe.held, [true, false, false, false], "still forward, no longer left");
        s.recheck(|_| false);
        keys(&mut s);
        assert!(!s.hopping() && s.strafe.held == [false; 4]);

        click(&mut s, E);
        s.recheck(|_| false);
        assert!(s.hopping(), "a toggle stays on by itself");
    }

    fn click_lesson(state: &mut State, key: Input) {
        assert_eq!(down(state, key), Reply::Picked);
        assert_eq!(state.release(key), Reply::Hide);
    }

    #[test]
    fn one_key_shows_the_move_and_the_other_the_next() {
        let (show, next) = (Input::Key(33), Input::Key(30));
        let mut s = in_game();
        s.look.on = false;
        assert!(!s.shows_overlay());
        assert_eq!(down(&mut s, show), Reply::Picked);
        assert!(s.is_showing() && s.shows_overlay() && s.wants_mouse());
        assert_eq!(s.press(show, true, false), Reply::Hide, "holding it does not start over");
        assert_eq!(s.release(show), Reply::Hide);
        assert_eq!((s.lesson.page, s.steps().len()), (0, 4));
        assert_eq!(down(&mut s, next), Reply::Picked);
        assert_eq!(s.lesson.page, 1);
        s.release(next);
        s.steer(Instant::now() + Duration::from_secs(60), || 0.0);
        assert!(s.is_showing(), "now it is the user's turn");
        s.steer(Instant::now() + Duration::from_secs(80), || 0.0);
        assert!(!s.is_showing() && !s.shows_overlay(), "but they don't want to");
        for shows in [true, false] {
            click_lesson(&mut s, show);
            assert_eq!(s.is_showing(), shows, "the same key stops it");
        }

        s.lesson.on = false;
        assert_eq!(down(&mut s, show), Reply::Pass, "off means the game gets the key");
    }

    #[test]
    fn clicks_show_up_only_in_the_game() {
        let (mut s, now) = (in_game(), Instant::now());
        s.click(0, true);
        s.click(1, true);
        s.click(0, false);
        assert_eq!(s.lit(now).clicks, [false, true]);
        s.stop();
        s.in_game = false;
        s.click(0, true);
        assert_eq!(s.lit(now).clicks, [false; 2]);
    }

    #[test]
    fn the_speed_goes_back_to_zero_by_itself_and_then_we_sleep() {
        let mut s = in_game();
        let mut now = Instant::now();
        let mut wait = |s: &mut State, ms: u32| {
            for _ in 0..ms / 16 {
                now += Duration::from_millis(16);
                s.steer(now, || 0.0);
            }
            (s.lit(now), s.next_steer(now).is_some(), s.wants_mouse())
        };
        assert_eq!(wait(&mut s, 100), (Lit { speed: Some(0), ..Lit::default() }, false, false));
        s.press(Input::Key(GAME_KEYS[0]), false, false);
        let (lit, ..) = wait(&mut s, 1000);
        assert_eq!((lit.course, lit.speed), (Some(0), Some(100)), "running forward");
        s.release(Input::Key(GAME_KEYS[0]));
        assert!(wait(&mut s, 32).1, "still sliding, and nothing else would wake us");
        assert_eq!(wait(&mut s, 1500), (Lit { speed: Some(0), ..Lit::default() }, false, false));

        (s.look.direction, s.look.speed) = (false, false);
        s.press(Input::Key(GAME_KEYS[0]), false, false);
        let (lit, awake, _) = wait(&mut s, 1000);
        assert_eq!((lit.course, lit.speed, awake), (None, None, false), "off costs nothing");
    }

    #[test]
    fn hopping_by_hand_in_a_lesson() {
        let mut s = in_game();
        s.lesson.by_hand = true;
        assert_eq!(down(&mut s, SPACE), Reply::Hide, "without a lesson we hop as always");
        assert!(s.hopping());
        click_lesson(&mut s, Input::Key(33));
        assert!(!s.hopping(), "the lesson takes over");
        assert_eq!(s.release(SPACE), Reply::Pass);
        let now = Instant::now();
        assert_eq!(down(&mut s, SPACE), Reply::Pass, "the game gets every tap");
        s.take_tap(); // the one from before the lesson
        assert_eq!((s.release(SPACE), s.take_tap()), (Reply::Pass, None));
        assert!(s.in_the_air(now + Duration::from_millis(1200)) && !s.in_the_air(now + Duration::from_secs(5)));
        click_lesson(&mut s, Input::Key(33));
        assert_eq!(down(&mut s, SPACE), Reply::Hide, "and back to normal");
    }

    #[test]
    fn picking_lesson_keys() {
        let mut s = State { in_game: true, picking: Some(Pick::LessonKey(0)), ..State::default() };
        for taken in [SPACE, MOUSE_4, UP, A] {
            assert_eq!(down(&mut s, taken), Reply::Hide);
            assert!(s.picking.is_some());
        }
        assert_eq!(down(&mut s, E), Reply::Picked);
        assert!(!s.is_showing(), "picking must not start it");
        s.release(E);
        s.picking = Some(Pick::LessonKey(1));
        down(&mut s, E);
        assert_eq!(s.lesson.keys, [Input::Key(30), E], "they trade places");
        s.picking = Some(Pick::HopButton);
        assert_eq!(down(&mut s, E), Reply::Hide);
        assert!(s.picking.is_some(), "a lesson key can't hop too");
    }

    #[test]
    fn measuring_a_full_turn() {
        let mut s = State { measure: Measure::Ready, ..in_game() };
        for pixels in [-50, -1200] {
            assert_eq!(down(&mut s, UP), Reply::Hide);
            assert!(s.wants_mouse() && s.owns(UP));
            s.mouse_moved(pixels, Instant::now());
            s.mouse_moved(-1, Instant::now());
            assert!(keys(&mut s).is_empty(), "the game sees nothing of this");
            let done = s.release(UP) == Reply::Picked;
            assert_eq!(done, pixels == -1200, "a tiny move is no full turn, so it waits for another");
        }
        assert_eq!((s.configs.settings().full_turn, s.measure), (1201, Measure::Off));
        assert!(s.strafe.next_step(Instant::now()).is_some(), "now it does one too");
        assert!(!s.owns(UP));
    }

    #[test]
    fn swings_the_screen_with_any_way_to_jump() {
        let swings = |jump: Option<Input>, space_on: bool| {
            let mut s = in_game();
            (s.configs.settings_mut().strafe_auto, s.configs.settings_mut().space_on) = (true, space_on);
            if let Some(jump) = jump {
                down(&mut s, jump);
            }
            down(&mut s, UP);
            let later = Instant::now() + Duration::from_secs(1);
            s.steer(Instant::now(), || 1.0);
            (0..50).map(|n| s.steer(later + Duration::from_millis(n * 4), || 1.0).abs()).sum::<i64>() > 0
        };
        assert!(swings(Some(SPACE), true) && swings(Some(MOUSE_4), true) && swings(Some(E), true));
        assert!(swings(Some(SPACE), false), "the game may hop by itself while Space is down");
        assert!(!swings(None, true), "not while walking");
    }

    #[test]
    fn picking_strafe_keys() {
        let mut s = State { in_game: true, picking: Some(Pick::StrafeKey(0)), ..State::default() };
        for taken in [SPACE, MOUSE_4] {
            assert_eq!(down(&mut s, taken), Reply::Hide);
            assert!(s.picking.is_some(), "a hop button can't be a strafe key too");
        }
        assert_eq!(down(&mut s, E), Reply::Picked);
        assert_eq!(s.release(E), Reply::Hide);
        assert_eq!(s.configs.settings().strafe_keys[0], E);
        assert!(keys(&mut s).is_empty(), "picking must not start strafing");

        s.picking = Some(Pick::StrafeKey(0));
        assert_eq!(down(&mut s, LEFT), Reply::Picked);
        assert_eq!(s.configs.settings().strafe_keys[..2], [LEFT, E], "they trade places");

        s.picking = Some(Pick::HopButton);
        assert_eq!(down(&mut s, E), Reply::Hide, "a strafe key can't be a hop button too");
        assert!(s.picking.is_some());
    }

    #[test]
    fn presets_and_custom_timing() {
        let mut settings =
            Settings { custom: Timing { down: 33, up: 44 }, ..Settings::default() };
        assert_eq!(settings.timing(), Timing { down: 25, up: 25 });
        settings.speed = CUSTOM;
        assert_eq!(settings.timing(), Timing { down: 33, up: 44 });
    }

    #[test]
    fn random_stays_inside_its_limits() {
        assert_eq!(vary(20, 50, -1.0), Duration::from_millis(10));
        assert_eq!(vary(20, 50, 0.0), Duration::from_millis(20));
        assert_eq!(vary(20, 50, 1.0), Duration::from_millis(30));
        assert_eq!(vary(20, 0, 1.0), Duration::from_millis(20), "0% is perfectly steady");
    }
}
