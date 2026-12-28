//! The rows that set up players.

use crate::emulator::RETROARCH;
use crate::library::ContentKind;
use crate::player::{
    Aspect, ComicSettings, Core, FAST_FORWARD, GameSettings, Graphics, Installed, LANGUAGES,
    MOST_RUN_AHEAD, MusicSettings, PageBackground, PageFit, Picture, ReadingDirection, ReplayGain,
    SAMPLES, SCALES, SUBTITLE_SIZES, Scope, Shader, TRACK_VOLUMES, VIDEO_TRACKS, VideoSettings,
    VideoShape, delays,
};
use crate::query::Group;
use crate::system::System;

use super::{
    Action, Browse, Page, Row, SettingsPages, SettingsRequest, Spoken, Step, ViewControl, around,
};

/// A setting among those of a player.
type Field<S, T> = fn(&mut S) -> &mut Option<T>;

/// What the settings are for on the page of each type.
static ALL_GAMES: [Scope; 1] = [Scope::Kind(ContentKind::Game)];
static ALL_COMICS: [Scope; 1] = [Scope::Kind(ContentKind::Comic)];
static ALL_MUSIC: [Scope; 1] = [Scope::Kind(ContentKind::Music)];
static ALL_VIDEOS: [Scope; 1] = [Scope::Kind(ContentKind::Video)];

/// What a row changes: the settings made here and those that count, and what asks for others.
struct Changes<'a, S> {
    own: S,
    counts: S,
    request: &'a dyn Fn(S) -> SettingsRequest,
}

impl SettingsPages {
    /// What the settings for games on the open page are for, and what else counts for that;
    /// the closest first.
    pub(super) fn scopes(&self) -> &[Scope] {
        let subject = self.subject.as_ref();
        subject.map_or(&ALL_GAMES, |subject| &subject.scopes)
    }

    /// The settings in the menu of an item, or of several.
    pub(super) fn player_rows(&self) -> Vec<Row> {
        match self.subject.as_ref().and_then(|subject| subject.kind) {
            Some(ContentKind::Comic) => self.comic_rows(0),
            Some(ContentKind::Music) => self.track_rows(0),
            Some(ContentKind::Video) => self.video_rows(0),
            _ => self.game_rows(),
        }
    }

    /// The settings for the comic-reader. The first is row `first` of its page.
    pub(super) fn comic_rows(&self, first: usize) -> Vec<Row> {
        let names = &self.texts().reader;
        let subject = self.subject.as_ref();
        let scopes = subject.map_or(&ALL_COMICS[..], |subject| &subject.scopes);
        let twins = subject.map_or(&[][..], |subject| &subject.twins);
        let players = &self.preferences.players;
        let set = Changes {
            own: players.comics(&scopes[0]),
            counts: players.comics_in(scopes),
            request: &|settings| {
                let scopes = std::iter::once(&scopes[0]).chain(twins);
                SettingsRequest::Comic(scopes.cloned().collect(), settings)
            },
        };
        let switch = |index, label, field: Field<ComicSettings, bool>| {
            let name = |on| self.on_off(on);
            self.optional((first + index, label), &[true, false], &set, field, name)
        };
        vec![
            self.optional(
                (first, names.direction),
                &ReadingDirection::ALL,
                &set,
                |settings| &mut settings.direction,
                |direction| (names.way)(direction).into(),
            ),
            switch(1, names.two_pages, |settings| &mut settings.two_pages),
            switch(2, names.cover_alone, |settings| &mut settings.cover_alone),
            self.optional(
                (first + 3, names.fit),
                &PageFit::ALL,
                &set,
                |settings| &mut settings.fit,
                |fit| (names.size)(fit).into(),
            ),
            switch(4, names.split_wide, |settings| &mut settings.split_wide),
            switch(5, names.crop, |settings| &mut settings.crop),
            self.optional(
                (first + 6, names.background),
                &PageBackground::ALL,
                &set,
                |settings| &mut settings.background,
                |background| (names.color)(background).into(),
            ),
        ]
    }

