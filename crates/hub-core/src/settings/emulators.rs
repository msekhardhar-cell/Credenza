//! What games are played with (ADR-0041).

use std::path::Path;

use crate::emulator::{Emulator, Offer, RETROARCH, Upkeep};
use crate::library::ContentKind;
use crate::player::{GameSettings, Scope};
use crate::system::System;

use super::{Action, Browse, Input, Page, Row, SettingsPages, SettingsRequest, Step, ViewControl};

/// What is typed about an emulator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Part {
    Name,
    Arguments,
    /// The scripts before the start, after it, and after the end.
    Before,
    Started,
    Ended,
}

impl Part {
    /// Changes this of `emulator`. A name and arguments are never nothing: there is `None` then.
    fn set(self, emulator: &mut Emulator, text: Option<String>) -> Option<()> {
        let scripts = &mut emulator.scripts;
        match self {
            Part::Name => emulator.name = text?,
            Part::Arguments => emulator.arguments = text.unwrap_or_default(),
            Part::Before => scripts.before = text,
            Part::Started => scripts.started = text,
            Part::Ended => scripts.ended = text,
        }
        Some(())
    }

    fn of(self, emulator: &Emulator) -> &str {
        let scripts = &emulator.scripts;
        let script = match self {
            Part::Name => return &emulator.name,
            Part::Arguments => return &emulator.arguments,
            Part::Before => &scripts.before,
            Part::Started => &scripts.started,
            Part::Ended => &scripts.ended,
        };
        script.as_deref().unwrap_or_default()
    }
}

impl SettingsPages {
    /// The emulators there are.
    pub(super) fn emulators(&self) -> Vec<Row> {
        let retroarch = Row::new("RetroArch", Action::Open(Page::RetroArch));
        let texts = &self.texts().player;
        let added = self.preferences.emulators.iter();
        let added = added.map(|emulator| {
            let open = Action::Open(Page::Emulator(emulator.id.clone()));
            Row::new(&emulator.name, open)
        });
        let offers = self.preferences.offers.iter();
        let offers = offers.filter(|offer| self.emulator(&offer.id).is_none());
        let offers = offers.map(|offer| {
            Row::new(&offer.name, self.update(&offer.id, offer.upkeep)).value(
                match offer.upkeep.progress {
                    Some(percent) => (texts.installing)(percent),
                    None => texts.not_there.into(),
                },
            )
        });
        let add = Row::new(texts.add_emulator, Action::Browse(Browse::NewEmulator));
        std::iter::once(retroarch.value(texts.built_in))
            .chain(added)
            .chain(offers)
            .chain([add])
            .collect()
    }

    /// The ids of those on the page of emulators, in the order of the rows.
    fn listed_emulators(&self) -> impl Iterator<Item = &str> {
        let added = self.preferences.emulators.iter();
        let offers = self.preferences.offers.iter().map(|offer| &*offer.id);
        std::iter::once(RETROARCH)
            .chain(added.map(|emulator| &*emulator.id))
            .chain(offers.filter(|id| self.emulator(id).is_none()))
    }

    /// The one that has focus on the page of emulators, if that is open.
    pub(super) fn focused_emulator(&self) -> Option<String> {
        let mut pages = self.pages.iter();
        let (_, focused) = pages.find(|(page, _)| *page == Page::Emulators)?;
        self.listed_emulators().nth(*focused).map(Into::into)
    }

    /// Keeps focus there on the one with this `id`, which is somewhere else once it was installed
    /// or removed. Another one would be installed by confirming once more.
    pub(super) fn follow_emulator(&mut self, id: &str) {
        let row = self.listed_emulators().position(|listed| listed == id);
        let mut pages = self.pages.iter_mut();
        let page = pages.find(|(page, _)| *page == Page::Emulators);
        if let (Some(row), Some((_, focused))) = (row, page) {
            *focused = row;
        }
    }

    /// Installs or updates the one with this `id`, unless that goes on already.
    fn update(&self, id: &str, upkeep: Upkeep) -> Action {
        Action::Request(match upkeep.progress {
            Some(_) => SettingsRequest::Refresh,
            None => SettingsRequest::UpdateEmulator(id.into()),
        })
    }

