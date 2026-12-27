//! The window, and what connects it to the explorer, the files and the user.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use hub_input::{Assigned, Combo, Input, InputSource, Key};
use hub_pipe::files::Asked;
use hub_pipe::{Heard, Pipe};
use slint::{
    CloseRequestResponse, ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel,
};

use crate::explorer::{At, Explorer, Look, Place, Want};
use crate::folder::{self, Entry, Kind};
use crate::names::name_of;
use crate::options::Options;
use crate::press::{self, Press};
use crate::settings::Settings;
use crate::store::Store;
use crate::work::{Outcome, Task, Work};
use crate::{ExplorerWindow, FileRow, KeyCap, MenuRow, places, system, texts, trial};

/// How often to look what gamepads do.
const FRAME: Duration = Duration::from_millis(16);
/// How often to look how far something is.
const WORK_EVERY: Duration = Duration::from_millis(50);
/// What takes no longer than this is not said to be under way.
const SOON: Duration = Duration::from_millis(300);
/// How often to look for new drives, while the places are shown.
const PLACES_EVERY: Duration = Duration::from_secs(2);
/// How long the window has to be out of use. Focus moves within it, too.
const OUT_OF_USE: Duration = Duration::from_millis(100);

/// What was found out on another thread.
enum Found {
    /// What is where this look was for, with its number.
    Folder(u64, Look, io::Result<Vec<Entry>>),
    /// Whether this file was opened.
    Opened(PathBuf, bool),
}

pub struct App {
    pub window: ExplorerWindow,
    /// Nothing if there is no place for it.
    store: Option<Store>,
    /// The settings when they were stored last.
    stored: Cell<Settings>,
    /// The folders to begin at that whoever started this has named.
    places: Vec<PathBuf>,
    explorer: RefCell<Explorer>,
    /// The number of the last look, and since when it takes. Any other is out of date.
    look: Cell<u64>,
    looking: Cell<Option<(Instant, bool)>>,
    /// Whether a file is being opened.
    opening: Cell<bool>,
    found: (Sender<Found>, Receiver<Found>),
    /// What is being done, and since when.
    work: RefCell<Option<(Work, Instant)>>,
    input: RefCell<Input>,
    /// What the user said about gamepads.
    assigned: Vec<Assigned>,
    /// Whether gamepads are to be read at all.
    reads_devices: Cell<bool>,
    devices: Timer,
    working: Timer,
    drives: Timer,
    use_check: Timer,
    done: Cell<bool>,
    this: Weak<Self>,
}

/// Shows files until the user has enough.
pub fn run(options: Options) -> Result<()> {
    // Before anything else can write there.
    let pipe = options.stdio.then(Pipe::open);
    let mut pipe = pipe.transpose().context("speaking to Hub")?;
    let window = ExplorerWindow::new().context("opening a window")?;
    if let Some(pipe) = &mut pipe {
        let hear = |heard: Heard<Asked>| match heard {
            // What is being done is stopped below.
            Heard::Quit => {
                let _ = slint::quit_event_loop();
            }
            // Whoever looks after files goes on without Hub.
            Heard::Gone => {}
            Heard::Asked(asked) => match asked {},
        };
        pipe.listen(hear).context("listening to Hub")?;
    }
    let store = Store::of_user();
    let store = store.inspect_err(|error| tracing::warn!("nothing is remembered: {error:#}"));
    let store = store.ok();
    let settings = store.as_ref().map(Store::settings).unwrap_or_default();
    let app = Rc::new_cyclic(|this| App {
        window,
        store,
        stored: Cell::new(settings),
        places: options.places,
        explorer: RefCell::new(Explorer::new(settings)),
        look: Cell::default(),
        looking: Cell::default(),
        opening: Cell::default(),
        found: channel(),
        work: RefCell::default(),
        // Gamepads can take a while to open. The files do not wait for that.
        input: RefCell::new(Input::scripted(None)),
        assigned: options
            .gamepad_mappings
            .into_iter()
            .filter_map(assigned)
            .collect(),
        reads_devices: Cell::default(),
        devices: Timer::default(),
        working: Timer::default(),
        drives: Timer::default(),
        use_check: Timer::default(),
        done: Cell::default(),
        this: this.clone(),
    });
    app.connect();
    let window = app.window.window();
    if options.windowed {
        if let Some((width, height)) = trial::size() {
            window.set_size(slint::PhysicalSize::new(width, height));
        }
    } else {
        window.set_fullscreen(true);
    }
    app.begin(options.folder.as_deref());
    app.window.show().context("showing the window")?;
    if trial::is_on() {
        trial::play(app.clone());
    } else {
        let this = app.this.clone();
        // Once the window has been drawn.
        Timer::single_shot(5 * FRAME, move || {
            if let Some(app) = this.upgrade() {
                app.reads_devices.set(true);
                app.take_devices();
            }
        });
    }
    if !app.done.get() {
        slint::run_event_loop().context("running the event loop")?;
    }
    app.window.hide().context("closing the window")?;
    if let Some((work, _)) = app.work.take() {
        // What is not complete is not to stay.
        work.stop();
        work.wait();
    }
    Ok(())
}