    /// The settings for the music-player. The first is row `first` of its page.
    pub(super) fn track_rows(&self, first: usize) -> Vec<Row> {
        let names = &self.texts().listening;
        let subject = self.subject.as_ref();
        let scopes = subject.map_or(&ALL_MUSIC[..], |subject| &subject.scopes);
        let twins = subject.map_or(&[][..], |subject| &subject.twins);
        let players = &self.preferences.players;
        let set = Changes {
            own: players.music(&scopes[0]),
            counts: players.music_in(scopes),
            request: &|settings| {
                let scopes = std::iter::once(&scopes[0]).chain(twins);
                SettingsRequest::Listening(scopes.cloned().collect(), settings)
            },
        };
        let switch = |index, label, field: Field<MusicSettings, bool>| {
            let name = |on| self.on_off(on);
            self.optional((first + index, label), &[true, false], &set, field, name)
        };
        let mut rows = vec![
            self.optional(
                (first, names.replay_gain),
                &ReplayGain::ALL,
                &set,
                |settings| &mut settings.replay_gain,
                |gain| (names.gain)(gain).into(),
            ),
            switch(1, names.gapless, |settings| &mut settings.gapless),
        ];
        if let Scope::Item(_) = scopes[0] {
            rows.extend([
                self.optional(
                    (first + 2, names.volume),
                    &TRACK_VOLUMES,
                    &set,
                    |settings| &mut settings.volume,
                    |percent| format!("{percent}%"),
                ),
                switch(3, names.unshuffled, |settings| &mut settings.unshuffled),
                switch(4, names.resume, |settings| &mut settings.resume),
            ]);
        }
        rows
    }

    /// What the settings for videos on the open page are for, and what else counts for that,
    /// the closest first; and what asks for others.
    fn videos(&self) -> (&[Scope], impl Fn(VideoSettings) -> SettingsRequest) {
        let subject = self.subject.as_ref();
        let scopes = subject.map_or(&ALL_VIDEOS[..], |subject| &subject.scopes);
        let twins = subject.map_or(&[][..], |subject| &subject.twins);
        let request = move |settings| {
            let scopes = std::iter::once(&scopes[0]).chain(twins);
            SettingsRequest::Watching(scopes.cloned().collect(), settings)
        };
        (scopes, request)
    }

    /// The settings for mpv. The first is row `first` of its page.
    pub(super) fn video_rows(&self, first: usize) -> Vec<Row> {
        let names = &self.texts().watching;
        let (scopes, request) = self.videos();
        let players = &self.preferences.players;
        let set = Changes {
            own: players.videos(&scopes[0]),
            counts: players.videos_in(scopes),
            request: &request,
        };
        let language = |label, of, get: fn(&VideoSettings) -> &Option<String>| {
            let name =
                |set: &VideoSettings| get(set).as_deref().map(names.language).map(Into::into);
            let value = self.own_or_counting(name(&set.own), name(&set.counts));
            Row::new(label, Action::Open(Page::Languages(of))).value(value)
        };
        let switch = |index, label, field: Field<VideoSettings, bool>| {
            let name = |on| self.on_off(on);
            self.optional((first + index, label), &[true, false], &set, field, name)
        };
        let mut rows = vec![
            language(names.audio_language, Spoken::Audio, |set| {
                &set.audio_language
            }),
            language(names.subtitle_language, Spoken::Subtitles, |set| {
                &set.subtitle_language
            }),
            switch(2, names.subtitles, |settings| &mut settings.subtitles),
            self.optional(
                (first + 3, names.subtitle_size),
                &SUBTITLE_SIZES,
                &set,
                |settings| &mut settings.subtitle_size,
                |percent| format!("{percent}%"),
            ),
            self.optional(
                (first + 4, names.shape),
                &VideoShape::ALL,
                &set,
                |settings| &mut settings.shape,
                |shape| (names.shapes)(shape).into(),
            ),
            switch(5, names.fill, |settings| &mut settings.fill),
            switch(6, names.deinterlace, |settings| &mut settings.deinterlace),
            switch(7, names.resume, |settings| &mut settings.resume),
        ];
        let track = |index, label, field: Field<VideoSettings, u8>| {
            let name = |track: u8| track.to_string();
            self.optional((first + index, label), &VIDEO_TRACKS, &set, field, name)
        };
        let delay = |index, label, field: Field<VideoSettings, i32>| {
            self.optional((first + index, label), &delays(), &set, field, names.delay)
        };
        match scopes[0] {
            Scope::Kind(_) => rows.extend([
                switch(8, names.hardware_decoding, |settings| {
                    &mut settings.hardware_decoding
                }),
                switch(9, names.passthrough, |settings| &mut settings.passthrough),
            ]),
            Scope::Item(_) => rows.extend([
                track(8, names.video_track, |settings| &mut settings.video_track),
                track(9, names.audio_track, |settings| &mut settings.audio_track),
                track(10, names.subtitle_track, |settings| {
                    &mut settings.subtitle_track
                }),
                delay(11, names.audio_delay, |settings| &mut settings.audio_delay),
                delay(12, names.subtitle_delay, |settings| {
                    &mut settings.subtitle_delay
                }),
            ]),
            Scope::Group(_) => {}
        }
        rows
    }

