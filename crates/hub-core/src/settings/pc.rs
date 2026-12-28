//! The games for the PC (ADR-0079).

use std::path::Path;

use crate::pc::PcGame;

use super::{Action, Browse, Input, Page, Row, SettingsPages, SettingsRequest};

impl SettingsPages {
    /// The games there are.
    pub(super) fn pc_games(&self) -> Vec<Row> {
        let games = self.preferences.pc_games.iter().map(|game| {
            let name = game.program.file_stem();
            let name = name.unwrap_or(game.program.as_os_str());
            let open = Action::Open(Page::PcGame(game.program.clone()));
            Row::new(name.to_string_lossy(), open).value(game.program.display().to_string())
        });
        let add = Action::Browse(Browse::NewPcGame);
        let add = Row::new(self.texts().player.add_pc_game, add);
        games.chain([add]).collect()
    }

    /// Everything about the game that is this `program`. What it is called and looks like is
    /// changed in its menu, as for every other game.
    pub(super) fn pc_game_rows(&self, program: &Path) -> Vec<Row> {
        let texts = self.texts();
        let mut games = self.preferences.pc_games.iter();
        let Some(game) = games.find(|game| game.program == program) else {
            return Vec::new();
        };
        let arguments = match &*game.arguments {
            "" => texts.settings.not_set,
            arguments => arguments,
        };
        let mut others = self.preferences.pc_games.clone();
        others.retain(|other| other.program != program);
        let change = Action::Browse(Browse::PcProgram);
        let enter = Action::Open(Page::Text(Input::PcArguments));
        let remove = Action::Request(SettingsRequest::PcGames(others));
        vec![
            Row::new(texts.player.program, change).value(program.display().to_string()),
            Row::new(texts.player.arguments, enter).value(arguments),
            Row::new(texts.settings.remove, remove),
        ]
    }

    /// Adds the game that is this program, and shows its page. If it is there, only that.
    pub(super) fn add_pc_game(&self, program: &Path) -> Action {
        let mut games = self.preferences.pc_games.clone();
        if !games.iter().any(|game| game.program == program) {
            games.push(PcGame {
                program: program.into(),
                arguments: String::new(),
            });
        }
        let page = Page::PcGame(program.into());
        Action::Replace(page, SettingsRequest::PcGames(games))
    }

    /// Has the game whose page is below be another program.
    pub(super) fn change_pc_program(&self, program: &Path) -> Action {
        let is_there = self.preferences.pc_games.iter();
        let is_there = { is_there }.any(|game| game.program == program);
        let changed = self.change_pc_game(|game| game.program = program.into());
        let changed = changed.filter(|_| !is_there);
        Action::Finish(changed.unwrap_or(SettingsRequest::Refresh))
    }

    /// What the game whose page is below is started with.
    pub(super) fn pc_arguments(&self) -> String {
        let game = self.open_pc_game();
        game.map_or_else(String::new, |game| game.arguments.clone())
    }

    /// Takes the text entered for that.
    pub(super) fn enter_pc_arguments(&self, text: Option<String>) -> Option<SettingsRequest> {
        self.change_pc_game(|game| game.arguments = text.unwrap_or_default())
    }

    fn open_pc_game(&self) -> Option<&PcGame> {
        let program = self.pages.iter().rev().find_map(|(page, _)| match page {
            Page::PcGame(program) => Some(program),
            _ => None,
        })?;
        let mut games = self.preferences.pc_games.iter();
        games.find(|game| game.program == *program)
    }

    fn change_pc_game(&self, change: impl FnOnce(&mut PcGame)) -> Option<SettingsRequest> {
        let open = self.open_pc_game()?;
        let mut games = self.preferences.pc_games.clone();
        change(games.iter_mut().find(|game| *game == open)?);
        Some(SettingsRequest::PcGames(games))
    }
}
