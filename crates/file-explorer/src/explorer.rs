//! What the user sees and does, without the window and without touching a file: where one is, what
//! has focus, what is selected, and what is asked. What there is to do, [`Want`] says.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::folder::{Entry, arrange};
use crate::keys::Keys;
use crate::names::{is_valid, name_of, split};
use crate::press::Press;
use crate::settings::{Settings, Sort};
use crate::texts;
use crate::work::{Clash, Outcome, Task, Why};

/// Where one began.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
}

/// Where one is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum At {
    /// Where one can begin.
    Places,
    /// In the folder at `path`, come to from `place`.
    Folder { place: Place, path: PathBuf },
}

/// To look what is somewhere.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Look {
    pub at: At,
    /// What is to have focus then. Without it, that stays where it is, or is at the start.
    pub focus: Option<PathBuf>,
}

/// What there is to do for the user.
#[derive(PartialEq, Debug)]
pub enum Want {
    Leave,
    /// See [`Explorer::arrived`].
    Look(Look),
    /// Open this file.
    Open(PathBuf),
    /// See [`Explorer::over`].
    Work(Task),
    /// Stop the work there is.
    Stop,
}

/// A row of the menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Paste,
    Open,
    Select,
    SelectAll,
    Copy,
    Move,
    Rename,
    NewFolder,
    Sort,
    Hidden,
    Trash,
}

/// What is asked.
#[derive(Clone, PartialEq, Debug)]
enum Question {
    /// What to do about these names, which are here already.
    Clash(Vec<String>),
    /// Whether to delete these, as they cannot go to the trash.
    DeleteForever(Vec<PathBuf>),
    /// Whether to stop what is being done.
    Stop,
}

impl Question {
    /// Each answer, the safe one first where something would be lost.
    fn answers(&self) -> &'static [&'static str] {
        match self {
            Self::Clash(_) => &[texts::KEEP_BOTH, texts::REPLACE, texts::SKIP],
            Self::DeleteForever(_) => &[texts::CANCEL, texts::DELETE_FOREVER],
            Self::Stop => &[texts::GO_ON, texts::STOP],
        }
    }
}

/// What a name is for.
#[derive(Clone, PartialEq, Debug)]
enum Naming {
    /// This, which keeps the extension.
    File(PathBuf, OsString),
    NewFolder,
}

/// What is over the files.
#[derive(Debug)]
enum Over {
    Menu {
        rows: Vec<Row>,
        focused: usize,
    },
    Question {
        question: Question,
        focused: usize,
    },
    Name {
        naming: Naming,
        keys: Keys,
        problem: &'static str,
    },
}

/// What to copy or move, once one is where it is to go.
#[derive(Clone, PartialEq, Debug)]
struct Held {
    paths: Vec<PathBuf>,
    moves: bool,
}

pub struct Explorer {
    at: At,
    /// What there is, with what is hidden.
    all: Vec<Entry>,
    /// What is shown of that, in order.
    entries: Vec<Entry>,
    focused: usize,
    /// The first row on the screen, and how many it has.
    top: usize,
    rows: usize,
    /// What is selected. Nothing while nothing is to be, which is not the same as none.
    selected: Option<BTreeSet<PathBuf>>,
    held: Option<Held>,
    over: Option<Over>,
    /// What is being done, for what comes after it.
    working: Option<Task>,
    pub settings: Settings,
    /// Something that went wrong, until something is pressed.
    pub notice: String,
}

impl Explorer {
    pub fn new(settings: Settings) -> Self {
        Self {
            at: At::Places,
            all: Vec::new(),
            entries: Vec::new(),
            focused: 0,
            top: 0,
            rows: 1,
            selected: None,
            held: None,
            over: None,
            working: None,
            settings,
            notice: String::new(),
        }
    }

    /// Sets how many rows the screen has.
    pub fn set_rows(&mut self, rows: usize) {
        self.rows = rows.max(1);
        self.follow();
    }

    /// Shows what is where `look` was for, or says why not.
    pub fn arrived(&mut self, look: Look, found: io::Result<Vec<Entry>>) {
        let found = match found {
            Ok(found) => found,
            Err(error) => {
                if let At::Folder { path, .. } = &look.at {
                    self.notice = texts::cannot_look(&name_of(path), &error);
                    tracing::warn!(path = %path.display(), %error, "cannot look into a folder");
                }
                return;
            }
        };
        let is_other = self.at != look.at;
        let focus = look.focus.or_else(|| {
            let focused = self.entries.get(self.focused).filter(|_| !is_other);
            focused.map(|entry| entry.path.clone())
        });
        if is_other {
            self.at = look.at;
            self.focused = 0;
            self.top = 0;
            self.selected = None;
        }
        self.all = found;
        self.arrange(focus.as_deref());
    }

