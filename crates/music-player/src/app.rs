//! The window, and what connects it to the music and the user.
//!
//! The music goes on without a window, so there is a new one each time it is to be seen.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use hub_colors::Colors;
use hub_input::{Assigned, Combo, Input, InputSource, Key};
use slint::{
    Color, ComponentHandle, Image, Model, ModelRc, SharedString, Timer, TimerMode, VecModel,
};

use crate::details::{self, Tags};
use crate::engine::{Engine, Event};
use crate::hub::Hub;
use crate::lyrics::Lyrics;
use crate::menu::{Row, visual_name};
use crate::options::Options;
use crate::playback::{Action, Opening, Playback};
use crate::press::{self, Press};
use crate::queue::Entry;
use crate::remote::{self, Found, Remote};
use crate::seek::{self, Hold};
use crate::settings::Cover;
use crate::status::Latest;
use crate::track::{Track, tracks_of};
use crate::view::{Control, Focus, Overlay, Part, View, Wish, first_shown, room};
use crate::{Button, MenuRow, PlayerWindow, TrackRow, texts, trial, visual};

/// How often to look what gamepads do.
const FRAME: Duration = Duration::from_millis(16);
/// How often to look where the track is.
const TICK: Duration = Duration::from_millis(250);
/// The same while the music is only heard.
const TICK_UNSEEN: Duration = Duration::from_secs(1);
/// How long the controls stay without being used.
const CONTROLS_FOR: Duration = Duration::from_secs(4);
/// How long the name of a visual stays that was just chosen.
const NAME_FOR: Duration = Duration::from_millis(1500);

thread_local! {
    /// The app, for what other threads have to say to it.
    static APP: RefCell<Weak<App>> = const { RefCell::new(Weak::new()) };
}

/// Has the app do something, from any thread. Returns whether it is there to do so.
pub fn later(then: impl FnOnce(&App) + Send + 'static) -> bool {
    let asked = slint::invoke_from_event_loop(move || {
        if let Some(app) = APP.with_borrow(Weak::upgrade) {
            then(&app);
        }
    });
    asked.is_ok()
}

pub struct App {
    /// Nothing while the music is only heard.
    window: RefCell<Option<PlayerWindow>>,
    /// Whether the music goes on without one, for as long as other programs can show it again.
    background: Cell<bool>,
    remote: Remote,
    /// Nothing if Hub did not start the player, or is gone.
    hub: RefCell<Option<Hub>>,
    /// What others were told last.
    latest: RefCell<Latest>,
    windowed: bool,
    gamepad_mappings: Vec<String>,
    playback: RefCell<Playback>,
    view: RefCell<View>,
    pub input: RefCell<Input>,
    tags: Tags,
    /// The track whose cover is shown, or being read.
    covered: Cell<Option<u64>>,
    cover: RefCell<Option<Image>>,
    /// The same as it is on a record.
    label: RefCell<Option<Image>>,
    colors: Cell<Colors>,
    /// How long the tracks are that were in the list, by their numbers, once that is known.
    lengths: RefCell<HashMap<u64, Option<Duration>>>,
    /// The lyrics of the track, once they are read, if there are any.
    lyrics: RefCell<Option<Lyrics>>,
    /// Waits for the next line of them.
    lines: Timer,
    /// When the controls were used last.
    used: Cell<Instant>,
    /// Going through the track, while a button to the side is held.
    hold: RefCell<Option<Hold>>,
    /// That button, if it is a key.
    held_key: RefCell<Option<SharedString>>,
    seeking: Timer,
    /// When a visual was chosen last, other than in the menu.
    chosen: Cell<Option<Instant>>,
    devices: Timer,
    ticks: Timer,
    this: Weak<Self>,
}

