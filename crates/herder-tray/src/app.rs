//! The window and the tray icon.
//!
//! One tray icon runs per Windows user: the first herder-ck holds a lock file and keeps the
//! icon; a later one, from the Start menu, opens the window and exits.

use std::fs::File;
use std::time::Duration;

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::herder;
use crate::update::{self, Release};

/// The icon by the clock, 32 × 32 RGBA.
const TRAY_ICON: &[u8] = include_bytes!("../assets/tray-32.rgba");

/// Where the guide and About go.
const GUIDE: &str = "https://github.com/CKarthikeshwar/herder/blob/windows-port/docs/windows/GUIDE.md";
const ABOUT: &str = "https://github.com/CKarthikeshwar/herder/blob/windows-port/README.md";
const ORIGINAL: &str = "https://github.com/herder-sh/herder";

/// How often whether herder runs is looked at, and for updates.
const STATUS_EVERY: Duration = Duration::from_secs(5);
const UPDATES_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const FIRST_UPDATE_CHECK: Duration = Duration::from_secs(60);

/// What the tray's threads tell it.
enum Note {
    Menu(MenuEvent),
    Clicked,
    Running(bool),
    /// An update check's answer: a newer release, none, or why it failed.
    Checked(Result<Option<Release>, String>),
    /// Something the person asked for failed.
    Failed(String),
}

pub fn main() {
    let background = std::env::args().any(|arg| arg == "--background");
    let lock = File::create(herder::own_dir().join("tray.lock")).ok();
    let first = lock.as_ref().is_some_and(|lock| lock.try_lock().is_ok());
    if !background {
        // The window first, before the icon: that is what the person clicked for.
        std::thread::spawn(|| {
            let _ = herder::open_window();
        });
    }
    if !first {
        // Another herder-ck keeps the icon; give the window a moment to start.
        std::thread::sleep(Duration::from_secs(20));
        return;
    }
    tray(lock);
}

/// Keeps the tray icon until Quit. `lock` is held all along.
fn tray(lock: Option<File>) {
    let event_loop = EventLoopBuilder::<Note>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    {
        let proxy = proxy.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event| {
            let _ = proxy.send_event(Note::Menu(event));
        })));
    }
    {
        let proxy = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = proxy.send_event(Note::Clicked);
            }
        }));
    }
    watch_status(proxy.clone());
    watch_updates(proxy.clone());

    let mut ui: Option<Ui> = None;
    let mut release: Option<Release> = None;
    let _lock = lock;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => match Ui::new() {
                Ok(made) => ui = Some(made),
                Err(_) => *control_flow = ControlFlow::Exit,
            },
            Event::UserEvent(note) => {
                let Some(ui) = ui.as_ref() else { return };
                match note {
                    Note::Clicked => open(&proxy),
                    Note::Running(running) => ui.running(running),
                    Note::Checked(Ok(found)) => {
                        ui.offer(found.as_ref());
                        release = found;
                    }
                    Note::Checked(Err(why)) => {
                        ui.update.set_text("Check for updates");
                        ui.update.set_enabled(true);
                        ui.say(&format!("Update check failed: {why}"));
                    }
                    Note::Failed(why) => ui.say(&why),
                    Note::Menu(event) => {
                        let id = event.id();
                        if id == ui.open.id() {
                            open(&proxy);
                        } else if id == ui.restart.id() {
                            ui.status.set_text("herder is restarting…");
                            let proxy = proxy.clone();
                            std::thread::spawn(move || {
                                if let Err(err) = herder::run_ok(&["service", "restart"]) {
                                    let _ = proxy.send_event(Note::Failed(format!("{err:#}")));
                                }
                            });
                        } else if id == ui.update.id() {
                            match release.clone() {
                                Some(release) => {
                                    ui.update.set_text(format!("Installing herder-ck {}…", release.version));
                                    ui.update.set_enabled(false);
                                    match update::install(&release) {
                                        // The installer closes this and starts it again.
                                        Ok(()) => *control_flow = ControlFlow::Exit,
                                        Err(err) => {
                                            ui.offer(Some(&release));
                                            ui.say(&format!("Update failed: {err:#}"));
                                        }
                                    }
                                }
                                None => {
                                    ui.update.set_text("Checking for updates…");
                                    ui.update.set_enabled(false);
                                    check_now(proxy.clone());
                                }
                            }
                        } else if id == ui.logs.id() {
                            herder::show(&herder::logs_dir().display().to_string());
                        } else if id == ui.guide.id() {
                            herder::show(GUIDE);
                        } else if id == ui.about.id() {
                            herder::show(ABOUT);
                        } else if id == ui.original.id() {
                            herder::show(ORIGINAL);
                        } else if id == ui.quit.id() {
                            *control_flow = ControlFlow::Exit;
                        }
                    }
                }
            }
            _ => {}
        }
    });
}

