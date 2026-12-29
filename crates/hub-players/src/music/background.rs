//! Music that goes on while Hub is used, and who has the screen while it plays (ADR-0014,
//! ADR-0038).
//!
//! It goes on in the background, so its end does not say when Hub is back. The player says
//! itself whether its window is there. When Hub is gone it ends, unless its window is there.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use hub_core::{Mode, NowPlaying, Output};
use hub_pipe::music::{Asked as Ask, Track};
use hub_traits::{Ended, Report, Running, Supervisor};

use super::launch::{Listening, can_be_said, device};
use super::said::{self, News, Status};

/// How long to wait for the window of the player.
const SHOWS_WITHIN: Duration = Duration::from_secs(15);

/// Who has the screen.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Screen {
    #[default]
    Hub,
    /// The player was asked to show itself, and has until then.
    Awaited(Instant),
    Player,
}

/// What Hub has to do about it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn {
    /// The player has the screen now, and gets everything else.
    Away,
    /// Hub has it again.
    Back,
}

impl Screen {
    /// Goes by whether the player is `shown`.
    fn follow(&mut self, shown: bool, now: Instant) -> Option<Turn> {
        let (screen, turn) = match *self {
            // Such as by the controls of the desktop.
            Self::Hub if shown => (Self::Player, Some(Turn::Away)),
            Self::Awaited(_) if shown => (Self::Player, None),
            Self::Awaited(until) if now >= until => (Self::Hub, Some(Turn::Back)),
            Self::Player if !shown => (Self::Hub, Some(Turn::Back)),
            same => (same, None),
        };
        *self = screen;
        turn
    }
}

/// The player, from its start to its end.
struct Process {
    title: String,
    running: Box<dyn Running>,
    reports: Receiver<Report>,
    /// Whether it was asked to end.
    ends: bool,
}

/// Something to play that the player was told, but perhaps no more.
struct Pending {
    title: String,
    listening: Listening,
}

/// The music that goes on while Hub is used.
pub struct Music {
    supervisor: Rc<dyn Supervisor>,
    /// Nothing while there is no music.
    process: RefCell<Option<Process>>,
    status: RefCell<Status>,
    screen: Cell<Screen>,
    mode: Cell<Mode>,
    /// What each player is told at its start.
    favorites: RefCell<Vec<PathBuf>>,
    /// Is started anew if the player was just about to end.
    pending: RefCell<Option<Pending>>,
    /// Whether it was paused for something else that is to be heard.
    interrupted: Cell<bool>,
}

/// What happened since the last time.
#[derive(Default, Debug)]
pub struct Update {
    /// Whether the player does something else than before.
    pub changed: bool,
    /// The files that were made favorites in the player, or are none any more, in order.
    pub marked: Vec<(PathBuf, bool)>,
    /// The files that were heard, in order.
    pub heard: Vec<PathBuf>,
    /// What the player can be found by later, once it runs.
    pub ticket: Option<String>,
    /// How the player ended, if it did. That comes after everything else.
    pub over: Option<Over>,
}

/// What became of the player that was started for the item with this title.
#[derive(Debug)]
pub struct Over {
    pub title: String,
    pub report: Report,
}

impl Music {
    /// Nothing plays until [`play`](Self::play).
    pub fn new(supervisor: Rc<dyn Supervisor>) -> Self {
        Self {
            supervisor,
            process: RefCell::default(),
            status: RefCell::default(),
            screen: Cell::default(),
            mode: Cell::default(),
            favorites: RefCell::default(),
            pending: RefCell::default(),
            interrupted: Cell::default(),
        }
    }

    /// What plays, or is only paused.
    pub fn track(&self) -> Option<NowPlaying> {
        self.status.borrow().track.clone()
    }

    /// Whether the window of the player is there.
    pub fn is_shown(&self) -> bool {
        self.status.borrow().shown
    }

    /// Whether the player has the screen, or is about to.
    pub fn has_screen(&self) -> bool {
        self.screen.get() != Screen::Hub
    }

