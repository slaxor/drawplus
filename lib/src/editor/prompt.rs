//! The status line as a prompt: angles, names, and the question before
//! discarding changes.

use wimp::keymap::{Key, Stroke};

use super::{Action, Editor};

/// What the prompt asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Ask {
    Rotate,
    LayerName(u8),
    /// The name to store the selection under in the library.
    LibraryAdd,
    /// A new name for this library object.
    LibraryRename(String),
    GridSpacing,
    GridDivisions,
    ConfirmClose,
}

/// A question in the status line and the answer typed so far.
pub(super) struct Prompt {
    ask: Ask,
    pub(super) text: String,
}

impl Prompt {
    pub(super) fn label(&self) -> String {
        match &self.ask {
            Ask::Rotate => "Rotate by degrees (anticlockwise): ".into(),
            Ask::LayerName(n) => format!("Name of layer {n}: "),
            Ask::LibraryAdd => "Add to library as: ".into(),
            Ask::LibraryRename(from) => format!("Rename {from} to: "),
            Ask::GridSpacing => "Grid spacing (e.g. 2.54mm, 0.1in): ".into(),
            Ask::GridDivisions => "Grid divisions: ".into(),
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
        match ask {
            _ if text.trim().is_empty() => Action::Redraw,
            Ask::LayerName(n) => {
                self.layers.get_mut(n).name = Some(text.trim().into());
                Action::Redraw
            }
            Ask::LibraryAdd => self.library_store(text.trim()),
            Ask::LibraryRename(from) => self.library_rename(&from, text.trim()),
            Ask::GridSpacing => self.set_grid_spacing(text),
            Ask::GridDivisions => match text.trim().parse() {
                Ok(n) => self.set_grid_divisions(n),
                Err(_) => self.say(format!("Not a number: {text}")),
            },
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
}

#[cfg(test)]
mod tests {
    use super::super::{Input, test_editor};
    use super::*;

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