impl App {
    /// Has the window report what the user does.
    fn connect(&self) {
        let with = |then: fn(&App)| {
            let this = self.this.clone();
            move || {
                if let Some(app) = this.upgrade() {
                    then(&app);
                }
            }
        };
        self.window.on_resized(with(App::refresh));
        self.window.on_arrived(with(App::collect));
        self.window.on_open_menu(with(|app| app.click(Press::Menu)));
        self.window.on_stop(with(|app| app.click(Press::Confirm)));
        self.window.on_back(with(|app| app.click(Press::Back)));
        self.window.on_in_use_changed(with(|app| {
            let this = app.this.clone();
            app.use_check
                .start(TimerMode::SingleShot, OUT_OF_USE, move || {
                    if let Some(app) = this.upgrade() {
                        app.follow_use();
                    }
                });
        }));
        let this = self.this.clone();
        self.window.on_key(move |text, repeated| {
            if let Some(app) = this.upgrade() {
                app.key(&text, repeated);
            }
        });
        let this = self.this.clone();
        self.window.on_wheel(move |x, y| {
            if let Some(app) = this.upgrade() {
                app.input.borrow_mut().turn_wheel(x, y);
                app.drain();
            }
        });
        let pick = || {
            let this = self.this.clone();
            move |index: i32| {
                if let (Some(app), Ok(index)) = (this.upgrade(), index.try_into()) {
                    app.click(Press::Pick(index));
                }
            }
        };
        self.window.on_click_file(pick());
        self.window.on_pick(pick());
        let this = self.this.clone();
        self.window.on_name_edited(move |text| {
            if let Some(app) = this.upgrade() {
                app.explorer.borrow_mut().typed(&text);
                app.refresh();
            }
        });
        let this = self.this.clone();
        self.window.on_name_accepted(move |text| {
            if let Some(app) = this.upgrade() {
                let mut explorer = app.explorer.borrow_mut();
                explorer.typed(&text);
                let want = explorer.submit();
                drop(explorer);
                app.act(want);
            }
        });
        let look_for_drives = with(|app| {
            if app.explorer.borrow().is_at_places() && app.looking.get().is_none() {
                app.look_again();
            }
        });
        self.drives
            .start(TimerMode::Repeated, PLACES_EVERY, look_for_drives);
        // Closed by the system, such as with Alt+F4.
        let this = self.this.clone();
        self.window.window().on_close_requested(move || {
            if let Some(app) = this.upgrade()
                && app.explorer.borrow_mut().asks_to_stop()
            {
                app.refresh();
                return CloseRequestResponse::KeepWindowShown;
            }
            let _ = slint::quit_event_loop();
            CloseRequestResponse::HideWindow
        });
    }

    /// Looks into `folder`, or else at all places.
    fn begin(&self, folder: Option<&Path>) {
        let Some(folder) = folder else {
            return self.look_again();
        };
        let path = std::path::absolute(folder).unwrap_or_else(|_| folder.into());
        let place = Place {
            name: name_of(&path),
            path: path.clone(),
        };
        self.look_at(Look {
            at: At::Folder { place, path },
            focus: None,
        });
    }

    /// Reads gamepads from now on.
    fn take_devices(&self) {
        self.input.replace(Input::open(None, self.assigned.clone()));
        let this = self.this.clone();
        self.devices.start(TimerMode::Repeated, FRAME, move || {
            if let Some(app) = this.upgrade() {
                let any = app.input.borrow_mut().update(Instant::now());
                let gamepad = app.input.borrow().active() == Combo::Gamepad;
                if gamepad != app.window.get_gamepad() {
                    app.window.set_gamepad(gamepad);
                    app.refresh();
                }
                if any {
                    app.drain();
                }
            }
        });
    }

