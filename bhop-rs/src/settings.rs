//! Remembers the configs between runs, in the normal macOS preferences store.

use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSString, NSUserDefaults, ns_string};

use crate::configs::{Config, Configs};
use crate::hop::{
    ANGLES, CUSTOM, FULL_TURNS, Input, MAX_BUTTONS, MAX_FILTER, MAX_MS, MAX_RANDOM, MIN_MS, Mode, STOP_TIMES,
    SWINGS, Settings,
};
use crate::learn::{LEVELS, Lesson, Level, PAGES, SHOOTING, SPEEDS, WAYS};
use crate::look::{LIMITS, Look, SHOT_TIMES, SIZES, SOLID};

/// Reads the saved configs. Anything missing or broken falls back to the default.
pub fn load() -> Configs {
    let store = NSUserDefaults::standardUserDefaults();
    let texts = |key: &NSString| -> Vec<String> {
        let array = store.stringArrayForKey(key);
        array.iter().flat_map(|array| array.iter()).map(|text| text.to_string()).collect()
    };
    // Before 0.12 all configs shared one look and one lesson. Then each gets a copy of those.
    let (looks, lessons) = (texts(ns_string!("looks")), texts(ns_string!("lessons")));
    let (old_look, old_lesson) = (load_text(ns_string!("overlay")), load_text(ns_string!("lesson")));
    let names = texts(ns_string!("configNames"));
    let list = names
        .into_iter()
        .zip(texts(ns_string!("configs")))
        .enumerate()
        .map(|(at, (name, text))| {
            let look = read_look(looks.get(at).unwrap_or(&old_look));
            let lesson = read_lesson(lessons.get(at).unwrap_or(&old_lesson));
            Config { name, settings: Settings { look, lesson, ..read(&text) } }
        })
        .collect();
    let current = store.integerForKey(ns_string!("currentConfig"));
    Configs::new(list, usize::try_from(current).unwrap_or(0))
}

pub fn save(configs: &Configs) {
    let store = NSUserDefaults::standardUserDefaults();
    let array = |text: fn(&Config) -> String| -> Retained<NSArray<NSString>> {
        let texts: Vec<_> =
            configs.list().iter().map(|config| NSString::from_str(&text(config))).collect();
        NSArray::from_retained_slice(&texts)
    };
    let names = array(|config| config.name.clone());
    let texts = array(|config| write(&config.settings));
    let looks = array(|config| write_look(&config.settings.look));
    let lessons = array(|config| write_lesson(&config.settings.lesson));
    // SAFETY: an array of strings is an allowed preference value.
    unsafe {
        store.setObject_forKey(Some(&names), ns_string!("configNames"));
        store.setObject_forKey(Some(&texts), ns_string!("configs"));
        store.setObject_forKey(Some(&looks), ns_string!("looks"));
        store.setObject_forKey(Some(&lessons), ns_string!("lessons"));
    }
    store.setInteger_forKey(configs.current() as isize, ns_string!("currentConfig"));
}

/// One line of text, empty if it was never saved.
fn load_text(key: &NSString) -> String {
    NSUserDefaults::standardUserDefaults().stringForKey(key).map_or(String::new(), |text| text.to_string())
}

/// The first line of a config file.
const FILE: &str = "Bhop config";
/// Nobody needs a bigger one, so it is something else.
pub const BIGGEST_FILE: u64 = 64 * 1024;

/// A config as text for a file: one line for each part.
pub fn to_file(config: &Config) -> String {
    let Config { name, settings } = config;
    let (hop, look, learn) = (write(settings), write_look(&settings.look), write_lesson(&settings.lesson));
    format!("{FILE}\nname {name}\nhop {hop}\nlook {look}\nlearn {learn}\n")
}

/// `None` if this is not a config file. Skips anything in it that makes no sense.
pub fn from_file(text: &str) -> Option<Config> {
    let mut lines = text.lines().map(str::trim);
    if lines.next() != Some(FILE) {
        return None;
    }
    let mut config = Config { name: String::new(), settings: Settings::default() };
    for line in lines {
        let (part, rest) = line.split_once(' ').unwrap_or((line, ""));
        let Settings { look, lesson, .. } = config.settings.clone();
        match part {
            "name" => config.name = rest.chars().filter(|letter| !letter.is_control()).collect(),
            "hop" => config.settings = Settings { look, lesson, ..read(rest) },
            "look" => config.settings.look = read_look(rest),
            "learn" => config.settings.lesson = read_lesson(rest),
            _ => {}
        }
    }
    Some(config)
}