/// Plays what `options` name, until the user has enough.
pub fn run(options: Options) -> Result<()> {
    // Before anything else can write there.
    let hub = options.stdio.then(Hub::open).transpose()?;
    let opening = opening(&options)?;
    let remote = if hub.is_some() {
        remote::replace()
    } else {
        match remote::find(opening.as_ref())? {
            Found::Nobody(remote) => remote,
            Found::Another => return Ok(()),
        }
    };
    // Once another player has written there what it has to.
    let store = crate::store::Store::of_user();
    let store = store.inspect_err(|error| tracing::warn!("nothing is remembered: {error:#}"));
    let report = |event: Event| {
        later(move |app| app.take(event));
    };
    let engine = Engine::new(options.device.as_deref(), report)?;
    let app = Rc::new_cyclic(|this| App {
        window: RefCell::default(),
        background: Cell::new(options.background),
        remote,
        hub: RefCell::new(hub),
        latest: RefCell::default(),
        windowed: options.windowed,
        gamepad_mappings: options.gamepad_mappings,
        playback: RefCell::new(Playback::new(engine, store.ok())),
        view: RefCell::default(),
        // Gamepads can take a while to open. The music does not wait for that.
        input: RefCell::new(Input::scripted(None)),
        tags: Tags::default(),
        covered: Cell::new(None),
        cover: RefCell::default(),
        label: RefCell::default(),
        lengths: RefCell::default(),
        colors: Cell::default(),
        lyrics: RefCell::default(),
        lines: Timer::default(),
        used: Cell::new(Instant::now()),
        hold: RefCell::default(),
        held_key: RefCell::default(),
        seeking: Timer::default(),
        chosen: Cell::new(None),
        devices: Timer::default(),
        ticks: Timer::default(),
        this: this.clone(),
    });
    APP.set(app.this.clone());
    if let Some(hub) = &*app.hub.borrow() {
        // It says what to play, and the window comes with that. Until there is one, somebody
        // has to be there for what other threads say.
        slint::BackendSelector::new()
            .select()
            .context("looking for a screen")?;
        hub.listen()?;
    } else {
        app.show()?;
        match opening {
            Some(opening) => app.open(opening),
            None => {
                app.act(Action::Decorate(options.decorated));
                app.act(Action::Play);
            }
        }
    }
    if trial::is_on() {
        trial::play(app.clone());
    }
    // Not until the last window is closed: the music may go on.
    slint::run_event_loop_until_quit().context("running the event loop")?;
    app.playback.borrow_mut().keep();
    // Waits until everything is said.
    drop(app.hub.take());
    Ok(())
}

/// What `options` say to play; nothing if that is what was playing last.
fn opening(options: &Options) -> Result<Option<Opening>> {
    if options.paths.is_empty() {
        return Ok(None);
    }
    let mut tracks = Vec::new();
    for path in &options.paths {
        tracks.extend(tracks_of(path)?);
    }
    Ok(Some(Opening {
        tracks,
        start: options.start,
        shuffle: options.shuffle,
        choices: options.choices.clone(),
        device: options.device.clone(),
        background: options.background,
        decorated: options.decorated,
    }))
}

impl App {
    /// Shows the player, if that is possible.
    pub fn show_or_log(&self) {
        if let Err(error) = self.show() {
            tracing::error!("cannot show the player: {error:#}");
        }
    }

    /// Shows the player, if it is not shown already.
    fn show(&self) -> Result<()> {
        if self.window.borrow().is_some() {
            return Ok(());
        }
        let window = PlayerWindow::new().context("opening a window")?;
        self.connect(&window);
        visual::attach(&window, self.this.clone());
        if self.windowed {
            if let Some((width, height)) = trial::size() {
                let size = slint::PhysicalSize::new(width, height);
                window.window().set_size(size);
            }
        } else {
            window.window().set_fullscreen(true);
        }
        window.show().context("showing the window")?;
        self.window.replace(Some(window));
        self.used.set(Instant::now());
        self.view.take();
        self.tick_every(TICK);
        self.show_cover();
        self.with_window(|window| {
            self.show_picture(window);
            self.show_lyrics(window);
        });
        self.refresh();
        if !trial::is_on() {
            self.read_devices();
        }
        Ok(())
    }