    /// Leaves the gamepads to the program that is in use instead of this, such as one that a file
    /// was opened with. Takes them back once this is in use again, and looks what has changed.
    fn follow_use(&self) {
        let in_use = self.window.get_in_use();
        if !self.reads_devices.get() || in_use == self.devices.running() {
            return;
        }
        tracing::info!(in_use, "the window is in use, or no longer");
        if in_use {
            self.take_devices();
            if self.looking.get().is_none() {
                self.look_again();
            }
        } else {
            self.devices.stop();
            let combo = self.input.borrow().active();
            self.input.replace(Input::scripted(Some(combo)));
        }
    }

    fn has_mouse(&self) -> bool {
        self.input.borrow().active() == Combo::KeyboardMouse
    }

    fn click(&self, press: Press) {
        if self.has_mouse() {
            self.press(press);
        }
    }

    fn key(&self, text: &str, repeated: bool) {
        if let Some(press) = own_key(text) {
            if self.has_mouse() && !repeated {
                self.press(press);
            }
        } else if let Some(key) = key_of(text) {
            self.input.borrow_mut().key(key, repeated);
            self.drain();
        }
    }

    /// Does everything that is queued.
    fn drain(&self) {
        loop {
            let next = self.input.borrow_mut().poll();
            let Some(nav) = next else { break };
            if let Some(press) = press::of(nav) {
                self.press(press);
            }
        }
    }

    pub fn press(&self, press: Press) {
        // A folder that takes long can be left before it is there.
        if press == Press::Back && matches!(self.looking.get(), Some((_, true))) {
            self.look.set(self.look.get() + 1);
            self.looking.set(None);
            return self.refresh();
        }
        let want = self.explorer.borrow_mut().press(press);
        self.act(want);
    }

    fn act(&self, want: Option<Want>) {
        match want {
            Some(Want::Leave) => self.quit(),
            Some(Want::Look(look)) => self.look_at(look),
            Some(Want::Open(path)) => self.open(path),
            Some(Want::Work(task)) => self.work(task),
            Some(Want::Stop) => {
                if let Some((work, _)) = &*self.work.borrow() {
                    work.stop();
                }
            }
            None => {}
        }
        self.store();
        self.refresh();
    }

    pub fn quit(&self) {
        self.done.set(true);
        let _ = slint::quit_event_loop();
    }

    /// Writes down the settings, if they were changed.
    fn store(&self) {
        let settings = self.explorer.borrow().settings;
        if self.stored.replace(settings) != settings
            && let Some(store) = &self.store
            && let Err(error) = store.save(settings)
        {
            tracing::error!("{error:#}");
        }
    }

    fn look_again(&self) {
        let look = self.explorer.borrow().again();
        self.look_at(look);
    }

    /// Looks what is somewhere, on another thread: a drive can take its time.
    fn look_at(&self, look: Look) {
        let number = self.look.get() + 1;
        self.look.set(number);
        let is_other = self.explorer.borrow().again().at != look.at;
        self.looking.set(Some((Instant::now(), is_other)));
        let places = self.places.clone();
        self.find_out(move || {
            let found = match &look.at {
                At::Places => Ok(places::all(&places)),
                At::Folder { path, .. } => folder::read(path),
            };
            Found::Folder(number, look, found)
        });
        let this = self.this.clone();
        Timer::single_shot(SOON + FRAME, move || {
            if let Some(app) = this.upgrade() {
                app.refresh();
            }
        });
    }

    fn open(&self, path: PathBuf) {
        if !self.opening.replace(true) {
            tracing::info!(path = %path.display(), "opening a file");
            self.find_out(move || {
                let is_open = system::open(&path);
                Found::Opened(path, is_open)
            });
        }
    }

    /// Has `find` done on another thread, and what it found taken in.
    fn find_out(&self, find: impl FnOnce() -> Found + Send + 'static) {
        let sender = self.found.0.clone();
        let window = self.window.as_weak();
        let spawned = std::thread::Builder::new().spawn(move || {
            // Nobody listens if the window is gone.
            if sender.send(find()).is_ok() {
                let _ = window.upgrade_in_event_loop(|window| window.invoke_arrived());
            }
        });
        if let Err(error) = spawned {
            tracing::error!(%error, "cannot start a thread");
        }
    }

    /// Takes in what was found out.
    fn collect(&self) {
        for found in self.found.1.try_iter() {
            match found {
                Found::Folder(number, look, found) if number == self.look.get() => {
                    self.looking.set(None);
                    self.explorer.borrow_mut().arrived(look, found);
                }
                Found::Folder(..) => {}
                Found::Opened(path, is_open) => {
                    self.opening.set(false);
                    if !is_open {
                        let notice = texts::cannot_open(&name_of(&path));
                        self.explorer.borrow_mut().notice = notice;
                    }
                }
            }
        }
        self.refresh();
    }

