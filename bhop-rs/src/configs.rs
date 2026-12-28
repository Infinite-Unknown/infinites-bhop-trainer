//! The user's named configs. Each one holds everything the user can change.

use crate::hop::Settings;

const LONGEST_NAME: usize = 30;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub name: String,
    pub settings: Settings,
}

/// Always has at least one config, and `current` always points at a real one.
#[derive(Clone, Debug, PartialEq)]
pub struct Configs {
    list: Vec<Config>,
    current: usize,
}

impl Default for Configs {
    fn default() -> Self {
        Self::new(Vec::new(), 0)
    }
}

impl Configs {
    /// An empty list becomes one config with the default settings.
    pub fn new(mut list: Vec<Config>, current: usize) -> Self {
        if list.is_empty() {
            list.push(Config { name: "My config".to_owned(), settings: Settings::default() });
        }
        let current = current.min(list.len() - 1);
        Self { list, current }
    }

    pub fn list(&self) -> &[Config] {
        &self.list
    }

    pub fn current(&self) -> usize {
        self.current
    }

    pub fn name(&self) -> &str {
        &self.list[self.current].name
    }

    pub fn settings(&self) -> &Settings {
        &self.list[self.current].settings
    }

    pub fn settings_mut(&mut self) -> &mut Settings {
        &mut self.list[self.current].settings
    }

    pub fn select(&mut self, index: usize) {
        if index < self.list.len() {
            self.current = index;
        }
    }

    /// Copies the current settings into a new config and switches to it.
    pub fn add(&mut self, name: &str) {
        if let Some(name) = self.tidy(name, None) {
            let settings = self.settings().clone();
            self.list.push(Config { name, settings });
            self.current = self.list.len() - 1;
        }
    }

    /// Puts a config from somewhere else at the end and switches to it.
    pub fn take(&mut self, config: Config) {
        let name = self.tidy(&config.name, None).or_else(|| self.tidy("Imported", None));
        self.list.push(Config { name: name.unwrap_or_default(), ..config });
        self.current = self.list.len() - 1;
    }

    pub fn rename(&mut self, name: &str) {
        if let Some(name) = self.tidy(name, Some(self.current)) {
            self.list[self.current].name = name;
        }
    }

    /// Deletes the current config. The last one can't be deleted.
    pub fn remove(&mut self) {
        if self.list.len() > 1 {
            self.list.remove(self.current);
            self.current = self.current.saturating_sub(1);
        }
    }

    /// Trims a name, and adds a number if another config already has it. `None` if it is blank.
    fn tidy(&self, name: &str, renaming: Option<usize>) -> Option<String> {
        let name: String = name.trim().chars().take(LONGEST_NAME).collect();
        let name = name.trim_end();
        let taken = |name: &str| {
            self.list.iter().enumerate().any(|(i, c)| Some(i) != renaming && c.name == name)
        };
        if name.is_empty() {
            return None;
        }
        if !taken(name) {
            return Some(name.to_owned());
        }
        (2..).map(|n| format!("{name} {n}")).find(|name| !taken(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(configs: &Configs) -> Vec<&str> {
        configs.list().iter().map(|config| config.name.as_str()).collect()
    }

    #[test]
    fn each_config_keeps_its_own_settings() {
        let mut c = Configs::default();
        c.settings_mut().random = 5;
        c.add("Obby");
        assert_eq!(c.settings().random, 5, "a new config starts as a copy");
        c.settings_mut().random = 40;
        c.select(0);
        assert_eq!((c.name(), c.settings().random), ("My config", 5));
        c.settings_mut().look.size = 70;
        c.settings_mut().lesson.page = 3;
        c.select(1);
        assert_eq!((c.name(), c.settings().random), ("Obby", 40));
        assert_eq!((c.settings().look.size, c.settings().lesson.page), (48, 0), "the other tabs too");
        c.select(99);
        assert_eq!(c.name(), "Obby");
    }

    #[test]
    fn names_are_tidy_and_never_the_same() {
        let mut c = Configs::default();
        c.add("  Obby ");
        c.add("Obby");
        c.add("Obby");
        c.add("   ");
        assert_eq!(names(&c), ["My config", "Obby", "Obby 2", "Obby 3"]);
        c.rename("Obby 3");
        assert_eq!(c.name(), "Obby 3", "keeping its own name is fine");
        c.rename("My config");
        assert_eq!(c.name(), "My config 2");
        c.rename("");
        assert_eq!(c.name(), "My config 2");
        c.rename(&"é".repeat(80));
        assert_eq!(c.name().chars().count(), LONGEST_NAME);
    }

    #[test]
    fn a_config_from_a_file_never_replaces_one() {
        let mut c = Configs::default();
        let settings = Settings { random: 33, ..Settings::default() };
        c.take(Config { name: "My config".to_owned(), settings: settings.clone() });
        assert_eq!((names(&c), c.name(), c.settings().random), (vec!["My config", "My config 2"], "My config 2", 33));
        c.take(Config { name: "  ".to_owned(), settings });
        assert_eq!(c.name(), "Imported");
        c.select(0);
        assert_eq!(c.settings(), &Settings::default());
    }

    #[test]
    fn deleting_never_leaves_nothing() {
        let mut c = Configs::default();
        c.remove();
        assert_eq!(names(&c), ["My config"]);
        c.add("A");
        c.add("B");
        c.select(1);
        c.remove();
        assert_eq!((names(&c), c.name()), (vec!["My config", "B"], "My config"));
        c.remove();
        c.remove();
        assert_eq!((names(&c), c.name()), (vec!["B"], "B"));
    }
}