/// Opens the window, telling the tray when it cannot.
fn open(proxy: &EventLoopProxy<Note>) {
    let proxy = proxy.clone();
    std::thread::spawn(move || {
        if let Err(err) = herder::open_window() {
            let _ = proxy.send_event(Note::Failed(format!("{err:#}")));
        }
    });
}

fn watch_status(proxy: EventLoopProxy<Note>) {
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            let running = herder::running();
            if last != Some(running) {
                if proxy.send_event(Note::Running(running)).is_err() {
                    return;
                }
                last = Some(running);
            }
            std::thread::sleep(STATUS_EVERY);
        }
    });
}

fn watch_updates(proxy: EventLoopProxy<Note>) {
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_UPDATE_CHECK);
        loop {
            let found = update::check().map_err(|err| format!("{err:#}"));
            if proxy.send_event(Note::Checked(found)).is_err() {
                return;
            }
            std::thread::sleep(UPDATES_EVERY);
        }
    });
}

fn check_now(proxy: EventLoopProxy<Note>) {
    std::thread::spawn(move || {
        let found = update::check().map_err(|err| format!("{err:#}"));
        let _ = proxy.send_event(Note::Checked(found));
    });
}

/// The tray icon and its menu.
struct Ui {
    tray: TrayIcon,
    status: MenuItem,
    open: MenuItem,
    restart: MenuItem,
    update: MenuItem,
    logs: MenuItem,
    guide: MenuItem,
    about: MenuItem,
    original: MenuItem,
    quit: MenuItem,
}

impl Ui {
    fn new() -> anyhow::Result<Self> {
        let status = MenuItem::new("Looking for herder…", false, None);
        let open = MenuItem::new("Open herder-ck", true, None);
        let restart = MenuItem::new("Restart herder", true, None);
        let update = MenuItem::new("Check for updates", true, None);
        let logs = MenuItem::new("Open the logs folder", true, None);
        let guide = MenuItem::new("How to use herder-ck", true, None);
        let about = MenuItem::new(format!("About herder-ck {}", update::current()), true, None);
        let original = MenuItem::new("Based on herder by Tomas Achmedovas", true, None);
        let quit = MenuItem::new("Hide this icon (herder keeps running)", true, None);
        let menu = Menu::new();
        menu.append_items(&[
            &status,
            &PredefinedMenuItem::separator(),
            &open,
            &restart,
            &update,
            &PredefinedMenuItem::separator(),
            &logs,
            &guide,
            &about,
            &original,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;
        let icon = Icon::from_rgba(TRAY_ICON.to_vec(), 32, 32)?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("herder-ck")
            .with_icon(icon)
            .build()?;
        Ok(Self { tray, status, open, restart, update, logs, guide, about, original, quit })
    }

    fn running(&self, running: bool) {
        let (status, tip) = if running {
            ("herder is running", "herder-ck: running")
        } else {
            ("herder is not running", "herder-ck: not running; click Restart herder")
        };
        self.status.set_text(status);
        let _ = self.tray.set_tooltip(Some(tip));
    }

    fn offer(&self, release: Option<&Release>) {
        match release {
            Some(release) => {
                self.update.set_text(format!("Update to herder-ck {}", release.version));
                self.update.set_enabled(true);
                let _ = self.tray.set_tooltip(Some(format!("herder-ck: version {} is ready to install", release.version)));
            }
            None => {
                self.update.set_text("Up to date. Check again");
                self.update.set_enabled(true);
            }
        }
    }

    /// Shows what went wrong, in the status line.
    fn say(&self, what: &str) {
        let mut text: String = what.chars().take(120).collect();
        if what.chars().count() > 120 {
            text.push('…');
        }
        self.status.set_text(text);
    }
}