    /// Changes files, on another thread.
    fn work(&self, task: Task) {
        tracing::info!(?task, "begun");
        match Work::start(task, Box::new(system::trash)) {
            Ok(work) => {
                self.work.replace(Some((work, Instant::now())));
                let this = self.this.clone();
                self.working
                    .start(TimerMode::Repeated, WORK_EVERY, move || {
                        if let Some(app) = this.upgrade() {
                            app.follow_work();
                        }
                    });
            }
            Err(error) => {
                tracing::error!(%error, "cannot start a thread");
                self.end_work(Outcome {
                    is_lost: true,
                    ..Outcome::default()
                });
            }
        }
    }

    fn follow_work(&self) {
        let work = self.work.borrow();
        let outcome = work.as_ref().and_then(|(work, _)| work.outcome());
        drop(work);
        if let Some(outcome) = outcome {
            self.working.stop();
            self.work.take();
            self.end_work(outcome);
        }
        self.refresh();
    }

    fn end_work(&self, outcome: Outcome) {
        tracing::info!(
            made = outcome.made.len(),
            failed = outcome.failed.len(),
            "done"
        );
        let look = self.explorer.borrow_mut().over(outcome);
        self.look_at(look);
    }

    /// Whether the folder that was gone into is there.
    pub fn is_settled(&self) -> bool {
        self.looking.get().is_none()
    }

    /// Shows everything as it is now.
    fn refresh(&self) {
        let window = &self.window;
        let mut explorer = self.explorer.borrow_mut();
        explorer.set_rows(window.get_rows().try_into().unwrap_or(1));
        let explorer = &*explorer;
        let (shown, count) = explorer.shown();
        let files = explorer.entries().iter().enumerate();
        let files = files.skip(shown.start).take(shown.len());
        let files = files.map(|(index, entry)| FileRow {
            icon: icon(entry.kind).into(),
            name: (&entry.name).into(),
            size: entry.size.map(texts::size).unwrap_or_default().into(),
            date: entry.modified.map(date).unwrap_or_default().into(),
            focused: index == explorer.focused(),
            selected: explorer.is_selected(entry).unwrap_or(false),
        });
        show(files.collect(), &window.get_files(), |files| {
            window.set_files(files)
        });
        window.set_top(shown.start as i32);
        window.set_count(count as i32);
        window.set_heading(explorer.title().into());
        window.set_status(explorer.status().into());
        window.set_notice((&explorer.notice).into());
        let first = explorer.entries().first();
        window.set_selecting(first.is_some_and(|entry| explorer.is_selected(entry).is_some()));
        window.set_has_menu(!explorer.is_at_places());
        let is_empty = count == 0 && !explorer.is_at_places();
        window.set_nothing(if is_empty { texts::EMPTY } else { "" }.into());
        let looking = self.looking.get();
        window.set_waiting(looking.is_some_and(|(since, _)| since.elapsed() >= SOON));

        let menu = explorer.shown_menu();
        window.set_menu_open(menu.is_some());
        if let Some((rows, focused)) = menu {
            let rows = rows.into_iter().map(|(label, value)| MenuRow {
                label: label.into(),
                value: value.into(),
            });
            show(rows.collect(), &window.get_menu_rows(), |rows| {
                window.set_menu_rows(rows)
            });
            window.set_menu_title(explorer.menu_title().into());
            window.set_menu_focused(focused as i32);
        }
        let question = explorer.shown_question();
        window.set_asking(question.is_some());
        if let Some((text, answers, focused)) = question {
            window.set_question(text.into());
            let answers = answers.iter().map(|answer| SharedString::from(*answer));
            show(answers.collect(), &window.get_answers(), |answers| {
                window.set_answers(answers)
            });
            window.set_answer_focused(focused as i32);
        }
        if let Some((heading, keys, extension, problem)) = explorer.shown_name() {
            window.set_name_heading(heading.into());
            window.set_name_extension(extension.into());
            window.set_name_problem(problem.into());
            if window.get_name_text() != keys.text {
                window.set_name_text((&keys.text).into());
            }
            let rows = keys.shown().into_iter().map(|row| {
                let caps = row.into_iter().map(|cap| KeyCap {
                    start: cap.start as i32,
                    span: cap.span as i32,
                    label: cap.label.into(),
                    focused: cap.focused,
                });
                ModelRc::new(VecModel::from_iter(caps))
            });
            window.set_keys(ModelRc::new(VecModel::from_iter(rows)));
            window.set_naming(true);
        } else {
            window.set_naming(false);
        }
        let work = self.work.borrow();
        let work = work.as_ref().filter(|(_, since)| since.elapsed() >= SOON);
        let work = work.and_then(|(work, _)| Some((work, explorer.working()?)));
        window.set_working(work.is_some() && !window.get_asking());
        if let Some((work, task)) = work {
            let bytes = work.progress.bytes();
            let heading = texts::doing(task);
            // Not a second time.
            let name = Some(work.progress.name()).filter(|name| !heading.contains(name));
            window.set_work_heading(heading.into());
            window.set_work_name(name.unwrap_or_default().into());
            let amount = bytes.map(|(done, total)| texts::amount(done, total));
            window.set_work_amount(amount.unwrap_or_default().into());
            window.set_work_share(bytes.map_or(0.0, |(done, total)| done as f32 / total as f32));
            window.set_stop_text(texts::STOP.into());
        }
    }
}

