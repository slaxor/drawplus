//! Files through wimp's file picker, drawn over the window: drawings to
//! open and save, libraries to load and save.

use std::path::{Path, PathBuf};

use wimp::canvas::{Canvas, Rect};
use wimp::filepicker::{FilePicker, PickEvent};
use wimp::input::Input;

use super::{Action, Editor};
use crate::drawfile;
use crate::library::{self, Library};
use crate::svg;

/// What the chosen file is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Purpose {
    Save,
    Open,
    LoadLibrary,
    SaveLibrary,
    ExportSvg,
}

impl Editor {
    /// Shows the picker for saving under a new name.
    pub(super) fn pick_save(&mut self) -> Action {
        let picker = FilePicker::save(self.doc.path.as_deref());
        self.show_picker(picker.typed(drawfile::FILETYPE, "DrawFile"), Purpose::Save)
    }

    /// Shows the picker for opening a file in a new window.
    pub(super) fn pick_open(&mut self) -> Action {
        let picker = FilePicker::open(self.doc.path.as_deref());
        self.show_picker(picker, Purpose::Open)
    }

    /// Shows the picker for a library file to use instead.
    pub(super) fn pick_library_load(&mut self) -> Action {
        let current = self.config.library.borrow().path.clone();
        self.show_picker(FilePicker::open(current.as_deref()), Purpose::LoadLibrary)
    }

    /// Shows the picker for saving the library to another file, which it
    /// is then kept in.
    pub(super) fn pick_library_save(&mut self) -> Action {
        let current = self.config.library.borrow().path.clone();
        let picker = FilePicker::save(current.as_deref()).typed(library::FILETYPE, "Library");
        self.show_picker(picker, Purpose::SaveLibrary)
    }

    /// Shows the picker for an SVG file, named after the drawing.
    pub(super) fn pick_export_svg(&mut self) -> Action {
        let path = self
            .doc
            .path
            .clone()
            .unwrap_or_else(|| PathBuf::from("Drawing"));
        let picker = FilePicker::save(Some(&svg_name(&path)));
        self.show_picker(picker, Purpose::ExportSvg)
    }

    fn show_picker(&mut self, picker: FilePicker, purpose: Purpose) -> Action {
        self.popups.close();
        self.prompt = None;
        self.picker = Some((picker, purpose));
        Action::Redraw
    }

    /// Input while the picker is open; `None` when it is not.
    pub(super) fn picker_input(&mut self, input: Input) -> Option<Action> {
        let (picker, purpose) = self.picker.as_mut()?;
        let purpose = *purpose;
        let bounds = Rect::new(0, 0, self.layout.w, self.layout.h);
        Some(match picker.handle(input, bounds, &self.config.font) {
            PickEvent::None => Action::None,
            PickEvent::Redraw => Action::Redraw,
            PickEvent::Cancelled => {
                self.picker = None;
                Action::Redraw
            }
            PickEvent::Chosen(path) => {
                self.picker = None;
                Action::Redraw.and(self.picked(purpose, path))
            }
        })
    }

    fn picked(&mut self, purpose: Purpose, path: PathBuf) -> Action {
        match purpose {
            Purpose::Open => Action::Open(path),
            Purpose::Save => {
                self.doc.path = Some(path);
                self.save()
            }
            Purpose::LoadLibrary => match Library::load(&path) {
                Ok(loaded) => {
                    let count = loaded.names().len();
                    self.carrying = None;
                    self.config.library.replace(loaded);
                    self.pane_top = 0;
                    self.say(format!("Library {}: {count} objects", path.display()));
                    Action::RedrawAll
                }
                Err(e) => self.say(format!("{}: {e}", path.display())),
            },
            Purpose::ExportSvg => {
                let typeface = self.config.typeface();
                let svg = svg::export(&self.doc.drawing, &typeface, self.layers.hidden_mask());
                match std::fs::write(&path, svg) {
                    Ok(()) => self.say(format!("Exported {}", path.display())),
                    Err(e) => self.say(format!("{}: {e}", path.display())),
                }
            }
            Purpose::SaveLibrary => {
                self.config.library.borrow_mut().path = Some(path.clone());
                self.library_saved(format!("Library saved to {}", path.display()))
            }
        }
    }

    pub(super) fn draw_picker(&self, canvas: &mut Canvas) {
        if let Some((picker, _)) = &self.picker {
            let bounds = Rect::new(0, 0, self.layout.w, self.layout.h);
            picker.draw(canvas, bounds, &self.config.font);
        }
    }
}

/// `path` with its `,xxx` filetype suffix replaced by `.svg`.
fn svg_name(path: &Path) -> PathBuf {
    let typed = wimp::filetype::of(path).is_some();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = match name.rsplit_once(',') {
        Some((stem, _)) if typed => stem,
        _ => name.as_str(),
    };
    path.with_file_name(format!("{stem}.svg"))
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
        let (picker, _) = ed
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

    #[test]
    fn svg_files_are_named_after_the_drawing() {
        let cases = [
            ("dir/pic,aff", "dir/pic.svg"),
            ("pic", "pic.svg"),
            ("a,b", "a,b.svg"),
            ("a.b,aff", "a.b.svg"),
        ];
        for (drawing, want) in cases {
            assert_eq!(svg_name(Path::new(drawing)), PathBuf::from(want));
        }
    }

    #[test]
    fn export_writes_svg() {
        let path = std::env::temp_dir().join(format!("drawplus-export-{}.svg", std::process::id()));
        let mut ed = test_editor();
        run_str(&mut ed, "EXPORTSVG");
        ed.handle(Input::Key(Stroke {
            key: Key::Char('u'),
            ctrl: true,
            shift: false,
        }));
        typed(&mut ed, &path.display().to_string());
        enter(&mut ed);
        let svg = std::fs::read_to_string(&path).expect("exported");
        std::fs::remove_file(&path).expect("cleanup");
        assert!(svg.starts_with("<?xml"));
    }
}
