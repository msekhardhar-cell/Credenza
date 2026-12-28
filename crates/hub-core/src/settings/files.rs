//! Choosing folders and files.

use std::path::PathBuf;

use crate::asking::BiosQuestion;
use crate::edits::Field;
use crate::library::ContentKind;
use crate::music::{Music, MusicPlace};
use crate::player::Shader;

use super::{
    Action, Files, FolderUse, Listing, Page, Row, SettingsPages, SettingsRequest, ViewIcon,
};

/// What a file or folder is chosen for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Browse {
    /// To add it to those for a use.
    Folder(FolderUse),
    /// As the shader for games.
    Shader,
    /// As an image of the item the menu is for.
    Image(Field),
    /// Background music for a place: a file or a folder.
    Music(MusicPlace),
    /// A program that is a new emulator.
    NewEmulator,
    /// The program of the emulator whose page is below.
    Program,
    /// A program that is a new game for the PC.
    NewPcGame,
    /// The program of the game whose page is below.
    PcProgram,
    /// A folder with BIOS files that are missing.
    Bios,
}

impl Browse {
    pub(super) fn files(self) -> Files {
        match self {
            Browse::Folder(_) | Browse::Bios => Files::None,
            Browse::Shader => Files::Shaders,
            Browse::Image(_) => Files::Images,
            Browse::Music(_) => Files::Music,
            Browse::NewEmulator | Browse::Program | Browse::NewPcGame | Browse::PcProgram => {
                Files::Programs
            }
        }
    }
}

impl SettingsPages {
    /// Shows a folder in the file browser. Focus is on the folder just left, or
    /// else on the first one inside.
    pub(crate) fn set_listing(&mut self, listing: Listing) {
        let Page::Browse(_) = self.page() else { return };
        let left = std::mem::replace(&mut self.listing, listing).path;
        let folders = &self.listing.folders;
        let folder = folders.iter().position(|folder| *folder == left);
        let listed = folders.len() + self.listing.files.len();
        let above = self.rows().len() - listed;
        self.focus(if listed == 0 {
            0
        } else {
            above + folder.unwrap_or(0)
        });
    }

    /// Has a folder chosen for what is asked in `question`. If that `is_apart`, there is nothing
    /// else to see, as in a menu of its own.
    pub(crate) fn choose_bios_folder(&mut self, question: BiosQuestion, is_apart: bool) {
        if is_apart {
            self.reset();
        }
        self.is_apart = is_apart;
        self.bios = Some(question);
        self.pages.push((Page::Browse(Browse::Bios), 0));
        self.listing = Listing::default();
    }

    /// Whether a folder was all there was to choose, and that is done.
    pub(crate) fn is_over(&self) -> bool {
        self.is_apart && self.pages.len() == 1
    }

    /// The folders for `of`.
    pub(super) fn paths(&self, of: FolderUse) -> &[PathBuf] {
        let mut folders = self.preferences.folders.iter();
        let folders = folders.find(|folders| folders.of == of);
        folders.map_or(&[], |folders| &folders.paths)
    }

    pub(super) fn folders(&self, of: FolderUse) -> Vec<Row> {
        let texts = &self.texts().settings;
        let paths = self.paths(of);
        let scanned = paths.iter().map(|path| {
            let mut others = paths.to_vec();
            others.retain(|other| other != path);
            let remove = SettingsRequest::Folders(of, Some(others));
            let remove = Action::Request(remove);
            Row::new(path.display().to_string(), remove).value(texts.remove)
        });
        let default = Action::Request(SettingsRequest::Folders(of, None));
        let add = Row::new(texts.add_folder, Action::Browse(Browse::Folder(of)));
        let default = Row::new(texts.default_folders, default);
        // What else is known about games is from RetroArch.
        let more = match of {
            FolderUse::Content(ContentKind::Game) => vec![
                self.folders_row(texts.playlists, FolderUse::Playlists),
                self.folders_row(texts.thumbnails, FolderUse::Thumbnails),
            ],
            _ => Vec::new(),
        };
        scanned.chain([add, default]).chain(more).collect()
    }

    pub(super) fn browse(&self, of: Browse) -> Vec<Row> {
        let texts = &self.texts().settings;
        let Listing {
            path,
            parent,
            folders,
            files,
        } = &self.listing;
        let mut rows = match of {
            Browse::Shader => self.shader_rows(),
            _ => Vec::new(),
        };
        if let Browse::Music(place) = of
            && !path.as_os_str().is_empty()
        {
            let music = Music::Own(path.clone());
            let choose = Action::Finish(SettingsRequest::Music(place, music));
            rows.push(Row::new(texts.use_this_folder, choose));
        }
        if let Browse::Folder(of) = of
            && !path.as_os_str().is_empty()
        {
            let mut paths = self.paths(of).to_vec();
            let add = if paths.contains(path) {
                Action::Refuse(texts.already_added.into())
            } else {
                paths.push(path.clone());
                Action::Finish(SettingsRequest::Folders(of, Some(paths)))
            };
            rows.push(Row::new(texts.add_this_folder, add));
        }
        if let (Browse::Bios, Some(question)) = (of, &self.bios)
            && !path.as_os_str().is_empty()
        {
            let request = SettingsRequest::BiosFolder(question.clone(), path.clone());
            rows.push(Row::new(texts.use_this_folder, Action::Finish(request)));
        }
        let open = |path: &PathBuf| {
            let path = Some(path.clone());
            Action::Request(SettingsRequest::Browse(of.files(), path))
        };
        if let Some(parent) = parent {
            rows.push(Row::new(texts.parent_folder, open(parent)).icon(ViewIcon::Up));
        }
        rows.extend(folders.iter().map(|folder| {
            // The top of a drive has no name.
            let name = folder.file_name().unwrap_or(folder.as_os_str());
            Row::new(name.to_string_lossy(), open(folder)).icon(ViewIcon::Folder)
        }));
        rows.extend(files.iter().map(|file| {
            let name = file.file_name().unwrap_or(file.as_os_str());
            let choose = match of {
                Browse::Folder(_) | Browse::Bios => Action::Request(SettingsRequest::Refresh),
                Browse::Shader => self.choose_shader(Some(Shader::Preset(file.clone()))),
                Browse::Image(field) => self.choose_image(field, file),
                Browse::NewEmulator => self.add_emulator(file),
                Browse::Program => self.change_program(file),
                Browse::NewPcGame => self.add_pc_game(file),
                Browse::PcProgram => self.change_pc_program(file),
                Browse::Music(place) => {
                    let music = Music::Own(file.clone());
                    Action::Finish(SettingsRequest::Music(place, music))
                }
            };
            Row::new(name.to_string_lossy(), choose)
        }));
        rows
    }
}
