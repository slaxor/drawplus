//! Settings kept between runs, in a small text file: one `name value`
//! per line, `|` starts a comment.
//!
//! ```text
//! units mm
//! rulers on
//! library on
//! ```

use std::io;
use std::path::PathBuf;

use crate::units::Unit;

/// What windows start with, and the file it is kept in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub path: Option<PathBuf>,
    /// Units of rulers and measurements.
    pub units: Unit,
    pub rulers: bool,
    /// The library pane beside the drawing.
    pub library: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            path: None,
            units: Unit::default(),
            rulers: true,
            library: true,
        }
    }
}

impl Settings {
    /// Settings from `text`; lines it cannot use are reported and
    /// skipped.
    pub fn parse(text: &str) -> (Settings, Vec<String>) {
        let mut s = Settings::default();
        let mut problems = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.split('|').next().unwrap_or_default().trim();
            if line.is_empty() {
                continue;
            }
            let (name, value) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            if !s.set(name, value.trim()) {
                problems.push(format!("line {}: {line}", n + 1));
            }
        }
        (s, problems)
    }

    fn set(&mut self, name: &str, value: &str) -> bool {
        let on = match value {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        };
        match (name, on) {
            ("units", _) => Unit::parse(value).map(|u| self.units = u).is_some(),
            ("rulers", Some(on)) => {
                self.rulers = on;
                true
            }
            ("library", Some(on)) => {
                self.library = on;
                true
            }
            _ => false,
        }
    }

    /// The settings as their file holds them.
    pub fn to_text(&self) -> String {
        let on = |b: bool| if b { "on" } else { "off" };
        format!(
            "| drawplus settings, written by drawplus\nunits {}\nrulers {}\nlibrary {}\n",
            self.units.name(),
            on(self.rulers),
            on(self.library),
        )
    }

    /// Writes the settings to their file, if they have one, making the
    /// directory if needed.
    pub fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.to_text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines() {
        let cases = [
            ("", Settings::default(), 0),
            (
                "units in\nrulers off | no rulers\nlibrary off\n",
                Settings {
                    units: Unit::In,
                    rulers: false,
                    library: false,
                    ..Settings::default()
                },
                0,
            ),
            (
                "units furlong\nzoom 2\nrulers maybe",
                Settings::default(),
                3,
            ),
        ];
        for (text, want, problems) in cases {
            let (got, found) = Settings::parse(text);
            assert_eq!((got, found.len()), (want, problems), "{text:?}");
        }
    }

    #[test]
    fn written_settings_read_back() {
        let s = Settings {
            units: Unit::Pt,
            library: false,
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&s.to_text()), (s, Vec::new()));
    }
}