    /// The languages to choose from for what is in one, by name.
    pub(super) fn language_rows(&self, of: Spoken) -> Vec<Row> {
        let texts = self.texts();
        let (scopes, request) = self.videos();
        let own = self.preferences.players.videos(&scopes[0]);
        let choice = |label: &str, language: Option<&str>| {
            let mut settings = own.clone();
            let field = match of {
                Spoken::Audio => &mut settings.audio_language,
                Spoken::Subtitles => &mut settings.subtitle_language,
            };
            let in_use = field.as_deref() == language;
            *field = language.map(Into::into);
            Row::new(label, Action::Finish(request(settings))).chosen(in_use)
        };
        let named = LANGUAGES.map(|code| ((texts.watching.language)(code), code));
        let mut named = named.to_vec();
        named.sort_unstable();
        let languages = named
            .into_iter()
            .map(|(name, code)| choice(name, Some(code)));
        std::iter::once(choice(texts.settings.not_set, None))
            .chain(languages)
            .collect()
    }

    pub(super) fn on_off(&self, on: bool) -> String {
        let texts = &self.texts().settings;
        if on { texts.on } else { texts.off }.into()
    }

    /// The settings for RetroArch, which are the first rows of their page.
    pub(super) fn game_rows(&self) -> Vec<Row> {
        let texts = self.texts();
        let names = &texts.player;
        let scopes = self.scopes();
        let own = self.preferences.players.games(&scopes[0]);
        let is_there = |chosen: &Installed| !self.preferences.gone.contains(chosen);
        let (counts, _) = self.preferences.players.games_in(scopes, is_there);

        let mut rows = Vec::new();
        // For all games, there may be some for any core.
        let mut graphics = Graphics {
            most_scale: u8::MAX,
            antialiasing: true,
            ..Graphics::PLAIN
        };
        if !matches!(scopes[0], Scope::Kind(_)) {
            if !self.preferences.emulators.is_empty() {
                let name = |id: &String| self.emulator_name(id);
                let usual = || self.usual_core().map(|_| self.emulator_name(RETROARCH));
                let counts = counts.emulator.as_ref().map(name).or_else(usual);
                let value = self.own_or_counting(own.emulator.as_ref().map(name), counts);
                rows.push(Row::new(names.emulator, Action::Open(Page::PlayedBy)).value(value));
            }
            let system = self.console().and_then(System::from_label);
            let controls = texts.settings.controls;
            let with_buttons = system.filter(|system| system.has_buttons());
            rows.extend(with_buttons.map(|system| self.controls_row(controls, system)));
            if self.is_for_pc() {
                // What is left is for emulators.
                return rows;
            }
            let on_console = |graphics: Graphics| system.map_or(graphics, |on| graphics.on(on));
            if let Some(other) = counts.emulator.as_ref().filter(|id| *id != RETROARCH) {
                // The rest is for RetroArch.
                let graphics = on_console(self.graphics_of(other));
                let set = Changes {
                    own,
                    counts,
                    request: &|settings| self.request(settings),
                };
                self.add_picture_rows(&mut rows, &set, graphics);
                return rows;
            }
            let mut cores = self.preferences.cores.iter();
            let core = match &counts.core {
                Some(id) => cores.find(|core| core.id == *id),
                None => self.usual_core(),
            };
            graphics = on_console(core.map_or(Graphics::PLAIN, |core| core.graphics));
            let name = |id: &String| {
                let name = self.core_name(id);
                if is_there(&Installed::Core(id.clone())) {
                    name
                } else {
                    (names.not_installed)(&name)
                }
            };
            let counts = counts.core.as_ref().map(name);
            // Without any, it is the one Hub would choose.
            let counts = counts.or_else(|| self.usual_core().map(|core| core.name.clone()));
            let value = self.own_or_counting(own.core.as_ref().map(name), counts);
            rows.push(Row::new(names.core, Action::Open(Page::Cores)).value(value));
        }
        let name = |shader: &Shader| {
            let Shader::Preset(path) = shader else {
                return texts.settings.off.into();
            };
            let name = path.file_stem().unwrap_or(path.as_os_str());
            if is_there(&Installed::Shader(path.clone())) {
                name.to_string_lossy().into()
            } else {
                (names.not_installed)(&name.to_string_lossy())
            }
        };
        let value = self.own_or_counting(
            own.shader.as_ref().map(name),
            counts.shader.as_ref().map(name),
        );
        rows.push(Row::new(names.shader, Action::Browse(Browse::Shader)).value(value));

        let place = |rows: &Vec<Row>| rows.len();
        let aspect = |aspect| (names.aspect)(aspect).to_string();
        let set = Changes {
            own,
            counts,
            request: &|settings| self.request(settings),
        };
        rows.push(self.optional(
            (place(&rows), names.aspect_ratio),
            &Aspect::ALL,
            &set,
            |settings| &mut settings.aspect,
            aspect,
        ));
        let switch = |rows: &mut Vec<Row>, label, field: Field<GameSettings, bool>| {
            let name = |on| self.on_off(on);
            let row = self.optional((place(rows), label), &[true, false], &set, field, name);
            rows.push(row);
        };
        switch(&mut rows, names.integer_scale, |settings| {
            &mut settings.integer_scale
        });
        switch(&mut rows, names.smooth, |settings| &mut settings.smooth);
        self.add_picture_rows(&mut rows, &set, graphics);
        switch(&mut rows, names.resume, |settings| &mut settings.resume);
        switch(&mut rows, names.rewind, |settings| &mut settings.rewind);
        rows.push(self.optional(
            (place(&rows), names.fast_forward),
            &FAST_FORWARD,
            &set,
            |settings| &mut settings.fast_forward,
            names.times,
        ));
        let frames: Vec<u8> = (0..=MOST_RUN_AHEAD).collect();
        rows.push(self.optional(
            (place(&rows), names.run_ahead),
            &frames,
            &set,
            |settings| &mut settings.run_ahead,
            |frames| (names.frames)(frames),
        ));
        rows
    }