    /// Puts what there is in order, with `focus` in focus, or else what is there now.
    fn arrange(&mut self, focus: Option<&Path>) {
        self.entries = match self.at {
            // The order they are in has a meaning.
            At::Places => self.all.clone(),
            At::Folder { .. } => arrange(&self.all, self.settings),
        };
        let at = |path: &Path| self.entries.iter().position(|entry| entry.path == path);
        self.focused = focus.and_then(at).unwrap_or(self.focused);
        if let Some(selected) = &mut self.selected {
            selected.retain(|path| self.entries.iter().any(|entry| entry.path == *path));
        }
        self.follow();
    }

    /// Keeps what has focus on the screen, with a row beside it to see that there is more.
    fn follow(&mut self) {
        let last = self.entries.len().saturating_sub(1);
        self.focused = self.focused.min(last);
        let beside = usize::from(self.rows > 2);
        let lowest = (self.focused + beside).min(last) + 1;
        self.top = self
            .top
            .max(lowest.saturating_sub(self.rows))
            .min(self.focused.saturating_sub(beside))
            .min((last + 1).saturating_sub(self.rows));
    }

    /// To look again where one is.
    pub fn again(&self) -> Look {
        Look {
            at: self.at.clone(),
            focus: None,
        }
    }

    pub fn is_at_places(&self) -> bool {
        self.at == At::Places
    }

    /// Does what `press` means now.
    pub fn press(&mut self, press: Press) -> Option<Want> {
        self.notice.clear();
        match self.over.take() {
            Some(Over::Menu { rows, focused }) => self.press_menu(press, rows, focused),
            Some(Over::Question { question, focused }) => {
                self.press_question(press, question, focused)
            }
            Some(Over::Name {
                naming,
                mut keys,
                problem,
            }) => {
                if press == Press::Back {
                    return None;
                }
                let before = keys.text.clone();
                let is_done = keys.press(press);
                let problem = if keys.text == before { problem } else { "" };
                self.over = Some(Over::Name {
                    naming,
                    keys,
                    problem,
                });
                if is_done { self.submit() } else { None }
            }
            None if self.working.is_some() => {
                if matches!(press, Press::Confirm | Press::Back | Press::Pick(_)) {
                    self.ask(Question::Stop);
                }
                None
            }
            None => self.press_files(press),
        }
    }

    fn press_files(&mut self, press: Press) -> Option<Want> {
        let last = self.entries.len().saturating_sub(1);
        match press {
            Press::Up => self.focused = self.focused.saturating_sub(1),
            Press::Down => self.focused += 1,
            Press::PageUp => self.focused = self.focused.saturating_sub(self.rows),
            Press::PageDown => self.focused += self.rows,
            Press::First => self.focused = 0,
            Press::Last => self.focused = last,
            Press::Pick(index) if index != self.focused => self.focused = index,
            Press::Confirm | Press::Pick(_) => return self.confirm(),
            Press::Back if self.selected.is_some() => self.selected = None,
            Press::Back => return Some(self.up()),
            Press::Menu if !self.is_at_places() => {
                let rows = self.menu();
                self.over = Some(Over::Menu { rows, focused: 0 });
            }
            Press::Menu | Press::Left | Press::Right | Press::Erase | Press::Done => {}
        }
        self.follow();
        None
    }

    /// Opens what has focus, or selects it while that is what one does.
    fn confirm(&mut self) -> Option<Want> {
        let entry = self.entries.get(self.focused)?;
        if let Some(selected) = &mut self.selected {
            if !selected.remove(&entry.path) {
                selected.insert(entry.path.clone());
            }
            return None;
        }
        Some(self.open(entry))
    }

    fn open(&self, entry: &Entry) -> Want {
        if !entry.is_folder() {
            return Want::Open(entry.path.clone());
        }
        let place = match &self.at {
            At::Places => Place {
                name: entry.name.clone(),
                path: entry.path.clone(),
            },
            At::Folder { place, .. } => place.clone(),
        };
        let path = entry.path.clone();
        Want::Look(Look {
            at: At::Folder { place, path },
            focus: None,
        })
    }