    /// Lets go of the window, and of the gamepads, which others may want now.
    fn hide(&self) {
        self.devices.stop();
        self.let_go();
        self.input.replace(Input::scripted(None));
        if let Some(window) = self.window.take()
            && let Err(error) = window.hide()
        {
            tracing::error!(%error, "cannot close the window");
        }
        tracing::info!("the window is closed");
        self.tick_every(TICK_UNSEEN);
        self.refresh();
    }

    fn tick_every(&self, time: Duration) {
        let this = self.this.clone();
        self.ticks.start(TimerMode::Repeated, time, move || {
            let Some(app) = this.upgrade() else { return };
            let now = Instant::now();
            app.playback.borrow_mut().tick(now);
            if app.window.borrow().is_some() {
                app.playback.borrow_mut().rotate(now);
            }
            app.refresh();
            // There is nothing to hear or to see.
            if app.window.borrow().is_none() && app.playback.borrow().is_stopped() {
                app.quit();
            }
        });
    }

    /// Has `window` report what the user does.
    fn connect(&self, window: &PlayerWindow) {
        let this = self.this.clone();
        window.on_key(move |text, repeated| {
            if let Some(app) = this.upgrade() {
                app.key(&text, repeated);
            }
        });
        let this = self.this.clone();
        window.on_key_released(move |text| {
            if let Some(app) = this.upgrade()
                && app.held_key.borrow().as_ref() == Some(&text)
            {
                app.let_go();
            }
        });
        let this = self.this.clone();
        window.on_let_go(move || {
            if let Some(app) = this.upgrade() {
                app.let_go();
            }
        });
        let this = self.this.clone();
        window.on_wheel(move |x, y| {
            if let Some(app) = this.upgrade() {
                app.input.borrow_mut().turn_wheel(x, y);
                app.drain();
            }
        });
        let this = self.this.clone();
        window.on_press(move |button| {
            let Some(app) = this.upgrade() else { return };
            if let Some(control) = control_of(button) {
                app.click(Press::Click(control));
            } else {
                app.input.borrow_mut().click_back();
                app.drain();
            }
        });
        let this = self.this.clone();
        window.on_pick(move |row| {
            if let (Some(app), Ok(row)) = (this.upgrade(), usize::try_from(row)) {
                app.click(Press::Pick(app.first_row() + row));
            }
        });
        let this = self.this.clone();
        window.on_pick_part(move |row, part| {
            let part = part.try_into().ok().and_then(|at: usize| Part::ALL.get(at));
            if let (Some(app), Ok(row), Some(part)) = (this.upgrade(), usize::try_from(row), part) {
                app.click(Press::PickPart(app.first_row() + row, *part));
            }
        });
        let this = self.this.clone();
        window.on_step(move |row, ahead| {
            if let (Some(app), Ok(row)) = (this.upgrade(), row.try_into()) {
                app.click(Press::Step { row, ahead });
            }
        });
        let this = self.this.clone();
        window.on_go(move |share| {
            let Some(app) = this.upgrade().filter(|app| app.has_mouse()) else {
                return;
            };
            let length = app.playback.borrow().length();
            if let Some(length) = length {
                app.used.set(Instant::now());
                app.act(Action::SeekTo(length.mul_f32(share.clamp(0.0, 1.0))));
            }
        });
        let this = self.this.clone();
        window.on_pointer_moved(move || {
            if let Some(app) = this.upgrade().filter(|app| app.has_mouse()) {
                app.used.set(Instant::now());
                app.refresh();
            }
        });
        // Closed by the system, such as with Alt+F4.
        let this = self.this.clone();
        window.window().on_close_requested(move || {
            if let Some(app) = this.upgrade() {
                app.leave();
            }
            slint::CloseRequestResponse::KeepWindowShown
        });
    }