    /// How the emulator with this id can draw 3D. That is known of those Hub installed.
    fn graphics_of(&self, id: &str) -> Graphics {
        let is_ours = self.emulator(id).is_some_and(|own| own.version.is_some());
        let mut offers = self.preferences.offers.iter();
        let offer = offers.find(|offer| is_ours && offer.id == id);
        offer.map_or(Graphics::PLAIN, |offer| offer.graphics)
    }

    /// Adds a row for each way of drawing 3D that what plays can do.
    fn add_picture_rows(
        &self,
        rows: &mut Vec<Row>,
        set: &Changes<'_, GameSettings>,
        graphics: Graphics,
    ) {
        let names = &self.texts().player;
        let usual = Picture::default();
        let counts = &set.counts;
        let set = &Changes {
            own: set.own.clone(),
            // Without any, it is as on the console.
            counts: GameSettings {
                scale: counts.scale.or(Some(usual.scale)),
                antialiasing: counts.antialiasing.or(Some(usual.samples)),
                widescreen: counts.widescreen.or(Some(usual.wide)),
                steady: counts.steady.or(Some(usual.steady)),
                ..counts.clone()
            },
            request: set.request,
        };
        let scales = SCALES.iter().copied();
        let scales: Vec<_> = scales
            .take_while(|all| *all <= graphics.most_scale)
            .collect();
        if scales.len() > 1 {
            rows.push(self.optional(
                (rows.len(), names.scale),
                &scales,
                set,
                |settings| &mut settings.scale,
                |scale| (names.times)(scale.min(graphics.most_scale)),
            ));
        }
        if graphics.antialiasing {
            rows.push(self.optional(
                (rows.len(), names.antialiasing),
                &SAMPLES,
                set,
                |settings| &mut settings.antialiasing,
                |samples| match samples {
                    0 => self.on_off(false),
                    _ => (names.times)(samples),
                },
            ));
        }
        let switches: [(_, _, Field<GameSettings, bool>); 2] = [
            (graphics.widescreen, names.widescreen, |settings| {
                &mut settings.widescreen
            }),
            (graphics.steady, names.steady, |settings| {
                &mut settings.steady
            }),
        ];
        for (_, label, field) in switches.into_iter().filter(|(can, ..)| *can) {
            let name = |on| self.on_off(on);
            rows.push(self.optional((rows.len(), label), &[true, false], set, field, name));
        }
    }