    /// The row that does all there is to do for the emulator with this `id`: it is brought up to
    /// date, with the BIOS files it needs.
    fn update_row(&self, id: &str, upkeep: Upkeep) -> Row {
        let texts = &self.texts().player;
        let row = Row::new(texts.update, self.update(id, upkeep));
        match upkeep.progress {
            Some(percent) => row.value((texts.installing)(percent)),
            None if upkeep.lacks_bios => row.value(self.texts().bios.missing),
            None => row,
        }
    }

    /// Whether what is showing is about the emulator with this id.
    pub(crate) fn shows_emulator(&self, id: &str) -> bool {
        match self.page() {
            Page::Emulators => true,
            Page::Emulator(open) => open == id,
            Page::RetroArch => id == RETROARCH,
            _ => false,
        }
    }

    /// What is on offer, if it is.
    fn offer(&self, id: &str) -> Option<&Offer> {
        let mut offers = self.preferences.offers.iter();
        offers.find(|offer| offer.id == id)
    }

    pub(super) fn emulator(&self, id: &str) -> Option<&Emulator> {
        let mut emulators = self.preferences.emulators.iter();
        emulators.find(|emulator| emulator.id == id)
    }

    /// The one whose page is open, or below the one that is.
    fn open_emulator(&self) -> Option<&Emulator> {
        self.pages.iter().rev().find_map(|(page, _)| match page {
            Page::Emulator(id) => self.emulator(id),
            _ => None,
        })
    }

    /// Everything about the emulator with this id.
    pub(super) fn emulator_rows(&self, id: &str) -> Vec<Row> {
        let Some(emulator) = self.emulator(id) else {
            return Vec::new();
        };
        let texts = &self.texts().player;
        let text = |label: &str, part: Part| {
            let value = match part.of(emulator) {
                "" => self.texts().settings.not_set,
                value => value,
            };
            Row::new(label, Action::Open(Page::Text(Input::Emulator(part)))).value(value)
        };
        let open = Action::Request(SettingsRequest::OpenEmulator(id.into()));
        let open = Row::new(texts.open_emulator, open);
        let remove = |action| Row::new(self.texts().settings.remove, action);
        let common = [
            text(texts.arguments, Part::Arguments),
            text(texts.script_before, Part::Before),
            text(texts.script_started, Part::Started),
            text(texts.script_ended, Part::Ended),
        ];
        let offer = self.offer(id);
        if let (Some(_), Some(offer)) = (&emulator.version, offer) {
            let systems = offer.systems.iter().enumerate();
            let mut rows: Vec<_> = systems
                .map(|(index, system)| {
                    self.turns_on(*system, id, (texts.plays)(system.label()), index)
                })
                .collect();
            // Without a game there is nothing to see in what plays those for the PC.
            if offer.systems != [System::Pc] {
                rows.push(open);
            }
            rows.push(self.update_row(id, offer.upkeep));
            rows.extend(common);
            rows.push(remove(Action::Open(Page::RemoveEmulator(id.into()))));
            return rows;
        }
        let plays: Vec<_> = System::ALL
            .into_iter()
            .filter(|system| self.is_played_by(*system, id))
            .collect();
        let consoles = match &plays[..] {
            [] => self.texts().settings.not_set.into(),
            [console] => console.label().into(),
            _ => (texts.console_count)(plays.len()),
        };
        let consoles =
            Row::new(texts.consoles, Action::Open(Page::Consoles(id.into()))).value(consoles);
        let program = Row::new(texts.program, Action::Browse(Browse::Program));
        let program = program.value(emulator.program.display().to_string());
        let gone = Action::Request(SettingsRequest::RemoveEmulator {
            id: id.into(),
            with_saves: false,
        });
        let mut rows = vec![consoles, open, text(texts.name, Part::Name), program];
        rows.extend(common);
        rows.push(remove(gone));
        rows
    }

    /// The choice there is when removing one that Hub installed.
    pub(super) fn remove_emulator(&self, id: &str) -> Vec<Row> {
        let texts = &self.texts().player;
        let remove = |label: &str, with_saves| {
            let id = id.into();
            let request = SettingsRequest::RemoveEmulator { id, with_saves };
            Row::new(label, Action::Request(request))
        };
        vec![
            remove(texts.keep_saves, false),
            remove(texts.delete_saves, true),
        ]
    }

    /// Whether the emulator with this id plays what is for `system`, unless a game says otherwise.
    fn is_played_by(&self, system: System, id: &str) -> bool {
        let settings = self.preferences.players.games(&Scope::all_of(system));
        settings.emulator.as_deref() == Some(id)
    }