    /// To where one came from.
    fn up(&self) -> Want {
        let At::Folder { place, path } = &self.at else {
            return Want::Leave;
        };
        let above = path.parent().filter(|_| *path != place.path);
        Want::Look(Look {
            at: above.map_or(At::Places, |above| At::Folder {
                place: place.clone(),
                path: above.into(),
            }),
            focus: Some(path.clone()),
        })
    }

    /// What can be done here.
    fn menu(&self) -> Vec<Row> {
        let is_one = !self.entries.is_empty();
        if let Some(selected) = &self.selected {
            let any = !selected.is_empty();
            let rows = [
                (Row::Copy, any),
                (Row::Move, any),
                (Row::SelectAll, selected.len() < self.entries.len()),
                (Row::Trash, any),
            ];
            return keep(&rows);
        }
        keep(&[
            (Row::Paste, self.held.is_some()),
            (Row::Open, is_one),
            (Row::Select, is_one),
            (Row::Copy, is_one),
            (Row::Move, is_one),
            (Row::Rename, is_one),
            (Row::NewFolder, true),
            (Row::Sort, true),
            (Row::Hidden, true),
            (Row::Trash, is_one),
        ])
    }

    fn press_menu(&mut self, press: Press, rows: Vec<Row>, mut focused: usize) -> Option<Want> {
        let last = rows.len().saturating_sub(1);
        match press {
            Press::Up => focused = focused.checked_sub(1).unwrap_or(last),
            Press::Down => focused = if focused < last { focused + 1 } else { 0 },
            Press::PageUp | Press::First => focused = 0,
            Press::PageDown | Press::Last => focused = last,
            Press::Back | Press::Menu => return None,
            Press::Pick(index) => focused = index.min(last),
            Press::Confirm | Press::Left | Press::Right | Press::Erase | Press::Done => {}
        }
        let row = *rows.get(focused)?;
        let ahead = press != Press::Left;
        let acts = match press {
            Press::Confirm | Press::Pick(_) => true,
            Press::Left | Press::Right => matches!(row, Row::Sort | Row::Hidden),
            _ => false,
        };
        // These change something that the row shows, so it stays.
        if !acts || matches!(row, Row::Sort | Row::Hidden) {
            self.over = Some(Over::Menu { rows, focused });
        }
        if acts { self.act(row, ahead) } else { None }
    }

    fn act(&mut self, row: Row, ahead: bool) -> Option<Want> {
        match row {
            Row::Paste => return self.paste(),
            Row::Open => return self.confirm(),
            Row::Select => self.selected = Some(self.chosen().into_iter().collect()),
            Row::SelectAll => {
                let all = self.entries.iter().map(|entry| entry.path.clone());
                self.selected = Some(all.collect());
            }
            Row::Copy | Row::Move => {
                self.held = Some(Held {
                    paths: self.chosen(),
                    moves: row == Row::Move,
                });
                self.selected = None;
            }
            Row::Rename => {
                let entry = self.entries.get(self.focused)?;
                let name = entry.path.file_name()?;
                let (stem, extension) = split(name, entry.is_folder());
                let naming = Naming::File(entry.path.clone(), extension);
                self.ask_name(naming, stem.to_string_lossy().into_owned());
            }
            Row::NewFolder => self.ask_name(Naming::NewFolder, String::new()),
            Row::Sort | Row::Hidden => {
                if row == Row::Sort {
                    self.settings.sort = self.settings.sort.step(ahead);
                } else {
                    self.settings.hidden = !self.settings.hidden;
                }
                let focus = self.entries.get(self.focused);
                let focus = focus.map(|entry| entry.path.clone());
                self.arrange(focus.as_deref());
            }
            Row::Trash => return Some(self.work(Task::Trash(self.chosen()))),
        }
        None
    }

    /// What is selected, or else what has focus.
    fn chosen(&self) -> Vec<PathBuf> {
        let focused = self.entries.get(self.focused);
        match &self.selected {
            // In the order they are shown.
            Some(selected) => {
                let paths = self.entries.iter().map(|entry| entry.path.clone());
                paths.filter(|path| selected.contains(path)).collect()
            }
            None => focused
                .map(|entry| entry.path.clone())
                .into_iter()
                .collect(),
        }
    }

