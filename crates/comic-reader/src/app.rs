//! The window, and what connects it to the comic, the pages and the user.

use std::cell::{Cell, OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use hub_input::{Assigned, Combo, Input, InputSource, Key};
use hub_pipe::comic::Asked;
use hub_pipe::{Heard, Pipe};
use slint::{
    Color, ComponentHandle, Model, ModelRc, RenderingState, SharedString, Timer, TimerMode,
    VecModel,
};

use crate::book::{Book, name_of, title_of};
use crate::menu;
use crate::names::next_comic;
use crate::options::Options;
use crate::pages::Pages;
use crate::positions;
use crate::press::{self, Press};
use crate::reader::{Answer, Overlay, Placed, Reader, Request, SLOTS};
use crate::settings::{Background, Choices, Layers};
use crate::shelf::Shelf;
use crate::spreads::Leaf;
use crate::store::{Progress, Store};
use crate::{MenuRow, Picture, Place, ReaderWindow, Volume, texts, trial};

/// How often to look what gamepads do, and how long a frame takes unless it is known.
const FRAME: Duration = Duration::from_millis(16);
/// The longest a frame counts for. After a delay, things go on from where they were.
const MAX_FRAME: Duration = Duration::from_millis(50);
/// How often to store what changed. Whatever ends the reader, no more is lost.
const STORE_EVERY: Duration = Duration::from_millis(500);

/// What everything is laid out for, which is as much larger as the screen is.
const SHEET: (f32, f32) = (1280.0, 720.0);
/// Where the pages are on it, if there is something around them: x, y, width and height.
const PAGES: (f32, f32, f32, f32) = (64.0, 24.0, 896.0, 672.0);
/// How high the largest cover beside them is.
const COVER: f32 = 222.0;

/// The comic that is being read.
struct Open {
    book: Arc<Book>,
    reader: Reader,
    pages: Pages,
    /// The one after it.
    next: Option<PathBuf>,
    /// What that is called, once somebody wants to know: it takes opening it.
    next_title: OnceCell<String>,
    /// How far it was read when that was stored last.
    stored: Progress,
}

impl Open {
    fn progress(&self) -> Progress {
        Progress {
            page: self.reader.page() + 1,
            pages: self.book.sizes.len(),
            finished: self.reader.is_finished(),
        }
    }
}

pub struct App {
    pub window: ReaderWindow,
    /// Nothing if there is no place for it.
    store: Option<Store>,
    /// To Hub, if that started the reader, and until the end.
    pipe: RefCell<Option<Pipe>>,
    layers: RefCell<Layers>,
    /// The user's settings when they were stored last.
    stored: Cell<Choices>,
    /// Nothing if there was one that could not be opened.
    open: RefCell<Option<Open>>,
    pub input: RefCell<Input>,
    /// Whether something of Hub is over the window, for which gamepads are.
    aside: Arc<AtomicBool>,
    /// The comics beside it, for around the pages.
    shelf: RefCell<Shelf>,
    pictures: Rc<VecModel<Picture>>,
    places: Rc<VecModel<Place>>,
    /// What is in each slot, and the number of its picture.
    shown: RefCell<[(Option<Leaf>, u64); SLOTS]>,
    /// When the last frame was, while something moves.
    last_frame: Cell<Option<Instant>>,
    /// The key that is held, and what it does.
    held_key: RefCell<Option<(SharedString, Press)>>,
    /// What is held on a gamepad.
    held_button: Cell<Option<Press>>,
    devices: Timer,
    storing: Timer,
    done: Cell<bool>,
    this: Weak<Self>,
}

/// Reads the comic that `options` name, until the user has enough.
pub fn run(options: Options) -> Result<()> {
    // Before anything else can write there.
    let pipe = options.stdio.then(Pipe::open);
    let mut pipe = pipe.transpose().context("speaking to Hub")?;
    let window = ReaderWindow::new().context("opening a window")?;
    let aside = Arc::new(AtomicBool::new(false));
    window.set_decorated(options.decorated);
    if let Some(pipe) = &mut pipe {
        let told = aside.clone();
        let shown = window.as_weak();
        let hear = move |heard: Heard<Asked>| match heard {
            Heard::Quit => {
                let _ = slint::quit_event_loop();
            }
            // Whoever reads goes on without Hub.
            Heard::Gone => told.store(false, Ordering::Relaxed),
            Heard::Asked(Asked::Aside { on }) => told.store(on, Ordering::Relaxed),
            Heard::Asked(Asked::Decorated { on }) => {
                // The window may be gone.
                let _ = shown.upgrade_in_event_loop(move |window| {
                    window.set_decorated(on);
                    window.invoke_resized();
                });
            }
        };
        pipe.listen(hear).context("listening to Hub")?;
    }
    let (picture, place) = (Picture::default(), Place::default());
    let pictures = Rc::new(VecModel::from(vec![picture; SLOTS]));
    let places = Rc::new(VecModel::from(vec![place; SLOTS]));
    window.set_pictures(ModelRc::from(pictures.clone()));
    window.set_places(ModelRc::from(places.clone()));
    let store = Store::of_user();
    let store = store.inspect_err(|error| tracing::warn!("nothing is remembered: {error:#}"));
    let store = store.ok();
    let own = store.as_ref().map(Store::settings).unwrap_or_default();
    let app = Rc::new_cyclic(|this| App {
        window,
        store,
        pipe: RefCell::new(pipe),
        layers: RefCell::new(Layers {
            given: options.choices,
            given_direction: options.default_direction,
            own,
            ..Layers::default()
        }),
        stored: Cell::new(own),
        open: RefCell::default(),
        // Gamepads can take a while to open. The pages do not wait for that.
        input: RefCell::new(Input::scripted(None)),
        aside,
        shelf: RefCell::default(),
        pictures,
        places,
        shown: RefCell::new([(None, 0); SLOTS]),
        last_frame: Cell::default(),
        held_key: RefCell::default(),
        held_button: Cell::default(),
        devices: Timer::default(),
        storing: Timer::default(),
        done: Cell::new(false),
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
    // A path that another folder changes nothing about, as positions are kept by it.
    let comic = std::path::absolute(&options.comic).unwrap_or(options.comic);
    app.open(&comic, options.page);
    app.window.show().context("showing the window")?;
    if trial::is_on() {
        trial::play(app.clone());
    } else {
        app.read_devices(options.gamepad_mappings);
    }
    if !app.done.get() {
        slint::run_event_loop().context("running the event loop")?;
    }
    app.store();
    app.window.hide().context("closing the window")?;
    // Waits until everything is said.
    drop(app.pipe.take());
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
        self.follow_frames();
        self.window.on_back(with(|app| {
            app.input.borrow_mut().click_back();
            app.drain(false);
        }));
        self.window.on_let_go(with(|app| {
            app.held_key.take();
        }));
        let this = self.this.clone();
        self.window.on_key_released(move |text| {
            if let Some(app) = this.upgrade() {
                app.release(&text);
            }
        });
        let this = self.this.clone();
        self.window.on_key(move |text, repeated| {
            if let Some(app) = this.upgrade() {
                app.key(&text, repeated);
            }
        });
        let this = self.this.clone();
        self.window.on_wheel(move |x, y| {
            if let Some(app) = this.upgrade() {
                app.turn_wheel(x, y);
            }
        });
        let click = |press: Rc<dyn Fn(f32) -> Press>| {
            let this = self.this.clone();
            move |x| {
                if let Some(app) = this.upgrade() {
                    app.click(press(x));
                }
            }
        };
        self.window.on_click(click(Rc::new(press::of_click)));
        let this = self.this.clone();
        self.window.on_pick(move |row| {
            if let (Some(app), Ok(row)) = (this.upgrade(), row.try_into()) {
                app.click(Press::Pick(row));
            }
        });
        let this = self.this.clone();
        self.window.on_step(move |row, ahead| {
            if let (Some(app), Ok(row)) = (this.upgrade(), row.try_into()) {
                app.click(Press::Step { row, ahead });
            }
        });
        let this = self.this.clone();
        self.window.on_go(move |share| {
            if let Some(app) = this.upgrade().filter(|app| app.has_mouse()) {
                if let Some(open) = &mut *app.open.borrow_mut() {
                    open.reader.go_to_share(share);
                }
                app.refresh();
            }
        });
        let store = with(App::store);
        self.storing.start(TimerMode::Repeated, STORE_EVERY, store);
        // Closed by the system, such as with Alt+F4.
        self.window.window().on_close_requested(|| {
            let _ = slint::quit_event_loop();
            slint::CloseRequestResponse::HideWindow
        });
    }

    /// Reads gamepads from now on. `mappings` has what the user said about some.
    fn read_devices(&self, mappings: Vec<String>) {
        let assigned: Vec<_> = mappings.into_iter().filter_map(assigned).collect();
        let this = self.this.clone();
        // Once the window has been drawn.
        Timer::single_shot(5 * FRAME, move || {
            let Some(app) = this.upgrade() else { return };
            app.input.replace(Input::open(None, assigned));
            app.devices.start(TimerMode::Repeated, FRAME, move || {
                if let Some(app) = this.upgrade() {
                    let any = {
                        let mut input = app.input.borrow_mut();
                        input.set_away(app.aside.load(Ordering::Relaxed));
                        input.update(Instant::now())
                    };
                    let gamepad = app.input.borrow().active() == Combo::Gamepad;
                    app.window.set_gamepad(gamepad);
                    if any {
                        app.drain(false);
                    }
                    let held = app.input.borrow().held().and_then(press::of);
                    app.held_button.set(held);
                }
            });
        });
    }

    fn has_mouse(&self) -> bool {
        self.input.borrow().active() == Combo::KeyboardMouse
    }

    fn click(&self, press: Press) {
        if self.has_mouse() {
            // Beside the menu there is nothing to turn.
            let beside = matches!(press, Press::TurnLeft | Press::TurnRight | Press::Menu);
            let is_menu = |open: &Open| matches!(open.reader.overlay(), Some(Overlay::Menu(_)));
            let in_menu = self.open.borrow().as_ref().is_some_and(is_menu);
            self.press(if beside && in_menu {
                Press::Back
            } else {
                press
            });
        }
    }

    fn key(&self, text: &str, repeated: bool) {
        let mut pressed = None;
        if let Some(press) = own_key(text) {
            if self.has_mouse() && !(repeated && press == Press::Forward) {
                pressed = Some(press);
                self.do_press(press, repeated);
            }
        } else if let Some(key) = key_of(text) {
            self.input.borrow_mut().key(key, repeated);
            pressed = self.drain(repeated);
        }
        if !repeated {
            let held = pressed.filter(|press| press.goes_on());
            self.held_key
                .replace(held.map(|press| (text.into(), press)));
            // It may have to go on where one press moves nothing.
            self.refresh();
        }
    }

    fn release(&self, text: &str) {
        let is_it = |(held, press): &(SharedString, Press)| {
            // With Shift let go first, `+` has become `=`.
            held == text || own_key(text) == Some(*press)
        };
        self.held_key.borrow_mut().take_if(|held| is_it(held));
    }

    fn turn_wheel(&self, x: f32, y: f32) {
        let scrolls = self.has_mouse()
            && match &mut *self.open.borrow_mut() {
                Some(open) => open.reader.turn_wheel(-x, -y),
                None => false,
            };
        if scrolls {
            self.refresh();
        } else {
            self.input.borrow_mut().turn_wheel(x, y);
            self.drain(false);
        }
    }

    /// Does everything that is queued, and returns the last of it. `repeated` says whether that
    /// is because something is held.
    fn drain(&self, repeated: bool) -> Option<Press> {
        let mut last = None;
        loop {
            let next = self.input.borrow_mut().poll();
            let Some(nav) = next else { break last };
            if let Some(press) = press::of(nav) {
                last = Some(press);
                self.do_press(press, repeated || self.held_button.get() == last);
            }
        }
    }

    pub fn press(&self, press: Press) {
        self.do_press(press, false);
    }

    fn do_press(&self, press: Press, repeated: bool) {
        let request = match &mut *self.open.borrow_mut() {
            Some(open) if repeated => open.reader.repeat(press),
            Some(open) => open.reader.press(press),
            // There is nothing but a message.
            None => matches!(press, Press::Back | Press::Forward | Press::Menu)
                .then_some(Request::Leave),
        };
        match request {
            Some(Request::Leave) => self.quit(),
            Some(Request::NextComic) => {
                let open = self.open.borrow();
                let next = open.as_ref().and_then(|open| open.next.clone());
                drop(open);
                if let Some(next) = next {
                    self.open(&next, None);
                }
            }
            Some(Request::Change(change)) => {
                if let Some(open) = &mut *self.open.borrow_mut() {
                    let mut layers = self.layers.borrow_mut();
                    layers.change(change, open.book.right_to_left);
                    open.reader
                        .set_settings(layers.settings(open.book.right_to_left));
                }
                self.refresh();
            }
            None => self.refresh(),
        }
    }

    pub fn quit(&self) {
        self.done.set(true);
        let _ = slint::quit_event_loop();
    }

    /// Writes down what changed since the last time.
    fn store(&self) {
        let log = |result: Result<()>| {
            if let Err(error) = result {
                tracing::error!("{error:#}");
            }
        };
        let own = self.layers.borrow().own;
        if self.stored.replace(own) != own
            && let Some(store) = &self.store
        {
            log(store.save_settings(&own));
        }
        if let Some(open) = &mut *self.open.borrow_mut() {
            let progress = open.progress();
            if open.stored != progress {
                open.stored = progress;
                let (comic, time) = (&open.book.path, positions::now());
                if let Some(store) = &self.store {
                    log(store.save_progress(comic, progress, time));
                }
                if let Some(pipe) = &*self.pipe.borrow() {
                    pipe.say(&positions::said(comic, progress, time));
                }
            }
        }
    }

    /// Opens the comic at `path`, or says why not. It begins at `page`, counted from 1, or else
    /// where it was left.
    fn open(&self, path: &Path, page: Option<usize>) {
        self.store();
        let opened = self.load(path, page);
        match &opened {
            Ok(open) => {
                self.window.set_comic_title((&open.book.title).into());
                self.window.set_failure(SharedString::default());
            }
            Err(error) => {
                tracing::error!(path = %path.display(), "cannot open a comic: {error:#}");
                // Without the causes, which only the log is for.
                let failure = texts::cannot_open(&name_of(path), &error.to_string());
                self.window.set_failure(failure.into());
            }
        }
        *self.open.borrow_mut() = opened.ok();
        self.refresh();
    }

    fn load(&self, path: &Path, page: Option<usize>) -> Result<Open> {
        let started = Instant::now();
        let book = Arc::new(Book::open(path)?);
        let next = next_comic(path);
        let settings = self.layers.borrow().settings(book.right_to_left);
        let sizes = book.sizes.clone();
        let left_at = || self.store.as_ref().map_or(0, |store| store.page(path));
        let page = page.map_or_else(left_at, |page| page.saturating_sub(1));
        let page = page.min(sizes.len() - 1);
        let reader = Reader::new(sizes, page, settings, self.screen(), next.is_some());
        let weak = self.window.as_weak();
        let pages = Pages::start(book.clone(), move || {
            // The window may be gone.
            let _ = weak.upgrade_in_event_loop(|window| window.invoke_arrived());
        })?;
        tracing::info!(
            title = book.title,
            page = page + 1,
            pages = book.sizes.len(),
            elapsed = ?started.elapsed(),
            "comic opened"
        );
        // Only opening it is not reading it: one that was finished stays so.
        let stored = Progress {
            page: page + 1,
            pages: book.sizes.len(),
            finished: false,
        };
        Ok(Open {
            book,
            reader,
            pages,
            next,
            next_title: OnceCell::new(),
            stored,
        })
    }

    /// How many pixels of the window one of [`SHEET`] is, and where the pages are on it.
    fn area(&self) -> (f32, Place) {
        let size = self.window.window().size();
        // There is no size before the window is open.
        let (width, height) = (size.width.max(1) as f32, size.height.max(1) as f32);
        let unit = (width / SHEET.0).min(height / SHEET.1);
        if !self.window.get_decorated() {
            let (x, y) = (0.0, 0.0);
            return (
                unit,
                Place {
                    x,
                    y,
                    width,
                    height,
                },
            );
        }
        let (left, top) = (width - SHEET.0 * unit, height - SHEET.1 * unit);
        let (x, y, width, height) = PAGES;
        let area = Place {
            x: (left / 2.0 + x * unit).round(),
            y: (top / 2.0 + y * unit).round(),
            width: (width * unit).round().max(1.0),
            height: (height * unit).round().max(1.0),
        };
        (unit, area)
    }

    /// How much room there is for the pages, in pixels.
    fn screen(&self) -> (f32, f32) {
        let (_, area) = self.area();
        (area.width, area.height)
    }

    /// Shows the comics beside this `book`, if there is room for them.
    fn show_shelf(&self, book: &Book, unit: f32) {
        if !self.window.get_decorated() {
            return;
        }
        let mut shelf = self.shelf.borrow_mut();
        let weak = self.window.as_weak();
        let side = (COVER * unit).round().max(1.0) as u32;
        shelf.want(&book.path, side, move || {
            // The window may be gone.
            let _ = weak.upgrade_in_event_loop(|window| window.invoke_arrived());
        });
        let [red, green, blue] = shelf.ground();
        self.window
            .set_ground(Color::from_rgb_f32(red, green, blue));
        let volumes = shelf.covers().map(|(cover, is_current)| Volume {
            has_cover: cover.size().width > 0,
            cover,
            is_current,
        });
        let volumes: Vec<_> = volumes.collect();
        self.window
            .set_volumes(ModelRc::new(VecModel::from(volumes)));
    }

    /// Takes in pages that were made.
    fn collect(&self) {
        let any = match &mut *self.open.borrow_mut() {
            Some(open) => open.pages.collect(&mut open.reader),
            None => false,
        };
        let has_covers = self.shelf.borrow_mut().collect();
        if any || has_covers {
            self.refresh();
        }
    }

    /// Whether nothing moves and nothing is missing.
    pub fn is_settled(&self) -> bool {
        self.open
            .borrow()
            .as_ref()
            .is_none_or(|open| open.pages.is_ready(&open.reader) && !open.reader.is_moving())
    }

    /// Shows everything as it is now.
    fn refresh(&self) {
        let mut open = self.open.borrow_mut();
        let Some(open) = &mut *open else {
            for slot in 0..SLOTS {
                self.places.set_row_data(slot, Place::default());
            }
            self.window.set_menu_open(false);
            self.window.set_end_open(false);
            return;
        };
        let Open { reader, pages, .. } = open;
        let (unit, area) = self.area();
        reader.set_screen((area.width, area.height));
        self.window.set_area(area);
        pages.want(reader);
        self.show_pages(reader, pages);
        self.show_overlay(open);
        self.show_shelf(&open.book, unit);
        let goes_on = open.reader.is_moving() || self.held().is_some();
        if !goes_on {
            self.last_frame.take();
        }
        self.window.set_moving(goes_on);
    }

    /// What is held that goes on for as long as it is.
    fn held(&self) -> Option<Press> {
        let key = self.held_key.borrow().as_ref().map(|(_, press)| *press);
        key.or(self.held_button.get())
            .filter(|press| press.goes_on())
    }

    /// Has everything move on right before each frame is drawn, and only then: at any other
    /// time it would tremble.
    fn follow_frames(&self) {
        let this = self.this.clone();
        let window = self.window.window();
        let mut moved = false;
        let attached = window.set_rendering_notifier(move |state, _| {
            let Some(app) = this.upgrade() else { return };
            match state {
                RenderingState::BeforeRendering => {
                    moved = app.window.get_moving();
                    app.go_on();
                }
                // As fast as the screen is, and once more for what came at the end.
                RenderingState::AfterRendering if moved => app.window.window().request_redraw(),
                _ => {}
            }
        });
        if attached.is_err() {
            // The software renderer says nothing of its frames.
            let this = self.this.clone();
            self.window.on_frame(move || {
                if let Some(app) = this.upgrade() {
                    app.go_on();
                }
            });
            self.window.set_ticks(true);
        }
    }

    /// Moves everything on by a frame.
    fn go_on(&self) {
        if !self.window.get_moving() {
            return;
        }
        let now = Instant::now();
        let last = self.last_frame.replace(Some(now));
        let time = last.map_or(FRAME, |last| now - last).min(MAX_FRAME);
        if let Some(open) = &mut *self.open.borrow_mut() {
            open.reader.tick(time.as_secs_f32(), self.held());
        }
        self.refresh();
    }

    fn show_pages(&self, reader: &Reader, pages: &Pages) {
        let background = reader.settings().background;
        self.window.set_paper_surround(match background {
            Background::Black => Color::from_rgb_u8(0, 0, 0),
            Background::Gray => Color::from_rgb_u8(64, 64, 64),
            Background::White => Color::from_rgb_u8(255, 255, 255),
        });
        let mut shown = self.shown.borrow_mut();
        let mut placed: Vec<_> = vec![None; SLOTS];
        for one in reader.visible() {
            placed[one.slot()] = Some(one);
        }
        for (slot, placed) in placed.into_iter().enumerate() {
            let place = placed.map_or(Place::default(), |placed| Place {
                x: placed.x,
                y: placed.y,
                width: placed.width,
                height: placed.height,
            });
            if self.places.row_data(slot).as_ref() != Some(&place) {
                self.places.set_row_data(slot, place);
            }
            let leaf = placed.map(|placed| placed.leaf);
            let picture = leaf.and_then(|leaf| pages.picture(reader, leaf));
            let broken = leaf.filter(|leaf| pages.is_broken(leaf.page));
            // Comparing the pictures themselves would compare their pixels.
            let number = match (&picture, broken) {
                (_, Some(leaf)) => u64::MAX - leaf.page as u64,
                (Some((number, _)), None) => *number,
                (None, None) => 0,
            };
            // Taking another picture can take longer than a frame. So the one there is stays
            // until it is known how large it has to be.
            let (before, old) = shown[slot];
            let is_sharp = |placed: Placed| pages.is_sharp(reader, &placed);
            let waits = reader.is_zooming() || picture.is_some() && !placed.is_some_and(is_sharp);
            if waits && before == leaf && old != 0 {
                continue;
            }
            shown[slot].0 = leaf;
            if old != number {
                shown[slot].1 = number;
                let problem = broken.map(|leaf| texts::broken_page(leaf.page + 1));
                let picture = Picture {
                    bands: ModelRc::from(picture.map_or(&[][..], |(_, bands)| bands)),
                    problem: problem.unwrap_or_default().into(),
                };
                self.pictures.set_row_data(slot, picture);
            }
        }
    }

    fn show_overlay(&self, open: &Open) {
        let reader = &open.reader;
        let overlay = reader.overlay();
        self.window
            .set_menu_open(matches!(overlay, Some(Overlay::Menu(_))));
        self.window
            .set_end_open(matches!(overlay, Some(Overlay::End(_))));
        let (Some(Overlay::Menu(focused)) | Some(Overlay::End(focused))) = overlay else {
            return;
        };
        self.window.set_focused(focused as i32);
        if let Some(Overlay::End(_)) = overlay {
            let next = open.next.as_deref();
            let next = next.map(|next| open.next_title.get_or_init(|| title_of(next)));
            self.window.set_end_heading(match next {
                Some(_) => texts::UP_NEXT.into(),
                None => texts::THE_END.into(),
            });
            let title = next.unwrap_or(&open.book.title);
            self.window.set_end_title(title.into());
            let answers = reader.answers().iter().map(|answer| match answer {
                Answer::Next => texts::READ.into(),
                Answer::Close => texts::CLOSE.into(),
            });
            let answers: Vec<SharedString> = answers.collect();
            // Only when they are others: a click is on one of these.
            if !self.window.get_answers().iter().eq(answers.iter().cloned()) {
                self.window
                    .set_answers(ModelRc::new(VecModel::from(answers)));
            }
            return;
        }
        let count = open.book.sizes.len();
        let (first, last) = (reader.page() + 1, reader.last_page() + 1);
        self.window
            .set_place(texts::place(first, last, count).into());
        self.window.set_share(last as f32 / count as f32);
        let settings = reader.settings();
        let rows = menu::rows(settings).into_iter().map(|row| MenuRow {
            label: row.label().into(),
            value: row.value(settings).into(),
        });
        let rows: Vec<_> = rows.collect();
        // The same rows stay, with other values: a click is on one of these, too.
        let old = self.window.get_menu_rows();
        if old.row_count() == rows.len() {
            for (index, row) in rows.into_iter().enumerate() {
                if old.row_data(index).as_ref() != Some(&row) {
                    old.set_row_data(index, row);
                }
            }
        } else {
            self.window
                .set_menu_rows(ModelRc::new(VecModel::from(rows)));
        }
    }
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
    if char == char::from(Named::Home) {
        return Some(Press::First);
    }
    if char == char::from(Named::End) {
        return Some(Press::Last);
    }
    press::of_char(char)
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
        assert_eq!(own_key(" "), Some(Press::Forward));
        assert_eq!(own_key(&text(Named::LeftArrow)), None);
        assert_eq!(key_of(&text(Named::LeftArrow)), Some(Key::Left));
        assert_eq!(key_of("m"), Some(Key::Char('m')));
        assert_eq!((own_key("ab"), key_of("")), (None, None));
    }

    #[test]
    fn a_mapping_begins_with_the_gamepad_it_is_for() {
        let assigned = assigned("03007900,Pad,a:b1".into()).unwrap();
        assert_eq!(assigned.guid, "03007900");
        assert_eq!(assigned.mapping, "03007900,Pad,a:b1");
        assert_eq!(super::assigned("nonsense".into()), None);
    }
}