    /// Reads gamepads from now on.
    fn read_devices(&self) {
        let mappings = self.gamepad_mappings.iter().cloned();
        let assigned: Vec<_> = mappings.filter_map(assigned).collect();
        let this = self.this.clone();
        // Once the window has been drawn.
        Timer::single_shot(5 * FRAME, move || {
            let Some(app) = this.upgrade() else { return };
            app.input.replace(Input::open(None, assigned));
            app.devices.start(TimerMode::Repeated, FRAME, move || {
                let Some(app) = this.upgrade() else { return };
                if app.input.borrow_mut().update(Instant::now()) {
                    app.drain();
                }
                app.follow_button();
            });
        });
    }

    /// Runs `then` with the window, if there is one.
    pub fn with_window(&self, then: impl FnOnce(&PlayerWindow)) {
        if let Some(window) = &*self.window.borrow() {
            then(window);
        }
    }

    /// Runs `then` with what is playing.
    pub fn with_playback<T>(&self, then: impl FnOnce(&Playback) -> T) -> T {
        then(&self.playback.borrow())
    }

    /// The colors of the cover.
    pub fn colors(&self) -> Colors {
        self.colors.get()
    }

    /// What is to be drawn, if anything.
    pub fn visual(&self) -> Option<hub_shader::Visual> {
        let mode = self.with_playback(Playback::mode);
        mode.visual.drawn().filter(|_| !mode.decorated)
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
        if text == " " {
            if self.has_mouse() && !repeated {
                self.press(Press::Toggle);
            }
        } else if let Some(key) = key_of(text) {
            self.input.borrow_mut().key(key, repeated);
            self.drain();
            if !repeated && self.hold.borrow().is_some() {
                self.held_key.replace(Some(text.into()));
            }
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
        // Held, it comes again and again.
        let held = self.hold.borrow().as_ref().map(|hold| hold.ahead);
        match held {
            Some(ahead) if press == towards(ahead) => return,
            Some(_) => self.let_go(),
            None => {}
        }
        tracing::debug!(?press, "pressed");
        let mut shown = false;
        self.with_window(|window| shown = window.get_controls());
        let now = Instant::now();
        let mut view = self.view.borrow_mut();
        let wish = self
            .with_playback(|playback| view.press(press, playback.queue(), &playback.mode(), shown));
        self.used.set(now);
        if let Some(Wish::Act(Action::Change(choices))) = &wish
            && view.overlay.is_none()
            && choices.visual.is_some()
        {
            self.chosen.set(Some(now));
        }
        drop(view);
        match wish {
            Some(Wish::Act(action)) => self.act(action),
            Some(Wish::Seek { ahead }) => self.seek(ahead),
            Some(Wish::Leave) => self.leave(),
            None => self.refresh(),
        }
    }

    /// Goes one step through the track, and on from there for as long as the button is held.
    fn seek(&self, ahead: bool) {
        let playback = self.playback.borrow();
        let Some(track) = playback.queue().current().map(|entry| entry.id) else {
            return;
        };
        let step = match playback.length() {
            Some(length) => Action::SeekTo(seek::step(playback.position(), ahead, length)),
            None => {
                let step = seek::STEP.as_secs() as i64;
                Action::SeekBy(if ahead { step } else { -step })
            }
        };
        drop(playback);
        self.act(step);
        let hold = Hold::new(ahead, track, Instant::now());
        self.hold.replace(Some(hold));
        let this = self.this.clone();
        self.seeking.start(TimerMode::Repeated, 2 * FRAME, move || {
            if let Some(app) = this.upgrade() {
                app.go_on();
            }
        });
    }

    /// Shows how far it went while the button is held. The music goes there once it is let go.
    fn go_on(&self) {
        let playback = self.playback.borrow();
        let track = playback.queue().current().map(|entry| entry.id);
        if let (Some(hold), Some(length)) = (&mut *self.hold.borrow_mut(), playback.length())
            && Some(hold.track) == track
        {
            let now = Instant::now();
            hold.go_on(now, playback.position(), length);
            self.used.set(now);
        }
        self.with_window(|window| self.show_position(window, &playback));
    }

    /// The button is up, so nothing moves any more.
    pub fn let_go(&self) {
        self.seeking.stop();
        self.held_key.take();
        let Some(hold) = self.hold.take() else { return };
        let track = self.with_playback(|playback| playback.queue().current().map(|entry| entry.id));
        match hold.to().filter(|_| track == Some(hold.track)) {
            Some(to) => self.act(Action::SeekTo(to)),
            None => self.refresh(),
        }
    }

    /// Lets go once the button of the gamepad is up.
    fn follow_button(&self) {
        let held = self.hold.borrow().as_ref().map(|hold| hold.ahead);
        if let Some(ahead) = held.filter(|_| self.held_key.borrow().is_none()) {
            let button = self.input.borrow().held().and_then(press::of);
            if button != Some(towards(ahead)) {
                self.let_go();
            }
        }
    }

    /// The user has seen enough, but perhaps not heard enough.
    fn leave(&self) {
        let can_come_back =
            self.hub.borrow().is_some() || self.background.get() && self.remote.is_there();
        if !can_come_back || self.playback.borrow().is_stopped() {
            return self.quit();
        }
        // Later, as this is running in a callback of the window.
        let this = self.this.clone();
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(app) = this.upgrade() {
                app.hide();
            }
        });
    }

    pub fn quit(&self) {
        let _ = slint::quit_event_loop();
    }

    /// Hub is gone. Music that nobody can see goes with it, as nobody could end it.
    pub fn go_on_alone(&self) {
        self.hub.take();
        self.input.borrow_mut().set_away(false);
        if self.window.borrow().is_none() {
            return self.quit();
        }
        // Nobody keeps them any more.
        self.act(Action::Favorites(None));
    }

    pub fn act(&self, action: Action) {
        self.playback.borrow_mut().act(action);
        self.show_cover();
        self.refresh();
        // Even while it is paused there may be another one.
        self.with_window(|window| self.draw_visual(window));
    }

    pub fn open(&self, opening: Opening) {
        self.background.set(opening.background);
        self.act(Action::Open(Box::new(opening)));
        self.read_tags();
    }

    /// Adds `tracks` after the current one, or last.
    pub fn add(&self, tracks: Vec<Track>, next: bool) {
        self.act(Action::Add { tracks, next });
        self.read_tags();
    }

    /// Reads what is not known about the tracks in the queue.
    fn read_tags(&self) {
        let playback = self.playback.borrow();
        let unknown = playback.queue().iter();
        let unknown = unknown.filter(|entry| entry.track.is_unknown());
        let unknown = unknown.map(|entry| (entry.id, entry.track.clone()));
        self.tags.read(unknown.collect(), |known| {
            later(move |app| {
                app.playback.borrow_mut().learn(known);
                app.refresh();
            });
        });
    }

    /// Finds out how long the tracks of these `entries` are, unless that was done.
    fn read_lengths<'a>(&self, entries: impl Iterator<Item = &'a Entry>) {
        let mut lengths = self.lengths.borrow_mut();
        let unknown = entries.filter(|entry| !lengths.contains_key(&entry.id));
        let unknown: Vec<_> = unknown
            .map(|entry| (entry.id, entry.track.clone()))
            .collect();
        if unknown.is_empty() {
            return;
        }
        lengths.extend(unknown.iter().map(|(id, _)| (*id, None)));
        details::read_lengths(unknown, |found| {
            later(move |app| {
                app.lengths.borrow_mut().extend(found);
                app.refresh();
            });
        });
    }

    /// Takes in what the engine reports.
    fn take(&self, event: Event) {
        self.playback.borrow_mut().take(event);
        self.show_cover();
        self.refresh();
    }

    /// Reads the cover of the current track, if it is to be seen.
    fn show_cover(&self) {
        let playback = self.playback.borrow();
        let entry = playback.queue().current();
        let id = entry.map(|entry| entry.id);
        if self.window.borrow().is_none() || self.covered.replace(id) == id {
            return;
        }
        // Another track is no reason to show nothing in between.
        self.used.set(Instant::now());
        self.lyrics.take();
        self.with_window(|window| self.show_lyrics(window));
        let Some(track) = entry.map(|entry| entry.track.clone()) else {
            self.cover.take();
            self.label.take();
            self.colors.take();
            return self.with_window(|window| self.show_picture(window));
        };
        details::read_lyrics(track.clone(), move |lyrics| {
            later(move |app| {
                if app.covered.get() == id {
                    app.lyrics.replace(lyrics);
                    app.with_window(|window| app.show_lyrics(window));
                    app.refresh();
                }
            });
        });
        details::read_cover(track, move |cover| {
            later(move |app| {
                if app.covered.get() == id {
                    let colors = cover.as_ref().map(|cover| cover.colors);
                    let (cover, label) = cover.map(|cover| (cover.pixels, cover.label)).unzip();
                    app.cover.replace(cover.map(Image::from_rgba8));
                    app.label.replace(label.map(Image::from_rgba8));
                    app.colors.set(colors.unwrap_or_default());
                    app.with_window(|window| {
                        app.show_picture(window);
                        app.draw_visual(window);
                    });
                }
            });
        });
    }

    fn show_picture(&self, window: &PlayerWindow) {
        let cover = self.cover.borrow();
        window.set_has_cover(cover.is_some());
        window.set_cover(cover.clone().unwrap_or_default());
        window.set_label(self.label.borrow().clone().unwrap_or_default());
        let [red, green, blue] = self.colors().ground();
        window.set_ground(Color::from_rgb_f32(red, green, blue));
    }

    fn show_lyrics(&self, window: &PlayerWindow) {
        let lyrics = self.lyrics.borrow();
        let lines = lyrics.iter().flat_map(Lyrics::lines);
        let lines: Vec<_> = lines.map(slint::SharedString::from).collect();
        window.set_timed(lyrics.as_ref().is_some_and(Lyrics::is_timed));
        window.set_line(-1);
        window.set_lyrics(ModelRc::new(VecModel::from(lines)));
    }

    /// Whether lyrics are shown in place of the cover.
    fn shows_lyrics(&self) -> bool {
        self.lyrics.borrow().is_some() && self.with_playback(|playback| playback.mode().lyrics)
    }

    /// Shows the line that is sung now, and those after it when it is time.
    fn follow_lyrics(&self, window: &PlayerWindow) {
        self.lines.stop();
        let lyrics = self.lyrics.borrow();
        let Some(lyrics) = lyrics.as_ref().filter(|lyrics| lyrics.is_timed()) else {
            return;
        };
        let playback = self.playback.borrow();
        let position = playback.position();
        let line = lyrics.line_at(position);
        let line = line.and_then(|line| line.try_into().ok()).unwrap_or(-1);
        if window.get_line() != line {
            tracing::debug!(line, ?position, "another line is sung");
            window.set_line(line);
        }
        let next = lyrics.next_after(position).filter(|_| playback.plays());
        // Later ones are for another time, as this is called again before.
        let wait = next.map(|next| next.saturating_sub(position));
        if let Some(wait) = wait.filter(|wait| *wait <= TICK) {
            let this = self.this.clone();
            // Not a moment too early, or the line would not have begun.
            let wait = wait + Duration::from_millis(5);
            self.lines.start(TimerMode::SingleShot, wait, move || {
                if let Some(app) = this.upgrade() {
                    app.with_window(|window| app.follow_lyrics(window));
                }
            });
        }
    }

    /// The first row of what is open that is shown.
    fn first_row(&self) -> usize {
        match self.view.borrow().overlay {
            Some(Overlay::Queue(focused, _)) => self.with_playback(|playback| {
                first_shown(focused, playback.queue().len(), room(&playback.mode()))
            }),
            _ => 0,
        }
    }

    /// Shows and tells everything as it is now.
    fn refresh(&self) {
        let shown = self.window.borrow().is_some();
        let mut latest = self.latest.borrow_mut();
        let jumped = self.with_playback(|playback| latest.look(playback, shown));
        self.remote.tell(&latest, jumped);
        let news = self.playback.borrow_mut().take_news();
        if let Some(hub) = &*self.hub.borrow() {
            hub.tell(&latest, jumped);
            news.into_iter().for_each(|news| hub.announce(news));
        }
        drop(latest);
        self.with_window(|window| {
            let playback = self.playback.borrow();
            let entry = playback.queue().current();
            let track = entry.map(|entry| &entry.track);
            window.set_track_title(track.map(Track::name).unwrap_or_default().into());
            window.set_artist(track.map(by_whom).unwrap_or_default().into());
            window.set_problem(playback.problem().unwrap_or_default().into());
            window.set_playing(playback.plays());
            let mode = playback.mode();
            window.set_decorated(mode.decorated);
            let of_track =
                |text: fn(&Track) -> &String| track.map(text).cloned().unwrap_or_default();
            window.set_album(of_track(|track| &track.album).into());
            window.set_by(of_track(|track| &track.artist).into());
            let favorite = mode.favorite;
            window.set_has_favorites(favorite.is_some());
            window.set_favorite(favorite == Some(true));
            window.set_gamepad(!self.has_mouse());
            self.show_position(window, &playback);
            let View { overlay, focus } = *self.view.borrow();
            window.set_chosen(match focus {
                Focus::Bar => Button::None,
                Focus::Button(control) => button_of(control),
            });
            let in_use = self.used.get().elapsed() < CONTROLS_FOR;
            let controls = in_use || overlay.is_some() || !playback.plays();
            window.set_controls(controls || mode.decorated);
            window.set_idle(!controls);
            self.show_overlay(window, &playback, overlay);
            let visual = playback.mode().visual;
            window.set_round(visual.cover() == Cover::Round);
            let sung = self.shows_lyrics();
            window.set_sung(sung);
            window.set_bare(sung || visual.cover() == Cover::Hidden || !playback.mode().cover);
            self.follow_lyrics(window);
            let chosen = self.chosen.get();
            let named = chosen.is_some_and(|chosen| chosen.elapsed() < NAME_FOR);
            window.set_naming(named && overlay.is_none());
            window.set_visual_name(visual_name(visual).into());
            if playback.plays() {
                self.draw_visual(window);
            }
        });
    }

    /// Shows where the track is, or where it goes while a button is held.
    fn show_position(&self, window: &PlayerWindow, playback: &Playback) {
        let to = self.hold.borrow().as_ref().and_then(Hold::to);
        window.set_seeking(to.is_some());
        let position = to.unwrap_or_else(|| playback.position());
        let length = playback.length();
        window.set_position(texts::time(position).into());
        let left = length.map(|length| texts::time_left(position, length));
        window.set_left(left.unwrap_or_default().into());
        let share = length.map_or(0.0, |length| {
            position.as_secs_f32() / length.as_secs_f32().max(0.001)
        });
        window.set_share(share.clamp(0.0, 1.0));
    }

    /// Has the visual drawn. It goes on by itself, until there is nothing more to see.
    fn draw_visual(&self, window: &PlayerWindow) {
        if self.visual().is_some() {
            window.window().request_redraw();
        }
    }

    fn show_overlay(&self, window: &PlayerWindow, playback: &Playback, overlay: Option<Overlay>) {
        window.set_queue_open(matches!(overlay, Some(Overlay::Queue(..))));
        window.set_menu_open(matches!(overlay, Some(Overlay::Menu(_))));
        match overlay {
            Some(Overlay::Queue(focused, part)) => {
                window.set_part(part as i32);
                let queue = playback.queue();
                let focused = focused.min(queue.len().saturating_sub(1));
                let mode = playback.mode();
                let first = first_shown(focused, queue.len(), room(&mode));
                let rows = queue.iter().enumerate().skip(first).take(room(&mode));
                let rows: Vec<_> = rows.collect();
                if mode.decorated {
                    self.read_lengths(rows.iter().map(|(_, entry)| *entry));
                }
                let lengths = self.lengths.borrow();
                let by = queue.current().map(|entry| &entry.track.artist);
                let rows = rows.into_iter().map(|(at, entry)| {
                    let artist = Some(&entry.track.artist);
                    // Decorated, that of most of them is above.
                    let artist = artist.filter(|artist| !mode.decorated || Some(*artist) != by);
                    let length = lengths.get(&entry.id).copied().flatten();
                    TrackRow {
                        number: (at + 1).to_string().into(),
                        title: entry.track.name().into(),
                        artist: artist.cloned().unwrap_or_default().into(),
                        length: length.map(texts::time).unwrap_or_default().into(),
                        playing: at == queue.at(),
                    }
                });
                let place = texts::place(queue.at() + 1, queue.len());
                window.set_queue_heading(place.into());
                window.set_focused((focused - first) as i32);
                set_rows(&window.get_tracks(), rows.collect(), |rows| {
                    window.set_tracks(rows);
                });
            }
            Some(Overlay::Menu(focused)) => {
                let mode = playback.mode();
                let rows = Row::all(&mode).map(|row| MenuRow {
                    label: row.label().into(),
                    value: row.value(&mode).into(),
                });
                window.set_focused(focused as i32);
                set_rows(&window.get_menu_rows(), rows.collect(), |rows| {
                    window.set_menu_rows(rows);
                });
            }
            None => {}
        }
    }
}