    /// Copies or moves here what is held, or asks first about what is here already.
    fn paste(&mut self) -> Option<Want> {
        let held = self.held.as_ref()?;
        let At::Folder { path: here, .. } = &self.at else {
            return None;
        };
        let from_elsewhere = held.paths.iter().filter(|path| path.parent() != Some(here));
        let names = from_elsewhere.filter_map(|path| path.file_name());
        let is_here = |name: &OsString| {
            let mut all = self.all.iter();
            all.any(|entry| entry.path.file_name() == Some(name))
        };
        let taken = names.map(OsString::from).filter(is_here);
        let taken: Vec<_> = taken
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        if taken.is_empty() {
            return self.transfer(Clash::KeepBoth);
        }
        self.ask(Question::Clash(taken));
        None
    }

    fn transfer(&mut self, clash: Clash) -> Option<Want> {
        let held = self.held.take()?;
        let At::Folder { path: into, .. } = &self.at else {
            return None;
        };
        let task = Task::Transfer {
            paths: held.paths,
            into: into.clone(),
            moves: held.moves,
            clash,
        };
        Some(self.work(task))
    }

    fn work(&mut self, task: Task) -> Want {
        self.selected = None;
        self.working = Some(task.clone());
        Want::Work(task)
    }

    fn ask(&mut self, question: Question) {
        self.over = Some(Over::Question {
            question,
            focused: 0,
        });
    }

    fn press_question(
        &mut self,
        press: Press,
        question: Question,
        mut focused: usize,
    ) -> Option<Want> {
        let last = question.answers().len() - 1;
        let answer = match press {
            Press::Left | Press::Up => {
                focused = focused.saturating_sub(1);
                None
            }
            Press::Right | Press::Down => {
                focused = (focused + 1).min(last);
                None
            }
            Press::Back => return None,
            Press::Confirm => Some(focused),
            Press::Pick(index) => Some(index.min(last)),
            _ => None,
        };
        let Some(answer) = answer else {
            self.over = Some(Over::Question { question, focused });
            return None;
        };
        match (question, answer) {
            (Question::Clash(_), 0) => self.transfer(Clash::KeepBoth),
            (Question::Clash(_), 1) => self.transfer(Clash::Replace),
            (Question::Clash(_), _) => self.transfer(Clash::Skip),
            (Question::DeleteForever(paths), 1) => Some(self.work(Task::Delete(paths))),
            (Question::Stop, 1) if self.working.is_some() => Some(Want::Stop),
            _ => None,
        }
    }

    fn ask_name(&mut self, naming: Naming, text: String) {
        self.over = Some(Over::Name {
            naming,
            keys: Keys::new(text),
            problem: "",
        });
    }

    /// Takes a name that was typed on a keyboard so far.
    pub fn typed(&mut self, text: &str) {
        if let Some(Over::Name { keys, problem, .. }) = &mut self.over {
            keys.text = text.into();
            *problem = "";
        }
    }

    /// Uses the name as it is now, or says what is wrong with it.
    pub fn submit(&mut self) -> Option<Want> {
        let Some(Over::Name {
            naming,
            keys,
            problem,
        }) = &mut self.over
        else {
            return None;
        };
        let text = keys.text.trim();
        let mut name = OsString::from(text);
        if let Naming::File(_, extension) = naming {
            name.push(&*extension);
        }
        if !is_valid(text) {
            *problem = texts::NAME_IS_IMPOSSIBLE;
            return None;
        }
        let task = match (&*naming, &self.at) {
            (Naming::File(path, _), _) if path.file_name() == Some(&name) => {
                self.over = None;
                return None;
            }
            (Naming::File(path, _), _) => Task::Rename(path.clone(), name.clone()),
            (Naming::NewFolder, At::Folder { path, .. }) => {
                Task::NewFolder(path.clone(), name.clone())
            }
            (Naming::NewFolder, At::Places) => return None,
        };
        let mut others = self.all.iter();
        if others.any(|other| other.path.file_name() == Some(&name)) {
            *problem = texts::NAME_IS_TAKEN;
            return None;
        }
        self.over = None;
        Some(self.work(task))
    }

