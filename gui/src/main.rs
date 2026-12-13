//! drawplus: windows for Draw files, one [`Editor`] each.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::error::Error;
use std::path::PathBuf;
use std::rc::Rc;

use drawplus::config::{self, Config};
use drawplus::editor::{Action, Editor};
use drawplus::fonts::Fonts;
use drawplus::library::Library;
use drawplus::settings::Settings;
use wimp::frontend::{
    self, Click, ResizeDrag, Surface, Sway, map_button, map_key, wheel_lines, window_below,
};
use wimp::input::{Button, Input};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::window::{Fullscreen, ResizeDirection, Window, WindowId};

const APP: &str = "drawplus";
const WINDOW_SIZE: (u32, u32) = (800, 600);
/// The library in the config directory, with DrawLib's filetype.
const LIBRARY_FILE: &str = "library,810";
const SETTINGS_FILE: &str = "settings";

/// One open window and the editor it shows.
struct Win {
    number: u64,
    window: Rc<Window>,
    surface: Surface,
    title: String,
    editor: Editor,
    scale: u32,
    cursor: (i32, i32),
    pointer: PhysicalPosition<f64>,
    resizing: Option<ResizeDrag>,
    focused_at: u64,
}

struct App {
    config: Rc<Config>,
    pending: Vec<Editor>,
    wins: Vec<Win>,
    opened: u64,
    focus_clock: u64,
    sway: Option<Sway>,
    mods: ModifiersState,
    last_click: Option<Click>,
    failed: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let config = Rc::new(load_config()?);
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "usage: {APP} [--help] [file,aff...]\n\n{}",
            Editor::help_text(&config)
        );
        return Ok(());
    }
    let pending = if args.is_empty() {
        vec![Editor::new(Rc::clone(&config))]
    } else {
        args.into_iter()
            .map(|p| {
                let path = PathBuf::from(p);
                Editor::open(path.clone(), Rc::clone(&config))
                    .map_err(|e| format!("{}: {e}", path.display()))
            })
            .collect::<Result<_, _>>()?
    };
    let app = App {
        config,
        pending,
        wins: Vec::new(),
        opened: 0,
        focus_clock: 0,
        sway: Sway::from_env(APP),
        mods: ModifiersState::empty(),
        last_click: None,
        failed: false,
    };
    if frontend::run(app)?.is_some_and(|app| app.failed) {
        std::process::exit(1);
    }
    Ok(())
}

/// Keys and menus from the configuration directory, each falling back to
/// the bundled one; outline fonts from the system.
fn load_config() -> Result<Config, Box<dyn Error>> {
    let keys = frontend::read_config(APP, "keys", config::DEFAULT_KEYS)?;
    let menus = frontend::read_config(APP, "menus", config::DEFAULT_MENUS)?;
    let config = Config::from_sources(&keys, &menus, Fonts::system())?;
    config.library.replace(load_library());
    config.settings.replace(load_settings());
    Ok(config)
}

/// The settings in the config directory; lines that make no sense are
/// reported and skipped.
fn load_settings() -> Settings {
    let Some(path) = frontend::config_dir(APP).map(|d| d.join(SETTINGS_FILE)) else {
        return Settings::default();
    };
    let text = match wimp::store::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            frontend::report(&format!("{APP}: {}: {e}", path.display()));
            return Settings::default();
        }
    };
    let (settings, problems) = Settings::parse(&text);
    for problem in problems {
        frontend::report(&format!("{APP}: {}: {problem}", path.display()));
    }
    Settings {
        path: Some(path),
        ..settings
    }
}

