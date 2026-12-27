use super::files::listing;
use super::*;

#[test]
fn volumes_stop_at_their_ends() {
    let with = |music| Preferences {
        volumes: Volumes { sounds: 50, music },
        ..preferences()
    };
    let request = |music| Some(SettingsRequest::Volumes(Volumes { sounds: 50, music }));
    let mut pages = pages(with(90));
    open(&mut pages, &["Sound"]);
    assert_eq!(press(&mut pages, &[Down, Down]), None);
    assert_eq!(pages.view().rows[1].value, "50%");
    assert_eq!(press(&mut pages, &[Right]), request(100));
    assert_eq!(press(&mut pages, &[Left]), request(80));
    pages.set_preferences(with(100));
    assert_eq!(press(&mut pages, &[Right]), request(100));
    assert_eq!(press(&mut pages, &[Confirm]), request(0));
    pages.set_preferences(with(0));
    assert_eq!(pages.view().rows[2].value, "Off");
    assert_eq!(press(&mut pages, &[Left]), request(0));
}

#[test]
fn one_output_is_for_everything() {
    let output = |name: &str| Output {
        name: name.into(),
        node: Some(format!("node.{name}")),
    };
    let mut preferences = Preferences::default();
    let mut pages = pages(preferences.clone());
    open(&mut pages, &["Sound"]);
    assert_eq!(labels(&pages)[0], "Sound output Same as the system");
    assert_eq!(
        press(&mut pages, &[Confirm]),
        Some(SettingsRequest::Outputs)
    );
    assert_eq!(pages.view().note, "Searching…");

    preferences.outputs = Some(vec![output("Headphones"), output("Television")]);
    pages.set_preferences(preferences.clone());
    assert_eq!(pages.view().note, "");
    assert_eq!(
        labels(&pages),
        ["Same as the system ✓", "Headphones ", "Television "]
    );
    let chosen = press(&mut pages, &[Down, Down, Confirm]);
    assert_eq!(
        chosen,
        Some(SettingsRequest::Output(Some(output("Television"))))
    );
    preferences.output = Some(output("Television"));
    pages.set_preferences(preferences);
    assert_eq!(labels(&pages)[0], "Sound output Television");
}

#[test]
fn music_is_a_file_or_a_folder() {
    let choose = |music| Some(SettingsRequest::Music(MusicPlace::Games, music));
    let mut pages = pages(preferences());
    open(&mut pages, &["Sound", "Background music"]);
    // There is none to choose for the music tab.
    let places = [
        "Everywhere Default",
        "Games Default",
        "Video Default",
        "Comics Default",
    ];
    assert_eq!(labels(&pages), places);
    press(&mut pages, &[Down, Confirm]);
    assert_eq!(labels(&pages), ["Default ✓", "Off ", "File or folder "]);
    assert_eq!(press(&mut pages, &[Down, Confirm]), choose(Music::Off));
    let browse = press(&mut pages, &[Down, Confirm]);
    assert_eq!(browse, Some(SettingsRequest::Browse(Files::Music, None)));
    let music = Listing {
        files: vec!["/m/a.ogg".into()],
        ..listing("/m", Some("/"), &["/m/calm"])
    };
    pages.set_listing(music.clone());
    assert_eq!(
        labels(&pages),
        ["Use this folder ", "Up ", "calm ", "a.ogg "]
    );
    let file = press(&mut pages, &[Down, Confirm]);
    assert_eq!(file, choose(Music::Own("/m/a.ogg".into())));
    assert_eq!(pages.view().page, "Music(Games)");
    press(&mut pages, &[Confirm]);
    pages.set_listing(music);
    let folder = press(&mut pages, &[Up, Up, Confirm]);
    assert_eq!(folder, choose(Music::Own("/m".into())));

    let mut preferences = preferences();
    let own = Music::Own("/m/a.ogg".into());
    preferences.music.set(MusicPlace::Games, own);
    pages.set_preferences(preferences);
    assert_eq!(labels(&pages)[2], "File or folder /m/a.ogg");
    press(&mut pages, &[Back]);
    assert_eq!(labels(&pages)[1], "Games a.ogg");
}
