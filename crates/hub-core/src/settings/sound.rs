//! What is heard, and on what: the sounds of the interface and background music.

use crate::library::ContentKind;
use crate::music::{Music, MusicPlace};
use crate::output::Output;

use super::files::Browse;
use super::{Action, Page, Row, SettingsPages, SettingsRequest, Step, ViewControl, Volumes};

/// The step in which volumes are changed, in percent.
const VOLUME_STEP: u32 = 10;

impl SettingsPages {
    pub(super) fn sound(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let output = self.preferences.output.as_ref();
        let output = output.map_or(texts.system_output, |output| &output.name);
        let output = Row::new(texts.output, Action::Open(Page::Outputs)).value(output);
        let volumes = self.preferences.volumes;
        let sounds = self.volume(1, texts.sound_volume, volumes.sounds, |sounds| Volumes {
            sounds,
            ..volumes
        });
        let music = self.volume(2, texts.music_volume, volumes.music, |music| Volumes {
            music,
            ..volumes
        });
        let background = Row::new(texts.music, Action::Open(Page::Soundtrack))
            .value(self.music_of(MusicPlace::Everywhere));
        vec![output, sounds, music, background]
    }

    /// The places that background music can be chosen for.
    pub(super) fn soundtrack(&self) -> Vec<Row> {
        let texts = self.texts();
        let row = |label, place| {
            Row::new(label, Action::Open(Page::Music(place))).value(self.music_of(place))
        };
        let kinds = ContentKind::ALL.into_iter();
        let kinds = kinds.filter_map(|kind| Some(row((texts.kinds)(kind), MusicPlace::of(kind)?)));
        std::iter::once(row(texts.settings.everywhere, MusicPlace::Everywhere))
            .chain(kinds)
            .collect()
    }

    /// What is chosen as the background music of `place`.
    fn music_of(&self, place: MusicPlace) -> String {
        let texts = &self.texts().settings;
        match self.preferences.music.of(place) {
            Music::Default => texts.default_music.into(),
            Music::Off => texts.off.into(),
            Music::Own(path) => {
                let name = path.file_name().unwrap_or(path.as_os_str());
                name.to_string_lossy().into_owned()
            }
        }
    }

    /// What there is to choose from for the background music of `place`.
    pub(super) fn music_rows(&self, place: MusicPlace) -> Vec<Row> {
        let texts = &self.texts().settings;
        let chosen = self.preferences.music.of(place);
        let row = |label, music: Music| {
            let used = *chosen == music;
            let choose = Action::Request(SettingsRequest::Music(place, music));
            Row::new(label, choose).chosen(used)
        };
        let own = match chosen {
            Music::Own(path) => path.display().to_string(),
            Music::Default | Music::Off => String::new(),
        };
        let browse = Action::Browse(Browse::Music(place));
        vec![
            row(texts.default_music, Music::Default),
            row(texts.off, Music::Off),
            Row::new(texts.choose_music, browse).value(own),
        ]
    }

    /// The devices to choose from for all sound.
    pub(super) fn output_rows(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let choice = |label: &str, output: Option<&Output>| {
            let in_use = self.preferences.output.as_ref() == output;
            let request = SettingsRequest::Output(output.cloned());
            Row::new(label, Action::Finish(request)).chosen(in_use)
        };
        let outputs = self.preferences.outputs.iter().flatten();
        let outputs = outputs.map(|output| choice(&output.name, Some(output)));
        std::iter::once(choice(texts.system_output, None))
            .chain(outputs)
            .collect()
    }

    /// The setting for a volume, which is row `index` of its page. Left and right stop at its
    /// ends, as from nothing to the loudest would be a shock; confirming goes round.
    fn volume(
        &self,
        index: usize,
        label: &str,
        volume: u32,
        change: impl Fn(u32) -> Volumes,
    ) -> Row {
        let request = |volume| SettingsRequest::Volumes(change(volume));
        let step = |volume| {
            Some(Step {
                request: request(volume),
                focus: index,
            })
        };
        let louder = (volume + VOLUME_STEP).min(100);
        let round = if volume < 100 { louder } else { 0 };
        let shown = match volume {
            0 => self.texts().settings.off.into(),
            volume => format!("{volume}%"),
        };
        Row {
            left: step(volume.saturating_sub(VOLUME_STEP)),
            right: step(louder),
            ..Row::new(label, Action::Request(request(round)))
        }
        .value(shown)
        .control(ViewControl::Level {
            at: volume as usize,
            last: 100,
        })
    }
}