    /// Takes in what came of the work, and returns where to look for it.
    pub fn over(&mut self, mut outcome: Outcome) -> Look {
        let task = self.working.take();
        // There is nothing to stop any more.
        if matches!(
            &self.over,
            Some(Over::Question {
                question: Question::Stop,
                ..
            })
        ) {
            self.over = None;
        }
        if let Some(Task::Trash(_)) = task {
            let (untaken, failed) = std::mem::take(&mut outcome.failed)
                .into_iter()
                .partition(|(_, why)| matches!(why, Why::Trash(_)));
            outcome.failed = failed;
            let untaken: Vec<(PathBuf, Why)> = untaken;
            if !untaken.is_empty() {
                let paths = untaken.into_iter().map(|(path, _)| path);
                self.ask(Question::DeleteForever(paths.collect()));
            }
        }
        self.notice = texts::trouble(&outcome).unwrap_or_default();
        Look {
            at: self.at.clone(),
            focus: outcome.made.into_iter().next(),
        }
    }

    /// Asks whether to stop, if anything is being done. Returns whether it is.
    pub fn asks_to_stop(&mut self) -> bool {
        if self.working.is_some() {
            self.ask(Question::Stop);
        }
        self.working.is_some()
    }

    /// What is being done.
    pub fn working(&self) -> Option<&Task> {
        self.working.as_ref()
    }

    /// The rows on the screen, and how many there are.
    pub fn shown(&self) -> (Range<usize>, usize) {
        let count = self.entries.len();
        (self.top..(self.top + self.rows).min(count), count)
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn focused(&self) -> usize {
        self.focused
    }

    /// Whether this is selected, or nothing if that is not what one does.
    pub fn is_selected(&self, entry: &Entry) -> Option<bool> {
        let selected = self.selected.as_ref();
        selected.map(|selected| selected.contains(&entry.path))
    }

    /// Where one is, from the place on.
    pub fn title(&self) -> String {
        let At::Folder { place, path } = &self.at else {
            return texts::TITLE.into();
        };
        let below = path
            .strip_prefix(&place.path)
            .into_iter()
            .flat_map(Path::iter);
        let below = below.map(|name| name.to_string_lossy().into_owned());
        let names: Vec<_> = std::iter::once(place.name.clone()).chain(below).collect();
        names.join(" › ")
    }

    /// What is selected or held, in a few words.
    pub fn status(&self) -> String {
        match (&self.selected, &self.held) {
            (Some(selected), _) => texts::selected(selected.len()),
            (None, Some(held)) => texts::held(&held.paths, held.moves),
            (None, None) => String::new(),
        }
    }

    /// The menu, if it is open: its rows with their labels and values, and which has focus.
    pub fn shown_menu(&self) -> Option<(Vec<(String, &'static str)>, usize)> {
        let Some(Over::Menu { rows, focused }) = &self.over else {
            return None;
        };
        let rows = rows.iter().map(|row| (self.label(*row), self.value(*row)));
        Some((rows.collect(), *focused))
    }

    /// What the menu is about.
    pub fn menu_title(&self) -> String {
        match &self.selected {
            Some(selected) => texts::selected(selected.len()),
            None => {
                let focused = self.entries.get(self.focused);
                focused.map_or_else(|| self.title(), |entry| entry.name.clone())
            }
        }
    }

    fn label(&self, row: Row) -> String {
        let label = match row {
            Row::Paste => {
                let held = self.held.as_ref();
                return held.map_or_else(String::new, |held| texts::paste(&held.paths, held.moves));
            }
            Row::Open => texts::OPEN,
            Row::Select => texts::SELECT,
            Row::SelectAll => texts::SELECT_ALL,
            Row::Copy => texts::COPY,
            Row::Move => texts::MOVE,
            Row::Rename => texts::RENAME,
            Row::NewFolder => texts::NEW_FOLDER,
            Row::Sort => texts::SORT,
            Row::Hidden => texts::HIDDEN,
            Row::Trash => texts::TRASH,
        };
        label.into()
    }

    fn value(&self, row: Row) -> &'static str {
        match row {
            Row::Sort => match self.settings.sort {
                Sort::Name => texts::BY_NAME,
                Sort::Newest => texts::NEWEST,
                Sort::Largest => texts::LARGEST,
            },
            Row::Hidden if self.settings.hidden => texts::ON,
            Row::Hidden => texts::OFF,
            _ => "",
        }
    }

    /// The question, if there is one: its text, the answers, and which has focus.
    pub fn shown_question(&self) -> Option<(String, &'static [&'static str], usize)> {
        let Some(Over::Question { question, focused }) = &self.over else {
            return None;
        };
        let text = match question {
            Question::Clash(names) => {
                let held = self.held.as_ref().map_or(0, |held| held.paths.len());
                texts::already_here(names, held)
            }
            Question::DeleteForever(paths) => texts::no_trash(paths),
            Question::Stop => texts::STOP_THIS.into(),
        };
        Some((text, question.answers(), *focused))
    }