    /// Asks the player for something, if there is one.
    pub fn ask(&self, ask: &Ask) {
        if let (Some(process), Some(line)) = (&*self.process.borrow(), hub_pipe::line(ask)) {
            process.running.say(line);
        }
    }

    /// Tells the player that something of Hub is over its window, or not any more.
    pub fn set_aside(&self, on: bool) {
        self.ask(&Ask::Aside { on });
    }

    /// How much of the screen the cover has in the window of the player.
    pub fn mode(&self) -> Mode {
        self.mode.get()
    }

    /// Changes that.
    pub fn set_mode(&self, mode: Mode) {
        self.mode.set(mode);
        self.ask(&Ask::Decorated {
            on: mode == Mode::Decorated,
        });
    }

    /// Has what is played from now on come out at `output`, or on the usual device.
    pub fn play_on(&self, output: Option<&Output>) {
        let device = output.map(device);
        self.ask(&Ask::Device { device });
    }

    /// Has the player show which `files` are favorites, also one that comes later.
    pub fn set_favorites(&self, files: Vec<PathBuf>) {
        let files = files.into_iter().filter(|path| can_be_said(path));
        self.favorites.replace(files.collect());
        self.tell_favorites();
    }

    fn tell_favorites(&self) {
        let paths = self.favorites.borrow().clone();
        self.ask(&Ask::Favorites { paths });
    }

    /// Shows the player, which plays something already. Hub has to let go of the screen
    /// before.
    pub fn show(&self) {
        self.await_window();
        self.ask(&Ask::Show);
    }

    /// Has the item called `title` played, by the player that is there or by a new one. Hub has
    /// to let go of the screen before.
    pub fn play(&self, title: String, listening: Listening) {
        self.mode.set(match listening.opening.decorated {
            true => Mode::Decorated,
            false => Mode::Fullscreen,
        });
        self.await_window();
        if self.process.borrow().is_none() {
            return self.start(title, listening);
        }
        // Where it does not matter any more, nobody listens.
        self.ask(&Ask::Open(listening.opening.clone()));
        self.pending.replace(Some(Pending { title, listening }));
    }

    fn start(&self, title: String, listening: Listening) {
        let (sender, reports) = channel();
        let report = move |report| {
            // Nobody is left to tell once Hub has ended.
            let _ = sender.send(report);
        };
        let running = self.supervisor.start(&listening.plan, Box::new(report));
        self.process.replace(Some(Process {
            title,
            running,
            reports,
            ends: false,
        }));
        self.tell_favorites();
        self.ask(&Ask::Open(listening.opening));
    }

    /// Has these `tracks` played as well, right after the current one or last. Returns whether
    /// that is possible: something has to play.
    pub fn add(&self, tracks: &[Track], next: bool) -> bool {
        let process = self.process.borrow();
        let can = process.as_ref().is_some_and(|process| !process.ends) && self.track().is_some();
        if can {
            let tracks = tracks.to_vec();
            self.ask(&Ask::Add { tracks, next });
        }
        can
    }

    fn await_window(&self) {
        let until = Instant::now() + SHOWS_WITHIN;
        self.screen.set(Screen::Awaited(until));
    }

    /// Stops the music and ends the player, even one that hangs.
    pub fn stop(&self) {
        self.pending.take();
        if let Some(process) = &mut *self.process.borrow_mut() {
            process.ends = true;
            process.running.stop();
        }
    }

    /// Pauses the music, if it plays, until [`resume`](Self::resume).
    pub fn interrupt(&self) {
        let plays = self.track().is_some_and(|track| track.plays);
        self.interrupted.set(plays);
        if plays {
            self.ask(&Ask::Pause);
        }
    }

    pub fn resume(&self) {
        if self.interrupted.take() && self.track().is_some_and(|track| !track.plays) {
            self.ask(&Ask::Play);
        }
    }

