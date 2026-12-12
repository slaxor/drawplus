//! Open and Save through wimp's file picker, drawn over the window.

use std::path::PathBuf;

use wimp::canvas::{Canvas, Rect};
use wimp::filepicker::{FilePicker, PickEvent, PickMode};
use wimp::input::Input;

use super::{Action, Editor};
use crate::drawfile;

impl Editor {
    /// Shows the picker for saving under a new name.
    pub(super) fn pick_save(&mut self) -> Action {
        let picker = FilePicker::save(self.doc.path.as_deref());
        self.show_picker(picker.typed(drawfile::FILETYPE, "DrawFile"))
    }

    /// Shows the picker for opening a file in a new window.
    pub(super) fn pick_open(&mut self) -> Action {
        self.show_picker(FilePicker::open(self.doc.path.as_deref()))
    }

    fn show_picker(&mut self, picker: FilePicker) -> Action {
        self.popups.close();
        self.prompt = None;
        self.picker = Some(picker);
        Action::Redraw
    }

    /// Input while the picker is open; `None` when it is not.
    pub(super) fn picker_input(&mut self, input: Input) -> Option<Action> {
        let picker = self.picker.as_mut()?;
        let bounds = Rect::new(0, 0, self.layout.w, self.layout.h);
        let mode = picker.mode();
        Some(match picker.handle(input, bounds, &self.config.font) {
            PickEvent::None => Action::None,
            PickEvent::Redraw => Action::Redraw,
            PickEvent::Cancelled => {
                self.picker = None;
                Action::Redraw
            }
            PickEvent::Chosen(path) => {
                self.picker = None;
                self.picked(mode, path)
            }
        })
    }

    fn picked(&mut self, mode: PickMode, path: PathBuf) -> Action {
        match mode {
            PickMode::Open => Action::Open(path),
            PickMode::Save => {
                self.doc.path = Some(path);
                Action::Redraw.and(self.save())
            }
        }
    }

    pub(super) fn draw_picker(&self, canvas: &mut Canvas) {
        if let Some(picker) = &self.picker {
            let bounds = Rect::new(0, 0, self.layout.w, self.layout.h);
            picker.draw(canvas, bounds, &self.config.font);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{run_str, test_editor};
    use super::*;
    use wimp::keymap::{Key, Stroke};

    fn typed(ed: &mut Editor, s: &str) {
        s.chars().for_each(|c| {
            ed.handle(Input::Char(c));
        });
    }

    fn enter(ed: &mut Editor) -> Action {
        ed.handle(Input::Key(Stroke::plain(Key::Return)))
    }

    #[test]
    fn save_writes_the_file_and_names_the_window() {
        let typed_name = std::env::temp_dir().join(format!("drawplus-pick-{}", std::process::id()));
        let path = wimp::filetype::with(&typed_name, drawfile::FILETYPE);
        let mut ed = test_editor();
        run_str(&mut ed, "QUICKSAVE");
        let picker = ed
            .picker
            .as_ref()
            .expect("untitled drawings ask for a name");
        assert_eq!(picker.name(), "DrawFile,aff");
        ed.handle(Input::Key(Stroke {
            key: Key::Char('u'),
            ctrl: true,
            shift: false,
        }));
        typed(&mut ed, &typed_name.display().to_string());
        enter(&mut ed);
        assert!(ed.picker.is_none());
        assert!(path.is_file());
        std::fs::remove_file(&path).expect("cleanup");
        assert_eq!(ed.title(), path.display().to_string());
    }

    #[test]
    fn open_asks_the_front_end_and_escape_cancels() {
        let path = std::env::temp_dir().join(format!("drawplus-open-{},aff", std::process::id()));
        std::fs::write(&path, b"Draw").expect("temp file");
        let mut ed = test_editor();
        run_str(&mut ed, "OPEN");
        typed(&mut ed, &path.display().to_string());
        let got = enter(&mut ed);
        std::fs::remove_file(&path).expect("cleanup");
        assert_eq!(got, Action::Open(path));
        run_str(&mut ed, "SAVE");
        ed.handle(Input::Key(Stroke::plain(Key::Escape)));
        assert!(ed.picker.is_none());
    }

    #[test]
    fn draws_the_picker_over_the_window() {
        let mut ed = test_editor();
        run_str(&mut ed, "OPEN");
        let mut px = vec![0u32; 640 * 480];
        let mut canvas = Canvas::new(&mut px, 640, 480);
        ed.draw(&mut canvas);
        assert!(px.contains(&wimp::palette::DARK_BLUE) || px.contains(&wimp::palette::CREAM));
    }
}