/// The library kept in the config directory. One that cannot be read is
/// left alone: drawplus starts with an empty library not tied to it.
fn load_library() -> Library {
    let Some(path) = frontend::config_dir(APP).map(|d| d.join(LIBRARY_FILE)) else {
        return Library::default();
    };
    if !wimp::store::exists(&path) {
        return Library::at(path);
    }
    Library::load(&path).unwrap_or_else(|e| {
        frontend::report(&format!("{APP}: {}: {e}", path.display()));
        Library::default()
    })
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        for editor in std::mem::take(&mut self.pending) {
            self.open(event_loop, editor);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(i) = self.wins.iter().position(|w| w.window.id() == id) else {
            return;
        };
        let win = &mut self.wins[i];
        let input = match event {
            WindowEvent::CloseRequested => Input::CloseRequest,
            WindowEvent::RedrawRequested => return self.redraw(event_loop, i),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                win.scale = frontend::integer_scale(scale_factor);
                return;
            }
            WindowEvent::Resized(size) => {
                let s = win.scale;
                Input::Resize {
                    w: (size.width / s) as i32,
                    h: (size.height / s) as i32,
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.mods = m.state();
                let action = win.editor.set_shift(self.mods.shift_key());
                return self.apply(event_loop, i, action);
            }
            WindowEvent::CursorMoved { position, .. } => {
                win.pointer = position;
                if let Some(drag) = win.resizing {
                    let _ = win
                        .window
                        .request_inner_size(drag.size_at(position, win.scale));
                }
                let s = f64::from(win.scale);
                win.cursor = ((position.x / s) as i32, (position.y / s) as i32);
                Input::Motion {
                    x: win.cursor.0,
                    y: win.cursor.1,
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let Some(button) = map_button(button) else {
                    return;
                };
                if state == ElementState::Released {
                    win.resizing = None;
                    Input::Release { button }
                } else {
                    return self.press(event_loop, i, button);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => Input::Wheel(wheel_lines(delta)),
            WindowEvent::Focused(f) => {
                if f {
                    self.focus_clock += 1;
                    win.focused_at = self.focus_clock;
                }
                if let (true, Some(sway)) = (f, &self.sway)
                    && let Err(e) = sway.mark_focused(win.number)
                {
                    frontend::report(&format!("{APP}: {e}"));
                }
                Input::Focus(f)
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                for input in map_key(&event, self.mods) {
                    self.handle(event_loop, id, input);
                }
                return;
            }
            _ => return,
        };
        self.handle(event_loop, id, input);
    }
}

impl App {
    fn handle(&mut self, event_loop: &ActiveEventLoop, id: WindowId, input: Input) {
        if let Some(i) = self.wins.iter().position(|w| w.window.id() == id) {
            let action = self.wins[i].editor.handle(input);
            self.apply(event_loop, i, action);
        }
    }

    fn apply(&mut self, event_loop: &ActiveEventLoop, i: usize, action: Action) {
        let window = Rc::clone(&self.wins[i].window);
        let result: Result<(), Box<dyn Error>> = match action {
            Action::None => Ok(()),
            Action::Redraw => {
                window.request_redraw();
                Ok(())
            }
            Action::RedrawAll => {
                self.wins.iter().for_each(|w| w.window.request_redraw());
                Ok(())
            }
            Action::Close => {
                self.wins.remove(i);
                if self.wins.is_empty() {
                    event_loop.exit();
                }
                Ok(())
            }
            Action::ToggleSize => {
                let full = window.fullscreen().is_none();
                window.set_fullscreen(full.then_some(Fullscreen::Borderless(None)));
                Ok(())
            }
            Action::Move => window.drag_window().map_err(Into::into),
            Action::ResizeDrag => {
                if window
                    .drag_resize_window(ResizeDirection::SouthEast)
                    .is_err()
                {
                    let win = &mut self.wins[i];
                    win.resizing = Some(ResizeDrag {
                        from: win.pointer,
                        size: window.inner_size(),
                    });
                }
                Ok(())
            }
            Action::Back => {
                self.wins[i].focused_at = 0;
                let stamps: Vec<u64> = self.wins.iter().map(|w| w.focused_at).collect();
                match window_below(&stamps, i) {
                    Some(j) => self.focus(j),
                    None => Err("No other drawplus window to bring forward".into()),
                }
            }
            Action::Open(path) => match Editor::open(path.clone(), Rc::clone(&self.config)) {
                Ok(editor) => {
                    self.open(event_loop, editor);
                    Ok(())
                }
                Err(e) => Err(format!("{}: {e}", path.display()).into()),
            },
            Action::NewFile => {
                self.open(event_loop, Editor::new(Rc::clone(&self.config)));
                Ok(())
            }
        };
        if let Err(e) = result
            && let Some(win) = self.wins.get_mut(i)
        {
            win.editor.report(e.to_string());
            win.window.request_redraw();
        }
    }

    fn focus(&self, j: usize) -> Result<(), Box<dyn Error>> {
        let win = &self.wins[j];
        match &self.sway {
            Some(sway) => sway.focus(win.number).map_err(Into::into),
            None => {
                win.window.focus_window();
                Ok(())
            }
        }
    }

    fn open(&mut self, event_loop: &ActiveEventLoop, mut editor: Editor) {
        let title = editor.title();
        match frontend::create_window(event_loop, APP, &title, WINDOW_SIZE) {
            Ok((window, surface)) => {
                let scale = frontend::integer_scale(window.scale_factor());
                let size = window.inner_size();
                editor.handle(Input::Resize {
                    w: (size.width / scale) as i32,
                    h: (size.height / scale) as i32,
                });
                self.opened += 1;
                self.wins.push(Win {
                    number: self.opened,
                    window,
                    surface,
                    title,
                    editor,
                    scale,
                    cursor: (0, 0),
                    pointer: PhysicalPosition::default(),
                    resizing: None,
                    focused_at: 0,
                });
            }
            Err(e) => self.fail(event_loop, e),
        }
    }

    fn press(&mut self, event_loop: &ActiveEventLoop, i: usize, button: Button) {
        let (id, (x, y)) = (self.wins[i].window.id(), self.wins[i].cursor);
        let click = Click::after(self.last_click.as_ref(), id, (x, y), button);
        let count = click.count;
        self.last_click = Some(click);
        self.handle(event_loop, id, Input::Press { x, y, button });
        if count > 1 {
            self.handle(event_loop, id, Input::Repeat { x, y, count });
        }
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop, i: usize) {
        let win = &mut self.wins[i];
        let editor = &win.editor;
        if let Err(e) = frontend::present(&win.window, &mut win.surface, win.scale, |canvas| {
            editor.draw(canvas);
        }) {
            return self.fail(event_loop, e);
        }
        let title = win.editor.title();
        if title != win.title {
            win.window.set_title(&title);
            win.title = title;
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, e: Box<dyn Error>) {
        frontend::report(&format!("{APP}: {e}"));
        self.failed = true;
        event_loop.exit();
    }
}