    /// Takes in what the player did since the last time, and returns it.
    pub fn update(&self) -> Update {
        let mut update = Update::default();
        let over = loop {
            let report = match &*self.process.borrow() {
                None => return update,
                Some(process) => process.reports.try_recv(),
            };
            match report {
                Err(TryRecvError::Empty) => return update,
                Ok(Report::Running { ticket }) => update.ticket = Some(ticket),
                Ok(Report::Said(line)) => self.take(&line, &mut update),
                Ok(report) => break report,
                Err(TryRecvError::Disconnected) => break Report::Ended(Ended::Unknown),
            }
        };
        let title = self.process.take().map(|process| process.title);
        update.over = Some(Over {
            title: title.unwrap_or_default(),
            report: over,
        });
        update.changed |= self.status.take() != Status::default();
        self.interrupted.set(false);
        if let Some(Pending { title, listening }) = self.pending.take() {
            tracing::info!(title, "the player had just ended, so there is another one");
            self.await_window();
            self.start(title, listening);
        } else if matches!(self.screen.get(), Screen::Awaited(_)) {
            // Nothing is going to be shown.
            self.screen.set(Screen::Awaited(Instant::now()));
        }
        update
    }

    /// Takes in this `line` of the player.
    fn take(&self, line: &str, update: &mut Update) {
        let Some(news) = said::read(line, Instant::now()) else {
            return;
        };
        tracing::debug!(?news, "from the music-player");
        match news {
            News::Status(status) => {
                if status.shown {
                    // It heard what it is to play.
                    self.pending.take();
                }
                self.status.replace(status);
                update.changed = true;
            }
            News::Marked(path, on) => update.marked.push((path, on)),
            News::Heard(path) => update.heard.push(path),
        }
    }

    /// What there is to do about the screen now, if nothing else has it.
    pub fn turn(&self) -> Option<Turn> {
        let mut screen = self.screen.get();
        let turn = screen.follow(self.status.borrow().shown, Instant::now());
        self.screen.set(screen);
        turn
    }
}

#[cfg(test)]
mod tests {
    use hub_traits::{LaunchPlan, Reporter};

    use super::*;