    /// The name being written, if one is: what it is for, the keys with the text, what comes
    /// after that, and what is wrong with it.
    pub fn shown_name(&self) -> Option<(&'static str, &Keys, String, &'static str)> {
        let Some(Over::Name {
            naming,
            keys,
            problem,
        }) = &self.over
        else {
            return None;
        };
        let (heading, extension) = match naming {
            Naming::File(_, extension) => (texts::RENAME, extension.to_string_lossy().into_owned()),
            Naming::NewFolder => (texts::NEW_FOLDER, String::new()),
        };
        Some((heading, keys, extension, problem))
    }
}

/// Those of the `rows` that are to be there.
fn keep(rows: &[(Row, bool)]) -> Vec<Row> {
    let rows = rows.iter().filter(|(_, is_there)| *is_there);
    rows.map(|(row, _)| *row).collect()
}

#[cfg(test)]
mod tests {
    use Press::{Back, Confirm, Down, Left, Menu, Right, Up};

    use super::*;
    use crate::folder::Kind;

    fn entry(path: &str) -> Entry {
        let kind = if path.contains('.') {
            Kind::File
        } else {
            Kind::Folder
        };
        Entry::place(name_of(Path::new(path)), path.into(), kind)
    }

    fn folder(place: &str, path: &str) -> At {
        At::Folder {
            place: Place {
                name: "Home".into(),
                path: place.into(),
            },
            path: path.into(),
        }
    }

    /// In `/h/in`, with some files.
    fn explorer() -> Explorer {
        let mut explorer = Explorer::new(Settings::default());
        explorer.set_rows(10);
        show(
            &mut explorer,
            folder("/h", "/h/in"),
            &["a", "b.txt", "c.txt", ".d.txt"],
        );
        explorer
    }

    fn show(explorer: &mut Explorer, at: At, names: &[&str]) {
        let At::Folder { path, .. } = &at else {
            panic!("not a folder")
        };
        let entries = names
            .iter()
            .map(|name| entry(path.join(name).to_str().unwrap()));
        let entries = entries.collect();
        explorer.arrived(Look { at, focus: None }, Ok(entries));
    }

    fn press(explorer: &mut Explorer, presses: &[Press]) -> Option<Want> {
        let wants = presses.iter().map(|press| explorer.press(*press));
        wants.last().flatten()
    }

    /// Chooses the row of the menu that is called `label`.
    fn choose(explorer: &mut Explorer, label: &str) -> Option<Want> {
        explorer.press(Menu);
        let (rows, _) = explorer.shown_menu().unwrap();
        let labels: Vec<_> = rows.iter().map(|(label, _)| &**label).collect();
        let at = labels.iter().position(|other| *other == label);
        let at = at.unwrap_or_else(|| panic!("no {label} in {labels:?}"));
        press(explorer, &vec![Down; at]);
        explorer.press(Confirm)
    }

    fn focused(explorer: &Explorer) -> &str {
        &explorer.entries()[explorer.focused()].name
    }

    #[test]
    fn one_goes_in_and_comes_back_to_where_one_was() {
        let mut explorer = Explorer::new(Settings::default());
        let places = vec![
            entry("/x"),
            Entry::place("Home".into(), "/h".into(), Kind::Home),
        ];
        let look = explorer.again();
        explorer.arrived(look, Ok(places.clone()));
        assert_eq!(explorer.press(Back), Some(Want::Leave));
        let Some(Want::Look(look)) = press(&mut explorer, &[Down, Confirm]) else {
            panic!("not opened")
        };
        assert_eq!(look.at, folder("/h", "/h"));
        explorer.arrived(look, Ok(vec![entry("/h/a"), entry("/h/in")]));
        let Some(Want::Look(look)) = press(&mut explorer, &[Down, Confirm]) else {
            panic!("not opened")
        };
        assert_eq!(look.at, folder("/h", "/h/in"));
        explorer.arrived(look, Ok(vec![entry("/h/in/f.txt")]));
        assert_eq!(explorer.title(), "Home › in");
        let file = Want::Open("/h/in/f.txt".into());
        assert_eq!(explorer.press(Confirm), Some(file));
        let Some(Want::Look(look)) = explorer.press(Back) else {
            panic!("not left")
        };
        explorer.arrived(look, Ok(vec![entry("/h/a"), entry("/h/in")]));
        assert_eq!(focused(&explorer), "in");
        let Some(Want::Look(look)) = explorer.press(Back) else {
            panic!("not left")
        };
        assert_eq!(look.at, At::Places, "nothing is above a place");
        explorer.arrived(look, Ok(places));
        assert_eq!(focused(&explorer), "Home");
    }