fn switch(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Like "key 13" or "mouse 3".
fn write_input(input: Input) -> String {
    match input {
        Input::Key(code) => format!("key {code}"),
        Input::Mouse(button) => format!("mouse {button}"),
    }
}

fn read_input(words: &[&str]) -> Option<Input> {
    let number = words.get(1)?.parse().ok()?;
    match words[0] {
        "key" => Some(Input::Key(number)),
        "mouse" => Some(Input::Mouse(number)),
        _ => None,
    }
}

/// Like "keys on, level 0, manual off, page 0, shot 0, from 0, to 2, speed 25, show key 33, next key 30".
fn write_lesson(lesson: &Lesson) -> String {
    let Lesson { on, level, by_hand, page, shot, from, to, speed, keys: [show, next] } = lesson;
    let (on, level, by_hand) = (switch(*on), *level as u8, switch(*by_hand));
    let (show, next) = (write_input(*show), write_input(*next));
    format!(
        "keys {on}, level {level}, manual {by_hand}, page {page}, shot {shot}, from {from}, to {to}, \
         speed {speed}, show {show}, next {next}"
    )
}

/// Skips anything that makes no sense.
fn read_lesson(text: &str) -> Lesson {
    let mut lesson = Lesson::default();
    for part in text.split(',') {
        let words: Vec<&str> = part.split_whitespace().collect();
        let [name, value @ ..] = words.as_slice() else { continue };
        let number = value.first().and_then(|value| value.parse::<u32>().ok());
        let way = number.map(|number| (number as usize).min(WAYS.len() - 1));
        match *name {
            "keys" => lesson.on = *value == ["on"],
            // Before 0.10 there were only two.
            "advanced" if *value == ["on"] => lesson.level = Level::Advanced,
            "level" => lesson.level = number.and_then(|at| LEVELS.get(at as usize)).copied().unwrap_or(lesson.level),
            "manual" => lesson.by_hand = *value == ["on"],
            "page" => lesson.page = number.map_or(0, |page| (page as usize).min(PAGES.len() - 1)),
            "shot" => lesson.shot = number.map_or(0, |page| (page as usize).min(SHOOTING.len() - 1)),
            "from" => lesson.from = way.unwrap_or(lesson.from),
            "to" => lesson.to = way.unwrap_or(lesson.to),
            "speed" => lesson.speed = number.map_or(lesson.speed, |speed| speed.clamp(SPEEDS.0, SPEEDS.1)),
            "show" => lesson.keys[0] = read_input(value).unwrap_or(lesson.keys[0]),
            "next" => lesson.keys[1] = read_input(value).unwrap_or(lesson.keys[1]),
            _ => {}
        }
    }
    lesson
}

/// Like "show on, size 48, solid 90, color FFFFFF, space on, mouse on, direction on, speed on,
/// limit 100, mistakes on, red FF3B30, words on, ring on, tips on, good FFFFFF, stay 1500,
/// place 700 200".
fn write_look(look: &Look) -> String {
    let Look { on, size, solid, color, space, mouse, direction, speed, limit, mistakes, mistake_color, place, .. } = look;
    let Look { shot_words, shot_ring, shot_tips, shot_color, shot_time, .. } = look;
    let (on, space, mouse, mistakes) = (switch(*on), switch(*space), switch(*mouse), switch(*mistakes));
    let (direction, speed) = (switch(*direction), switch(*speed));
    let mut text = format!(
        "show {on}, size {size}, solid {solid}, color {color:06X}, space {space}, mouse {mouse}, \
         direction {direction}, speed {speed}, limit {limit}, mistakes {mistakes}, red {mistake_color:06X}"
    );
    let (words, ring, tips) = (switch(*shot_words), switch(*shot_ring), switch(*shot_tips));
    text += &format!(", words {words}, ring {ring}, tips {tips}, good {shot_color:06X}, stay {shot_time}");
    if let Some((x, y)) = place {
        text += &format!(", place {x} {y}");
    }
    text
}

/// Skips anything that makes no sense.
fn read_look(text: &str) -> Look {
    let mut look = Look::default();
    for part in text.split(',') {
        let words: Vec<&str> = part.split_whitespace().collect();
        let number = |at: usize, (least, most): (u32, u32)| {
            words.get(at).and_then(|word| word.parse::<u32>().ok()).map(|number| number.clamp(least, most))
        };
        let color = || {
            let color = words.get(1).and_then(|word| u32::from_str_radix(word, 16).ok());
            color.filter(|&color| color <= 0xFF_FFFF)
        };
        let on = words.get(1) == Some(&"on");
        match words.first().copied().unwrap_or_default() {
            "show" => look.on = on,
            "space" => look.space = on,
            "mouse" => look.mouse = on,
            "direction" => look.direction = on,
            "speed" => look.speed = on,
            "size" => look.size = number(1, SIZES).unwrap_or(look.size),
            "limit" => look.limit = number(1, LIMITS).unwrap_or(look.limit),
            "solid" => look.solid = number(1, SOLID).unwrap_or(look.solid),
            "mistakes" => look.mistakes = on,
            "words" => look.shot_words = on,
            "ring" => look.shot_ring = on,
            "tips" => look.shot_tips = on,
            "good" => look.shot_color = color().unwrap_or(look.shot_color),
            "stay" => look.shot_time = number(1, SHOT_TIMES).unwrap_or(look.shot_time),
            "color" => look.color = color().unwrap_or(look.color),
            "red" => look.mistake_color = color().unwrap_or(look.mistake_color),
            "place" => {
                let spot = |at: usize| words.get(at).and_then(|word| word.parse::<i32>().ok());
                look.place = spot(1).zip(spot(2));
            }
            _ => {}
        }
    }
    look
}

/// The words for the strafe keys, in the usual order.
const DIRECTIONS: [&str; 4] = ["forward", "left", "back", "right"];

/// Like "speed 1, press 25, gap 25, random 20, space on hold, mouse 3 hold, key 14 toggle,
/// strafe on, filter 2, auto off, angle 20, swings 4, natural on, turn 3600, shots off, stopper off,
/// clicker off, stop 120, forward key 126, ...".
fn write(settings: &Settings) -> String {
    let word = |mode| if mode == Mode::Toggle { "toggle" } else { "hold" };
    let mut parts = vec![
        format!("speed {}", settings.speed),
        format!("press {}", settings.custom.down),
        format!("gap {}", settings.custom.up),
        format!("random {}", settings.random),
        format!("space {} {}", switch(settings.space_on), word(settings.space_mode)),
    ];
    let buttons = settings.buttons.iter();
    parts.extend(buttons.map(|&(input, mode)| format!("{} {}", write_input(input), word(mode))));
    parts.push(format!("strafe {}", switch(settings.strafe_on)));
    parts.push(format!("filter {}", settings.strafe_filter));
    parts.push(format!("auto {}", switch(settings.strafe_auto)));
    parts.push(format!("angle {}", settings.strafe_angle));
    parts.push(format!("swings {}", settings.strafe_swings));
    parts.push(format!("natural {}", switch(settings.strafe_natural)));
    parts.push(format!("turn {}", settings.full_turn));
    parts.push(format!("shots {}", switch(settings.shots_on)));
    parts.push(format!("stopper {}", switch(settings.stop_on)));
    parts.push(format!("clicker {}", switch(settings.click_on)));
    parts.push(format!("stop {}", settings.stop_time));
    let keys = DIRECTIONS.iter().zip(settings.strafe_keys);
    parts.extend(keys.map(|(direction, input)| format!("{direction} {}", write_input(input))));
    parts.join(", ")
}

/// Skips anything that makes no sense.
fn read(text: &str) -> Settings {
    let mut settings = Settings { buttons: Vec::new(), ..Settings::default() };
    for part in text.split(',') {
        let words: Vec<&str> = part.split_whitespace().collect();
        let [name, value, rest @ ..] = words.as_slice() else { continue };
        let mode = if rest == ["toggle"] { Mode::Toggle } else { Mode::Hold };
        if *name == "space" {
            settings.space_on = *value == "on";
            settings.space_mode = mode;
            continue;
        }
        let switch = match *name {
            "strafe" => Some(&mut settings.strafe_on),
            "auto" => Some(&mut settings.strafe_auto),
            "natural" => Some(&mut settings.strafe_natural),
            "shots" => Some(&mut settings.shots_on),
            "stopper" => Some(&mut settings.stop_on),
            "clicker" => Some(&mut settings.click_on),
            _ => None,
        };
        if let Some(switch) = switch {
            *switch = *value == "on";
            continue;
        }
        if let Some(direction) = DIRECTIONS.iter().position(|direction| direction == name) {
            settings.strafe_keys[direction] = read_input(&words[1..]).unwrap_or(settings.strafe_keys[direction]);
            continue;
        }
        let Ok(number) = value.parse::<u16>() else { continue };
        let ms = u32::from(number).clamp(MIN_MS, MAX_MS);
        match *name {
            "speed" => settings.speed = CUSTOM.min(number.into()),
            "press" => settings.custom.down = ms,
            "gap" => settings.custom.up = ms,
            "random" => settings.random = MAX_RANDOM.min(number.into()),
            "filter" => settings.strafe_filter = u32::from(number).clamp(1, MAX_FILTER),
            "angle" => settings.strafe_angle = u32::from(number).clamp(ANGLES.0, ANGLES.1),
            "swings" => settings.strafe_swings = u32::from(number).clamp(SWINGS.0, SWINGS.1),
            "turn" => settings.full_turn = u32::from(number).clamp(FULL_TURNS.0, FULL_TURNS.1),
            "stop" => settings.stop_time = u32::from(number).clamp(STOP_TIMES.0, STOP_TIMES.1),
            "key" => settings.buttons.push((Input::Key(number), mode)),
            "mouse" => settings.buttons.push((Input::Mouse(number), mode)),
            _ => {}
        }
    }
    settings.buttons.truncate(MAX_BUTTONS);
    settings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hop::Timing;

    #[test]
    fn settings_survive_saving() {
        let changed = Settings {
            speed: CUSTOM,
            custom: Timing { down: 33, up: 44 },
            random: 7,
            space_on: false,
            space_mode: Mode::Toggle,
            buttons: vec![(Input::Mouse(3), Mode::Hold), (Input::Key(14), Mode::Toggle)],
            strafe_on: false,
            strafe_keys: [Input::Key(13), Input::Mouse(4), Input::Key(1), Input::Key(2)],
            strafe_filter: 9,
            strafe_auto: true,
            strafe_angle: 33,
            strafe_swings: 7,
            strafe_natural: false,
            full_turn: 1234,
            shots_on: true,
            stop_on: true,
            click_on: true,
            stop_time: 88,
            ..Settings::default()
        };
        let no_buttons = Settings { buttons: Vec::new(), ..Settings::default() };
        for settings in [Settings::default(), changed, no_buttons] {
            assert_eq!(read(&write(&settings)), settings);
        }
    }

    #[test]
    fn a_whole_config_survives_a_file() {
        let look = Look { size: 61, place: Some((-5, 9)), shot_time: 900, ..Look::default() };
        let lesson = Lesson { level: Level::Shooting, shot: 2, keys: [Input::Mouse(4), Input::Key(5)], ..Lesson::default() };
        let settings = Settings { random: 7, stop_on: true, full_turn: 5001, look, lesson, ..Settings::default() };
        let config = Config { name: "Größe, 100% name on".to_owned(), settings };
        let text = to_file(&config);
        assert_eq!(from_file(&text), Some(config.clone()), "{text}");
        assert_eq!(from_file(&text.replace('\n', "\r\n")), Some(config), "from another computer");
        for other in ["", "hello", "{\"name\": 1}", "Bhop"] {
            assert_eq!(from_file(other), None, "{other}");
        }
        let broken = from_file("Bhop config\nlook size 9999\n\nhop\nname\nfly high\nhop random 9999, mouse x").unwrap();
        assert_eq!((broken.settings.look.size, broken.settings.random, broken.name.as_str()), (SIZES.1, MAX_RANDOM, ""));
    }

    #[test]
    fn the_look_survives_saving() {
        let changed = Look {
            on: false,
            size: 70,
            solid: 35,
            color: 0xFF,
            space: false,
            mouse: false,
            direction: false,
            speed: false,
            limit: 140,
            mistakes: false,
            mistake_color: 0x12_3456,
            shot_words: false,
            shot_ring: false,
            shot_tips: false,
            shot_color: 0xAB_CDEF,
            shot_time: 700,
            place: Some((-900, 40)),
        };
        for look in [Look::default(), changed] {
            assert_eq!(read_look(&write_look(&look)), look);
        }
        let broken = read_look("size 9999, solid, color pink, place 4, mouse, , 7");
        assert_eq!(broken, Look { size: SIZES.1, mouse: false, ..Look::default() });
    }

    #[test]
    fn the_lesson_survives_saving() {
        for lesson in [Lesson::default(), Lesson {
            on: false,
            level: Level::Shooting,
            by_hand: true,
            page: 3,
            shot: 2,
            from: 7,
            to: 2,
            speed: 60,
            keys: [Input::Mouse(4), Input::Key(5)],
        }] {
            assert_eq!(read_lesson(&write_lesson(&lesson)), lesson);
        }
        assert_eq!(read_lesson("keys on, advanced on, manual off").level, Level::Advanced, "from an older Bhop");
        assert_eq!(read_lesson("keys on, advanced off, level 7, shot 40").shot, SHOOTING.len() - 1);
        let broken = read_lesson("keys, page 77, from 99, to x, turn 1, speed 1, show pedal 3, next key, , 5");
        assert_eq!(broken, Lesson { on: false, page: PAGES.len() - 1, from: 7, speed: SPEEDS.0, ..Lesson::default() });
    }

    #[test]
    fn broken_text_is_safe() {
        let settings = read("speed 99, press 0, gap 9999, random 400, pedal 1 hold, mouse x, , key 3 hold, forward, left key, back pedal 3, angle 0, swings 99, turn 5");
        assert_eq!(settings.speed, CUSTOM);
        assert_eq!(settings.custom, Timing { down: MIN_MS, up: MAX_MS });
        assert_eq!(settings.random, MAX_RANDOM);
        assert_eq!(settings.buttons, [(Input::Key(3), Mode::Hold)]);
        assert_eq!(settings.strafe_keys, Settings::default().strafe_keys);
        assert_eq!((settings.strafe_angle, settings.strafe_swings, settings.full_turn), (5, 8, 200));
    }
}