/// Shows `rows` in a model. The same rows stay, with other values: a click is on one of these.
fn show<T: Clone + PartialEq + 'static>(
    rows: Vec<T>,
    old: &ModelRc<T>,
    set: impl FnOnce(ModelRc<T>),
) {
    if old.row_count() != rows.len() || rows.is_empty() {
        return set(ModelRc::new(VecModel::from(rows)));
    }
    for (index, row) in rows.into_iter().enumerate() {
        if old.row_data(index).as_ref() != Some(&row) {
            old.set_row_data(index, row);
        }
    }
}

/// The name that explorer.slint has for the picture of a `kind`.
fn icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Home => "home",
        Kind::Drive => "drive",
        Kind::Folder => "folder",
        Kind::Video => "video",
        Kind::Music => "music",
        Kind::Picture => "picture",
        Kind::Book => "book",
        Kind::Game => "game",
        Kind::Archive => "archive",
        Kind::File => "file",
    }
}

/// The day of `time`, where the user is.
fn date(time: SystemTime) -> String {
    DateTime::<Local>::from(time).format("%Y-%m-%d").to_string()
}

/// What the user said about a gamepad, from a `mapping`, which begins with its GUID.
fn assigned(mapping: String) -> Option<Assigned> {
    let guid = mapping.split_once(',').map(|(guid, _)| guid.to_string());
    if guid.is_none() {
        tracing::warn!(mapping, "not where the buttons of a gamepad are");
    }
    guid.map(|guid| Assigned { guid, mapping })
}

/// What a key does here that means nothing to Hub.
fn own_key(text: &str) -> Option<Press> {
    use slint::platform::Key as Named;
    let char = single(text)?;
    let all = [
        (Named::Home, Press::First),
        (Named::End, Press::Last),
        (Named::Space, Press::Confirm),
    ];
    let mut all = all.into_iter();
    let found = all.find(|(named, _)| char::from(*named) == char);
    found.map(|(_, press)| press)
}

/// The key that Slint reports as `text`.
fn key_of(text: &str) -> Option<Key> {
    use slint::platform::Key as Named;
    let char = single(text)?;
    let named = [
        (Named::UpArrow, Key::Up),
        (Named::DownArrow, Key::Down),
        (Named::LeftArrow, Key::Left),
        (Named::RightArrow, Key::Right),
        (Named::Return, Key::Enter),
        (Named::Escape, Key::Escape),
        (Named::PageUp, Key::PageUp),
        (Named::PageDown, Key::PageDown),
    ];
    let mut named = named.into_iter();
    let named = named.find(|(named, _)| char::from(*named) == char);
    Some(named.map_or(Key::Char(char), |(_, key)| key))
}

/// The only character in `text`.
fn single(text: &str) -> Option<char> {
    let mut chars = text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_mean_something_here_or_to_hub_input() {
        use slint::platform::Key as Named;
        let text = |key: Named| SharedString::from(key);
        assert_eq!(own_key(&text(Named::Home)), Some(Press::First));
        assert_eq!(own_key(" "), Some(Press::Confirm));
        assert_eq!(own_key(&text(Named::LeftArrow)), None);
        assert_eq!(key_of(&text(Named::LeftArrow)), Some(Key::Left));
        assert_eq!(key_of("m"), Some(Key::Char('m')));
        assert_eq!((own_key("ab"), key_of("")), (None, None));
    }
}
