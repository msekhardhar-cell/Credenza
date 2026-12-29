//! What is heard, and on what: the sounds of the interface and background music.

use crate::library::ContentKind;
use crate::music::{Music, MusicPlace};
use crate::output::{Microphone, Output};

use super::files::Browse;
use super::{Action, Page, Row, SettingsPages, SettingsRequest, Step, ViewControl, Volumes};

/// The step in which volumes are changed, in percent.
const VOLUME_STEP: u32 = 10;

impl SettingsPages {
    pub(super) fn sound(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let system = &self.preferences.sound;
        let mut rows = vec![self.output_row()];
        if let Some(level) = system.level {
            let volume = SettingsRequest::SystemVolume;
            rows.push(self.volume(rows.len(), texts.system_volume, level.volume, volume));
            let other = Action::Request(SettingsRequest::SystemMuted(!level.is_muted));
            let mute = Row::new(texts.mute, other).control(ViewControl::Switch(level.is_muted));
            rows.push(mute);
        }
        if let Some(microphone) = &system.microphone {
            rows.push(self.microphone_row(microphone));
            let volume = SettingsRequest::MicrophoneVolume;
            let label = texts.microphone_volume;
            rows.push(self.volume(rows.len(), label, microphone.volume, volume));
        }
        let volumes = self.preferences.volumes;
        let sounds = |sounds| SettingsRequest::Volumes(Volumes { sounds, ..volumes });
        rows.push(self.volume(rows.len(), texts.sound_volume, volumes.sounds, sounds));
        let music = |music| SettingsRequest::Volumes(Volumes { music, ..volumes });
        rows.push(self.volume(rows.len(), texts.music_volume, volumes.music, music));
        let background = Row::new(texts.music, Action::Open(Page::Soundtrack));
        rows.push(background.value(self.music_of(MusicPlace::Everywhere)));
        rows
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

    /// What all sound is played on.
    pub(super) fn output_row(&self) -> Row {
        let texts = &self.texts().settings;
        let used = self.preferences.output.as_ref();
        let choice = |label: &str, output: Option<&Output>, is_used| {
            let request = SettingsRequest::Output(output.cloned());
            Row::new(label, Action::Finish(request)).chosen(is_used)
        };
        let outputs = self.preferences.outputs.iter().map(|output| {
            let is_used = used.is_some_and(|used| used.is(output));
            choice(&output.name, Some(output), is_used)
        });
        let system = choice(texts.system_output, None, used.is_none());
        let all = std::iter::once(system).chain(outputs).collect();
        let name = used.map_or(texts.system_output, |output| &output.name);
        Row::new(texts.output, Action::Choose(all)).value(name)
    }

    fn microphone_row(&self, microphone: &Microphone) -> Row {
        let choices = microphone.all.iter().map(|(name, node)| {
            let request = SettingsRequest::Microphone(node.clone());
            Row::new(name.as_str(), Action::Finish(request)).chosen(*node == microphone.chosen)
        });
        let mut all = microphone.all.iter();
        let used = all.find(|(_, node)| *node == microphone.chosen);
        let name = used.map(|(name, _)| name.clone()).unwrap_or_default();
        let choices = Action::Choose(choices.collect());
        Row::new(self.texts().settings.microphone, choices).value(name)
    }

    /// The setting for a volume, which is row `index` of its page. Left and right stop at its
    /// ends, as from nothing to the loudest would be a shock; confirming goes round.
    fn volume(
        &self,
        index: usize,
        label: &str,
        volume: u32,
        request: impl Fn(u32) -> SettingsRequest,
    ) -> Row {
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