    /// A row that is stepped through `all` and not being set, given its place and label.
    fn optional<S: Clone, T: Copy + PartialEq>(
        &self,
        (index, label): (usize, &str),
        all: &[T],
        set: &Changes<'_, S>,
        field: Field<S, T>,
        name: impl Fn(T) -> String,
    ) -> Row {
        let get = |settings: &S| *field(&mut settings.clone());
        let choices: Vec<_> = std::iter::once(None)
            .chain(all.iter().copied().map(Some))
            .collect();
        let (previous, next) = around(&choices, get(&set.own));
        let choose = |value| {
            let mut settings = set.own.clone();
            *field(&mut settings) = value;
            (set.request)(settings)
        };
        let step = |value| {
            Some(Step {
                request: choose(value),
                focus: index,
            })
        };
        let value = self.own_or_counting(get(&set.own).map(&name), get(&set.counts).map(&name));
        Row {
            left: step(previous),
            right: step(next),
            ..Row::new(label, Action::Request(choose(next)))
        }
        .value(value)
        .control(ViewControl::Steps)
    }

    /// What a row shows: what is set here, or that nothing is and what counts then.
    fn own_or_counting(&self, own: Option<String>, counts: Option<String>) -> String {
        let not_set = self.texts().settings.not_set;
        match (own, counts) {
            (Some(own), _) => own,
            (None, Some(counts)) => format!("{not_set} · {counts}"),
            (None, None) => not_set.into(),
        }
    }

    pub(super) fn request(&self, settings: GameSettings) -> SettingsRequest {
        SettingsRequest::Game(self.scopes()[0].clone(), settings)
    }

    /// The console the settings are for, if they are not for all.
    fn console(&self) -> Option<&str> {
        self.scopes().iter().find_map(|scope| match scope {
            Scope::Group(Group::System(name)) => Some(name.as_str()),
            _ => None,
        })
    }

    /// Whether the menu is for games that are programs themselves.
    pub(super) fn is_for_pc(&self) -> bool {
        self.console() == Some(System::Pc.label())
    }

    fn core_name(&self, id: &str) -> String {
        let mut cores = self.preferences.cores.iter();
        let core = cores.find(|core| core.id == id);
        core.map_or(id, |core| &core.name).into()
    }

    /// The installed core that Hub uses for the console where none is chosen.
    fn usual_core(&self) -> Option<&Core> {
        let console = self.console()?;
        let mut cores = self.preferences.cores.iter();
        cores.find(|core| core.usual_for.iter().any(|name| name == console))
    }

    /// The cores to choose from: those for the console, or all if none is known to be.
    pub(super) fn core_rows(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let own = self.preferences.players.games(&self.scopes()[0]);
        let choice = |label: &str, core: Option<&String>| {
            let in_use = own.core.as_ref() == core;
            let request = self.request(GameSettings {
                core: core.cloned(),
                ..own.clone()
            });
            Row::new(label, Action::Finish(request)).chosen(in_use)
        };
        let console = self.console().unwrap_or_default();
        let cores = &self.preferences.cores;
        let plays = |core: &&Core| core.systems.iter().any(|name| name == console);
        let mut fitting: Vec<_> = cores.iter().filter(plays).collect();
        if fitting.is_empty() {
            fitting = cores.iter().collect();
        }
        let cores = fitting
            .into_iter()
            .map(|core| choice(&core.name, Some(&core.id)));
        std::iter::once(choice(texts.not_set, None))
            .chain(cores)
            .collect()
    }

    /// The shaders there are to choose from besides those in the folder that is shown.
    pub(super) fn shader_rows(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let own = self.preferences.players.games(&self.scopes()[0]).shader;
        let choices = [(texts.not_set, None), (texts.off, Some(Shader::Off))];
        let rows = choices.into_iter().map(|(label, shader)| {
            let in_use = own == shader;
            Row::new(label, self.choose_shader(shader)).chosen(in_use)
        });
        rows.collect()
    }

    pub(super) fn choose_shader(&self, shader: Option<Shader>) -> Action {
        let own = self.preferences.players.games(&self.scopes()[0]);
        Action::Finish(self.request(GameSettings { shader, ..own }))
    }
}