    #[test]
    fn what_cannot_be_looked_into_is_not_gone_into() {
        let mut explorer = explorer();
        let Some(Want::Look(look)) = explorer.press(Confirm) else {
            panic!("not opened")
        };
        explorer.arrived(look, Err(io::ErrorKind::PermissionDenied.into()));
        assert_eq!((&*explorer.title(), focused(&explorer)), ("Home › in", "a"));
        assert!(explorer.notice.contains("“a”"));
        explorer.press(Down);
        assert!(explorer.notice.is_empty());
    }

    #[test]
    fn what_has_focus_is_always_on_the_screen() {
        let names: Vec<_> = (0..50).map(|number| format!("{number}.txt")).collect();
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        let mut explorer = explorer();
        show(&mut explorer, folder("/h", "/h/many"), &names);
        for step in [
            Down,
            Press::PageDown,
            Up,
            Press::Last,
            Press::PageUp,
            Press::First,
        ] {
            for _ in 0..60 {
                explorer.press(step);
                let (shown, count) = explorer.shown();
                assert!(
                    shown.contains(&explorer.focused()) && shown.len() == 10,
                    "{shown:?}"
                );
                assert_eq!(count, 50);
            }
        }
        explorer.press(Press::Last);
        explorer.set_rows(1);
        assert_eq!(explorer.shown().0, 49..50);
        show(&mut explorer, folder("/h", "/h/none"), &[]);
        assert_eq!(
            (explorer.shown(), explorer.press(Confirm)),
            ((0..0, 0), None)
        );
    }

    #[test]
    fn several_are_copied_to_where_one_goes() {
        let mut explorer = explorer();
        explorer.press(Down);
        assert_eq!(choose(&mut explorer, texts::SELECT), None);
        press(&mut explorer, &[Down, Confirm]);
        assert_eq!(explorer.status(), "2 selected");
        assert_eq!(choose(&mut explorer, texts::COPY), None);
        assert_eq!(explorer.status(), "Copy 2 items");
        show(&mut explorer, folder("/h", "/h/to"), &["x.txt"]);
        let paths = vec!["/h/in/b.txt".into(), "/h/in/c.txt".into()];
        let task = Task::Transfer {
            paths,
            into: "/h/to".into(),
            moves: false,
            clash: Clash::KeepBoth,
        };
        let want = choose(&mut explorer, "Copy 2 items here");
        assert_eq!(want, Some(Want::Work(task)));
        // Nothing else happens meanwhile, but it can be stopped.
        assert_eq!(press(&mut explorer, &[Down, Menu, Back]), None);
        assert_eq!(explorer.shown_question().unwrap().0, texts::STOP_THIS);
        assert_eq!(
            press(&mut explorer, &[Confirm, Back, Right, Confirm]),
            Some(Want::Stop)
        );
        let look = explorer.over(Outcome {
            made: vec!["/h/to/b.txt".into()],
            ..Outcome::default()
        });
        let there = ["/h/to/a.txt", "/h/to/b.txt"].map(entry);
        explorer.arrived(look, Ok(there.into()));
        assert_eq!((focused(&explorer), &*explorer.status()), ("b.txt", ""));
    }