    /// All consoles, those with games first, to have the emulator with this id play some.
    pub(super) fn consoles(&self, id: &str) -> Vec<Row> {
        let mut systems = System::ALL;
        systems.sort_by_key(|system| !self.preferences.consoles.contains(system));
        let rows = systems.into_iter().enumerate();
        rows.map(|(index, system)| self.turns_on(system, id, system.label().into(), index))
            .collect()
    }

    /// The row at `index`, called `label`, that has the emulator with this id play `system` or not.
    fn turns_on(&self, system: System, id: &str, label: String, index: usize) -> Row {
        let is_on = self.is_played_by(system, id);
        let scope = Scope::all_of(system);
        let settings = GameSettings {
            emulator: (!is_on).then(|| id.into()),
            ..self.preferences.players.games(&scope)
        };
        let switch = SettingsRequest::Game(scope, settings);
        let step = || {
            Some(Step {
                request: switch.clone(),
                focus: index,
            })
        };
        Row {
            left: step(),
            right: step(),
            ..Row::new(label, Action::Request(switch.clone()))
        }
        .control(ViewControl::Switch(is_on))
    }

    /// What is called this, or RetroArch.
    pub(super) fn emulator_name(&self, id: &str) -> String {
        if id == RETROARCH {
            return "RetroArch".into();
        }
        self.emulator(id)
            .map_or(id, |emulator| &emulator.name)
            .into()
    }

    /// What there is to choose from to play what the menu is for.
    pub(super) fn played_by(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let own = self.preferences.players.games(&self.scopes()[0]);
        let choice = |label: &str, emulator: Option<&str>| {
            let in_use = own.emulator.as_deref() == emulator;
            let request = self.request(GameSettings {
                emulator: emulator.map(Into::into),
                ..own.clone()
            });
            Row::new(label, Action::Finish(request)).chosen(in_use)
        };
        let added = self.preferences.emulators.iter();
        let added = added.map(|emulator| choice(&emulator.name, Some(&emulator.id)));
        let retroarch = || choice(&self.emulator_name(RETROARCH), Some(RETROARCH));
        let retroarch = (!self.is_for_pc()).then(retroarch);
        std::iter::once(choice(texts.not_set, None))
            .chain(retroarch)
            .chain(added)
            .collect()
    }

    /// Adds an emulator that is this program, and shows its page.
    pub(super) fn add_emulator(&self, program: &Path) -> Action {
        let emulator = Emulator::new(program, &self.preferences.emulators);
        let page = Page::Emulator(emulator.id.clone());
        Action::Replace(page, SettingsRequest::Emulator(emulator))
    }

    /// Has the emulator whose page is below be another program.
    pub(super) fn change_program(&self, program: &Path) -> Action {
        let Some(emulator) = self.open_emulator() else {
            return Action::Finish(SettingsRequest::Refresh);
        };
        let mut emulator = emulator.clone();
        emulator.program = program.into();
        Action::Finish(SettingsRequest::Emulator(emulator))
    }

    /// This of the emulator whose page is below.
    pub(super) fn part(&self, part: Part) -> String {
        let emulator = self.open_emulator();
        emulator.map_or("", |emulator| part.of(emulator)).into()
    }

    /// Takes the text entered for this.
    pub(super) fn enter_part(&self, part: Part, text: Option<String>) -> Option<SettingsRequest> {
        let mut emulator = self.open_emulator()?.clone();
        part.set(&mut emulator, text)?;
        Some(SettingsRequest::Emulator(emulator))
    }

    /// Opens the page of emulators, from anywhere.
    pub(crate) fn show_emulators(&mut self) {
        self.reset();
        let place = |rows: Vec<Row>, page: &Page| {
            let found = rows.iter().position(|row| match &row.action {
                Action::Open(open) => open == page,
                _ => false,
            });
            found.unwrap_or(0)
        };
        let games = Page::Kind(ContentKind::Game);
        let section = place(self.sections(), &games);
        let row = place(self.rows_of(&games), &Page::Emulators);
        self.pages = vec![
            (Page::Sections, section),
            (games, row),
            (Page::Emulators, 0),
        ];
    }

    /// The settings for RetroArch that count for all games. Its cores come with Hub.
    pub(super) fn retroarch(&self) -> Vec<Row> {
        let mut rows = self.game_rows();
        rows.push(self.update_row(RETROARCH, self.preferences.retroarch));
        rows
    }
}