    #[test]
    fn the_screen_goes_to_the_player_while_it_is_shown() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut screen = Screen::Awaited(after(10));
        let (away, back) = (Some(Turn::Away), Some(Turn::Back));
        for (shown, seconds, turn) in [
            // Hub let go of everything before.
            (false, 1, None),
            (true, 2, None),
            (true, 60, None),
            (false, 61, back),
            (false, 62, None),
            // Somebody else had it shown.
            (true, 70, away),
            (false, 71, back),
        ] {
            assert_eq!(screen.follow(shown, after(seconds)), turn, "{seconds}");
        }
        let mut screen = Screen::Awaited(after(10));
        assert_eq!(screen.follow(false, after(10)), back, "it does not come");
        assert_eq!(screen, Screen::Hub);
    }

    /// Starts nothing, but notes what is to be started and said.
    #[derive(Default)]
    struct Fake(RefCell<Vec<FakePlayer>>);

    struct FakePlayer {
        report: Reporter,
        said: Rc<RefCell<Vec<String>>>,
    }

    struct FakeRunning(Rc<RefCell<Vec<String>>>);

    impl Running for FakeRunning {
        fn hold(&self, _: bool) {}

        fn stop(&self) {
            self.say(hub_pipe::quit());
        }

        fn say(&self, line: String) {
            self.0.borrow_mut().push(line);
        }
    }

    impl Supervisor for Fake {
        fn start(&self, _: &LaunchPlan, report: Reporter) -> Box<dyn Running> {
            let said = Rc::default();
            let player = FakePlayer {
                report,
                said: Rc::clone(&said),
            };
            self.0.borrow_mut().push(player);
            Box::new(FakeRunning(said))
        }

        fn attach(&self, _: &str, _: Reporter) -> Option<Box<dyn Running>> {
            None
        }
    }

    impl Fake {
        fn count(&self) -> usize {
            self.0.borrow().len()
        }

        /// What the latest player was told since the last time, by the names of it.
        fn told(&self) -> Vec<String> {
            let players = self.0.borrow();
            let said = players.last().unwrap().said.take();
            let name = |line: String| {
                let method = line.split("\"method\":\"").nth(1).unwrap();
                method.split('"').next().unwrap().to_string()
            };
            said.into_iter().map(name).collect()
        }

        fn report(&self, report: Report) {
            (self.0.borrow().last().unwrap().report)(report);
        }

        /// The latest player says that it plays, or has only paused.
        fn plays(&self, shown: bool, plays: bool) {
            let track = Some(hub_pipe::music::Playing {
                plays,
                ..Default::default()
            });
            let status = hub_pipe::music::Status { shown, track };
            let line = hub_pipe::line(&hub_pipe::music::Said::Status(status));
            self.report(Report::Said(line.unwrap()));
        }
    }

    fn music() -> (Rc<Fake>, Music) {
        let fake = Rc::<Fake>::default();
        (fake.clone(), Music::new(fake))
    }

    fn listening() -> Listening {
        Listening {
            plan: LaunchPlan::new("music-player"),
            opening: hub_pipe::music::Opening::default(),
        }
    }

    #[test]
    fn there_is_one_player_that_is_told_what_to_play() {
        let (fake, music) = music();
        assert!(!music.add(&[], true), "nothing plays");
        music.play("a".into(), listening());
        assert_eq!(fake.told(), ["favorites", "open"]);
        assert!(!music.add(&[], true), "not yet");
        fake.report(Report::Running {
            ticket: "one".into(),
        });
        fake.plays(true, true);
        let update = music.update();
        assert!(update.changed && update.ticket.as_deref() == Some("one"));
        assert!(music.is_shown() && music.turn().is_none());
        fake.plays(false, true);
        music.update();
        assert_eq!(music.turn(), Some(Turn::Back));
        assert!(music.add(&[], true));
        music.play("b".into(), listening());
        music.set_favorites(vec!["/a".into()]);
        assert_eq!(fake.told(), ["add", "open", "favorites"]);
        assert_eq!(fake.count(), 1);
    }

    #[test]
    fn what_a_player_did_not_hear_at_its_end_is_played_by_another_one() {
        let (fake, music) = music();
        music.play("a".into(), listening());
        fake.plays(false, true);
        music.update();
        music.stop();
        assert!(!music.add(&[], true), "it is about to end");
        music.play("b".into(), listening());
        fake.report(Report::Ended(Ended::Stopped));
        let update = music.update();
        assert_eq!(update.over.unwrap().title, "a");
        assert_eq!((fake.count(), fake.told().len()), (2, 2));
        assert_eq!(music.turn(), None, "its window is to come");
        // Not again and again.
        fake.report(Report::Ended(Ended::Crashed(11)));
        assert!(music.update().over.is_some());
        assert_eq!((fake.count(), music.turn()), (2, Some(Turn::Back)));
        assert!(music.track().is_none());
    }

    #[test]
    fn music_is_stopped_for_good() {
        let (fake, music) = music();
        music.play("a".into(), listening());
        fake.plays(false, true);
        music.update();
        music.play("b".into(), listening());
        music.stop();
        fake.report(Report::Ended(Ended::Stopped));
        assert!(music.update().changed);
        assert_eq!(fake.count(), 1);
    }

    #[test]
    fn only_music_that_played_goes_on_after_something_else() {
        let (fake, music) = music();
        music.play("a".into(), listening());
        fake.told();
        for (plays, asked) in [(true, &["pause", "play"][..]), (false, &[])] {
            fake.plays(false, plays);
            music.update();
            music.interrupt();
            fake.plays(false, false);
            music.update();
            music.resume();
            assert_eq!(fake.told(), asked);
        }
    }
}