    #[test]
    fn names_that_are_taken_are_asked_about() {
        let mut explorer = explorer();
        press(&mut explorer, &[Down]);
        choose(&mut explorer, texts::MOVE);
        show(&mut explorer, folder("/h", "/h/to"), &["b.txt"]);
        assert_eq!(choose(&mut explorer, "Move “b.txt” here"), None);
        assert_eq!(
            explorer.shown_question().unwrap().0,
            "“b.txt” is already here"
        );
        explorer.press(Back);
        assert_eq!(explorer.status(), "Move “b.txt”", "it is still to be moved");
        choose(&mut explorer, "Move “b.txt” here");
        let want = press(&mut explorer, &[Right, Confirm]);
        let is_replaced = |want| {
            let Some(Want::Work(Task::Transfer { clash, moves, .. })) = want else {
                return false;
            };
            moves && clash == Clash::Replace
        };
        assert!(is_replaced(want));
    }

    #[test]
    fn deleting_for_good_has_to_be_wanted() {
        let mut explorer = explorer();
        press(&mut explorer, &[Down]);
        let paths = vec![PathBuf::from("/h/in/b.txt")];
        let want = choose(&mut explorer, texts::TRASH);
        assert_eq!(want, Some(Want::Work(Task::Trash(paths.clone()))));
        let failed = || Outcome {
            failed: vec![(paths[0].clone(), Why::Trash("there is none".into()))],
            ..Outcome::default()
        };
        explorer.over(failed());
        assert!(explorer.notice.is_empty());
        assert_eq!(explorer.press(Confirm), None, "the first answer is safe");
        assert!(explorer.shown_question().is_none());
        choose(&mut explorer, texts::TRASH);
        explorer.over(failed());
        let want = press(&mut explorer, &[Right, Confirm]);
        assert_eq!(want, Some(Want::Work(Task::Delete(paths))));
    }

    #[test]
    fn a_name_keeps_its_extension() {
        let mut explorer = explorer();
        press(&mut explorer, &[Down]);
        choose(&mut explorer, texts::RENAME);
        let (_, keys, extension, _) = explorer.shown_name().unwrap();
        assert_eq!((&*keys.text, &*extension), ("b", ".txt"));
        for (name, problem) in [
            ("c", texts::NAME_IS_TAKEN),
            (".d", texts::NAME_IS_TAKEN),
            ("x/y", texts::NAME_IS_IMPOSSIBLE),
            (" ", texts::NAME_IS_IMPOSSIBLE),
        ] {
            explorer.typed(name);
            assert_eq!(
                (explorer.submit(), explorer.shown_name().unwrap().3),
                (None, problem)
            );
        }
        explorer.typed("new ");
        assert!(explorer.shown_name().unwrap().3.is_empty());
        let task = Task::Rename("/h/in/b.txt".into(), "new.txt".into());
        assert_eq!(explorer.submit(), Some(Want::Work(task)));
        explorer.over(Outcome::default());
        // The same name is nothing to do.
        choose(&mut explorer, texts::RENAME);
        assert_eq!(
            (explorer.submit(), explorer.shown_name().is_none()),
            (None, true)
        );
        choose(&mut explorer, texts::NEW_FOLDER);
        explorer.typed("Games 1.5");
        let task = Task::NewFolder("/h/in".into(), "Games 1.5".into());
        assert_eq!(explorer.submit(), Some(Want::Work(task)));
    }

    #[test]
    fn settings_change_in_the_menu() {
        let mut explorer = explorer();
        press(&mut explorer, &[Press::Last]);
        choose(&mut explorer, texts::HIDDEN);
        assert!(explorer.settings.hidden && explorer.shown_menu().is_some());
        assert_eq!((explorer.entries().len(), focused(&explorer)), (4, "c.txt"));
        press(&mut explorer, &[Left, Up, Right]);
        assert!(!explorer.settings.hidden);
        assert_eq!(explorer.settings.sort, Sort::Newest);
        press(&mut explorer, &[Left, Back]);
        assert_eq!(explorer.settings, Settings::default());
        assert!(explorer.shown_menu().is_none());
    }

    #[test]
    fn what_is_gone_is_not_selected_any_more() {
        let mut explorer = explorer();
        choose(&mut explorer, texts::SELECT);
        choose(&mut explorer, texts::SELECT_ALL);
        assert_eq!(explorer.status(), "3 selected");
        let look = explorer.again();
        explorer.arrived(look, Ok(vec![entry("/h/in/c.txt")]));
        assert_eq!(
            (&*explorer.status(), focused(&explorer)),
            ("1 selected", "c.txt")
        );
        assert_eq!(explorer.press(Back), None, "that ends selecting");
        assert!(matches!(explorer.press(Back), Some(Want::Look(_))));
    }
}
