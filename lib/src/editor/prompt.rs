//! The status line as a prompt: file names to save or open, and the
//! question before discarding changes.

use std::path::{Path, PathBuf};

use wimp::keymap::{Key, Stroke};

use super::{Action, Editor};

/// What the prompt asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ask {
    SaveAs,
    Open,
    Rotate,
    LayerName(u8),
    ConfirmClose,
}

/// A question in the status line and the answer typed so far.
pub(super) struct Prompt {
    ask: Ask,
    pub(super) text: String,
}

impl Prompt {
    pub(super) fn label(&self) -> String {
        match self.ask {
            Ask::SaveAs => "Save as: ".into(),
            Ask::Open => "Open: ".into(),
            Ask::Rotate => "Rotate by degrees (anticlockwise): ".into(),
            Ask::LayerName(n) => format!("Name of layer {n}: "),
            Ask::ConfirmClose => "Drawing modified, discard changes? (y/n) ".into(),
        }
    }
}

impl Editor {
    pub(super) fn ask(&mut self, ask: Ask, initial: &str) -> Action {
        self.popups.close();
        self.prompt = Some(Prompt {
            ask,
            text: initial.into(),
        });
        Action::Redraw
    }

    pub(super) fn prompt_char(&mut self, c: char) -> Action {
        let Some(prompt) = &mut self.prompt else {
            return Action::None;
        };
        if prompt.ask == Ask::ConfirmClose {
            self.prompt = None;
            return if c.eq_ignore_ascii_case(&'y') {
                Action::Close
            } else {
                Action::Redraw
            };
        }
        prompt.text.push(c);
        Action::Redraw
    }

    pub(super) fn prompt_key(&mut self, stroke: Stroke) -> Action {
        let Some(prompt) = &mut self.prompt else {
            return Action::None;
        };
        match stroke.key {
            Key::Escape => self.prompt = None,
            Key::Backspace => {
                prompt.text.pop();
            }
            Key::Return => {
                let Prompt { ask, text } = self.prompt.take().expect("checked above");
                return self.answer(ask, &text);
            }
            _ => return Action::None,
        }
        Action::Redraw
    }

    fn answer(&mut self, ask: Ask, text: &str) -> Action {
        let path = expand(text);
        match ask {
            _ if text.trim().is_empty() => Action::Redraw,
            Ask::SaveAs => {
                self.doc.path = Some(path);
                self.save()
            }
            Ask::Open => Action::Open(path),
            Ask::LayerName(n) => {
                self.layers.get_mut(n).name = Some(text.trim().into());
                Action::Redraw
            }
            Ask::Rotate => match (text.trim().parse::<f64>(), self.selection_box()) {
                (Ok(degrees), Some(b)) => {
                    self.rotate_selection(super::commands::centre(b), degrees)
                }
                (Err(_), _) => self.say(format!("Not an angle: {text}")),
                (_, None) => self.say("Nothing selected"),
            },
            Ask::ConfirmClose => Action::Redraw,
        }
    }

    pub(super) fn path_text(&self) -> String {
        self.doc
            .path
            .as_ref()
            .map_or_else(String::new, |p| p.display().to_string())
    }
}

fn expand(text: &str) -> PathBuf {
    let text = text.trim();
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    match (text.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => Path::new(&home).join(rest),
        _ => PathBuf::from(text),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Input, run_str, test_editor};
    use super::*;

    fn typed(ed: &mut Editor, s: &str) {
        s.chars().for_each(|c| {
            ed.handle(Input::Char(c));
        });
    }

    #[test]
    fn save_as_writes_the_file_and_names_the_window() {
        let path = std::env::temp_dir().join(format!("drawplus-prompt-{},aff", std::process::id()));
        let mut ed = test_editor();
        run_str(&mut ed, "TOOL \"Rectangle\"");
        run_str(&mut ed, "SAVE");
        typed(&mut ed, &path.display().to_string());
        ed.handle(Input::Key(Stroke::plain(Key::Return)));
        assert!(path.is_file());
        std::fs::remove_file(&path).expect("cleanup");
        assert_eq!(ed.title(), path.display().to_string());
    }

    #[test]
    fn open_asks_the_front_end() {
        let mut ed = test_editor();
        run_str(&mut ed, "OPEN");
        typed(&mut ed, "/tmp/x,aff");
        ed.handle(Input::Key(Stroke::plain(Key::Backspace)));
        let got = ed.handle(Input::Key(Stroke::plain(Key::Return)));
        assert_eq!(got, Action::Open("/tmp/x,af".into()));
    }

    #[test]
    fn escape_and_no_keep_the_window() {
        let mut ed = test_editor();
        ed.doc.edit(|_| {});
        let answers = [Input::Char('n'), Input::Key(Stroke::plain(Key::Escape))];
        for answer in answers {
            ed.handle(Input::CloseRequest);
            assert_eq!(ed.handle(answer), Action::Redraw, "{answer:?}");
            assert!(ed.prompt.is_none());
        }
    }
}