/// The press that goes through a track, ahead or back.
fn towards(ahead: bool) -> Press {
    if ahead { Press::Right } else { Press::Left }
}

fn button_of(control: Control) -> Button {
    match control {
        Control::Previous => Button::Previous,
        Control::Toggle => Button::Toggle,
        Control::Next => Button::Next,
        Control::Visual => Button::Visual,
        Control::Favorite => Button::Favorite,
        Control::Queue => Button::Queue,
        Control::Menu => Button::Menu,
    }
}

/// The other way round; nothing for going back.
fn control_of(button: Button) -> Option<Control> {
    let mut controls = Control::ALL.into_iter();
    controls.find(|control| button_of(*control) == button)
}

/// Changes only what is other in `old`, as a click may be on one of these. `replace` is for
/// when there are more or less.
fn set_rows<T: Clone + PartialEq + 'static>(
    old: &ModelRc<T>,
    rows: Vec<T>,
    replace: impl FnOnce(ModelRc<T>),
) {
    if old.row_count() != rows.len() {
        return replace(ModelRc::new(VecModel::from(rows)));
    }
    for (index, row) in rows.into_iter().enumerate() {
        if old.row_data(index).as_ref() != Some(&row) {
            old.set_row_data(index, row);
        }
    }
}

/// The artist and the album of a track.
fn by_whom(track: &Track) -> String {
    let known = [&*track.artist, &*track.album].into_iter();
    let known: Vec<_> = known.filter(|text| !text.is_empty()).collect();
    known.join(" · ")
}

/// What the user said about a gamepad, from a `mapping`, which begins with its GUID.
fn assigned(mapping: String) -> Option<Assigned> {
    let guid = mapping.split_once(',').map(|(guid, _)| guid.to_string());
    if guid.is_none() {
        tracing::warn!(mapping, "not where the buttons of a gamepad are");
    }
    guid.map(|guid| Assigned { guid, mapping })
}

/// The key that Slint reports as `text`, if it does anything here.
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
    ];
    let mut named = named.into_iter();
    let named = named.find(|(named, _)| char::from(*named) == char);
    named.map(|(_, key)| key)
}

/// The only character in `text`.
fn single(text: &str) -> Option<char> {
    let mut chars = text.chars();
    chars.next().filter(|_| chars.next().is_none())
}
