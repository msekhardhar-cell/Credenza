//! How emulators besides RetroArch draw 3D (ADR-0067).
//!
//! They keep what they are told, so each is told all of it for every game, also what is as on the
//! console. PCSX2 is told here to show nothing besides (ADR-0073). What the user set in one for a
//! single game counts more there, except in PPSSPP.

use std::path::Path;

use hub_core::Picture;

use super::files::{Files, with_lines};
use super::known::{DUCKSTATION, PCSX2, RPCS3, XEMU};

/// Has the emulator with this `id`, one that Hub can install, draw like `picture`: changes its
/// `files`, and returns what it is started with besides. It keeps everything in the folder `own`.
pub(super) fn draw(id: &str, own: &Path, picture: Picture, files: &mut Files<'_>) -> Vec<String> {
    let Picture {
        scale,
        samples,
        wide,
        steady,
    } = picture;
    match id {
        "duckstation" => files.change(own.join(DUCKSTATION), |was| duckstation(was, picture)),
        "pcsx2" => files.change(own.join(PCSX2), |was| {
            let was = with_values(
                was,
                "[EmuCore/GS]",
                &[("upscale_multiplier", scale.to_string())],
            );
            // The patch for a game says which shape it has then.
            let patches = [("EnableWideScreenPatches", wide.to_string())];
            let was = with_values(&was, "[EmuCore]", &patches);
            // It would show the mouse over the game, and a double click would leave the full screen.
            let mouse = [
                ("HideMouseCursor", "true".into()),
                ("DoubleClickTogglesFullscreen", "false".into()),
            ];
            with_values(&was, "[UI]", &mouse)
        }),
        "xemu" => files.change(own.join(XEMU), |was| {
            let scale = [("surface_scale", scale.to_string())];
            with_values(was, "[display.quality]", &scale)
        }),
        "rpcs3" => files.change(own.join(RPCS3), |was| rpcs3(was, scale)),
        "flycast" => {
            let height = 480 * u32::from(scale);
            let wide = if wide { "yes" } else { "no" };
            // It does not keep these. It has cheats for some games too, but with both the picture
            // is too wide.
            let options = format!(
                "config:rend.Resolution={height},config:rend.WideScreen={wide},\
                 config:rend.WidescreenGameHacks=no"
            );
            return vec!["-config".into(), options];
        }
        "ppsspp" => {
            let file = own.join("hub-picture.ini");
            let arguments = vec![format!("--appendconfig={}", file.display())];
            files.write(file, ppsspp(scale, samples));
            return arguments;
        }
        _ => {}
    }
    debug_assert!(!steady || id == "duckstation");
    Vec::new()
}

/// The file that `was`, with these `values` in `section`.
fn with_values(was: &str, section: &str, values: &[(&str, String)]) -> String {
    let ours = values.iter();
    let ours = ours.map(|(name, value)| format!("{name} = {value}\n"));
    let is_ours = |line: &str| {
        let name = line.split('=').next().unwrap_or_default().trim();
        values.iter().any(|(ours, _)| *ours == name)
    };
    with_lines(was, section, is_ours, &ours.collect::<String>())
}

/// The settings of DuckStation as they `were`, but drawing like `picture`.
fn duckstation(were: &str, picture: Picture) -> String {
    let values = [
        ("ResolutionScale", picture.scale.to_string()),
        ("Multisamples", picture.samples.max(1).to_string()),
        ("WidescreenHack", picture.wide.to_string()),
        ("PGXPEnable", picture.steady.to_string()),
    ];
    let now = with_values(were, "[GPU]", &values);
    let (section, wide) = ("[Display]", "AspectRatio = 16:9\n");
    if picture.wide {
        let is_shape = |line: &str| line.trim_start().starts_with("AspectRatio ");
        return with_lines(&now, section, is_shape, wide);
    }
    // Then this was for another game. Any other shape is the user's.
    if now.contains(wide) {
        return with_lines(&now, section, |line| line.trim() == wide.trim_end(), "");
    }
    now
}

/// The settings of RPCS3 as they `were`, but drawing so many times as large.
fn rpcs3(were: &str, scale: u8) -> String {
    let ours = format!("  Resolution Scale: {}\n", u32::from(scale) * 100);
    let mut now = String::with_capacity(were.len() + ours.len());
    let (mut is_in, mut is_done) = (false, false);
    for line in were.lines() {
        if !line.is_empty() && !line.starts_with([' ', '#']) {
            is_in = line.trim_end() == "Video:";
        } else if is_in && line.starts_with("  Resolution Scale:") {
            continue;
        }
        now += line;
        now.push('\n');
        if is_in && !is_done {
            now += &ours;
            is_done = true;
        }
    }
    if !is_done {
        now += &format!("Video:\n{ours}");
    }
    now
}

/// The file of PPSSPP for drawing so many times as large, with so many `samples`.
fn ppsspp(scale: u8, samples: u8) -> String {
    // The number is how often one sample is doubled.
    let doubled = samples.max(1).ilog2();
    let mut file =
        format!("[Graphics]\nInternalResolution = {scale}\nMultiSampleLevel = {doubled}\n");
    if doubled > 0 {
        // Nothing else there can do it.
        file += "GraphicsBackend = 3 (VULKAN)\n";
    }
    file
}

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;
    use std::path::PathBuf;

    use super::*;

    const MORE: Picture = Picture {
        scale: 4,
        samples: 4,
        wide: true,
        steady: true,
    };

    /// What the emulator with this `id` is started with, and what is in its file, where there
    /// `was` something.
    fn drawn(id: &str, picture: Picture, was: &str) -> (Vec<String>, Option<(PathBuf, String)>) {
        let read = |_: &Path| Ok(was.to_string());
        let mut files = Files::new(&read, None);
        // Only one of them has it.
        let steady = picture.steady && id == "duckstation";
        let picture = Picture { steady, ..picture };
        let arguments = draw(id, Path::new("/own"), picture, &mut files);
        (arguments, files.changed().next())
    }

    /// Has the emulator draw otherwise than the console, and then like it again.
    fn there_and_back(id: &str, was: &str) -> [String; 2] {
        let (arguments, more) = drawn(id, MORE, was);
        assert!(arguments.is_empty());
        let more = more.unwrap().1;
        assert_eq!(drawn(id, MORE, &more).1, None, "once more is the same");
        let (_, back) = drawn(id, Picture::default(), &more);
        [more, back.unwrap().1]
    }

    #[test]
    fn duckstation_gets_its_shape_back() {
        let was = "[GPU]\nRenderer = Vulkan\nResolutionScale = 9\n\n[Pad1]\nUp = SDL-0/DPadUp\n";
        let [more, back] = there_and_back("duckstation", was);
        assert_eq!(
            more,
            "[GPU]\nResolutionScale = 4\nMultisamples = 4\nWidescreenHack = true\n\
             PGXPEnable = true\nRenderer = Vulkan\n\n[Pad1]\nUp = SDL-0/DPadUp\n\n\
             [Display]\nAspectRatio = 16:9\n"
        );
        assert_eq!(
            back,
            "[GPU]\nResolutionScale = 1\nMultisamples = 1\nWidescreenHack = false\n\
             PGXPEnable = false\nRenderer = Vulkan\n\n[Pad1]\nUp = SDL-0/DPadUp\n\n\
             [Display]\n"
        );
        // One that the user chose stays.
        let (_, own) = drawn(
            "duckstation",
            Picture::default(),
            "[Display]\nAspectRatio = 4:3\n",
        );
        assert!(own.unwrap().1.starts_with("[Display]\nAspectRatio = 4:3\n"));
    }

    #[test]
    fn pcsx2_and_xemu_keep_the_rest_of_their_settings() {
        let was = "[EmuCore]\nEnableCheats = false\n\n[EmuCore/GS]\nAspectRatio = 4:3\n";
        let [more, back] = there_and_back("pcsx2", was);
        assert_eq!(
            more,
            "[EmuCore]\nEnableWideScreenPatches = true\nEnableCheats = false\n\n\
             [EmuCore/GS]\nupscale_multiplier = 4\nAspectRatio = 4:3\n\n\
             [UI]\nHideMouseCursor = true\nDoubleClickTogglesFullscreen = false\n"
        );
        assert!(back.contains("Patches = false\n") && back.contains("multiplier = 1\n"));

        let was = "[general]\nshow_welcome = false\n";
        let [more, back] = there_and_back("xemu", was);
        assert_eq!(
            more,
            format!("{was}\n[display.quality]\nsurface_scale = 4\n")
        );
        assert_eq!(back, more.replace('4', "1"));
    }

    #[test]
    fn rpcs3_is_told_in_percent() {
        let was = "Core:\n  Resolution Scale: 7\nVideo:\n  Renderer: Vulkan\n  \
                   Resolution Scale: 100\n  Vulkan:\n    Adapter: \"\"\nAudio:\n  Volume: 100\n";
        let [more, back] = there_and_back("rpcs3", was);
        assert_eq!(
            more,
            "Core:\n  Resolution Scale: 7\nVideo:\n  Resolution Scale: 400\n  Renderer: Vulkan\n  \
             Vulkan:\n    Adapter: \"\"\nAudio:\n  Volume: 100\n"
        );
        assert_eq!(back, more.replace("400", "100"));
        // It was never started.
        assert_eq!(rpcs3("", 2), "Video:\n  Resolution Scale: 200\n");
    }

    #[test]
    fn flycast_and_ppsspp_are_told_as_they_start() {
        let (arguments, file) = drawn("flycast", MORE, "");
        let expected = "config:rend.Resolution=1920,config:rend.WideScreen=yes,\
                        config:rend.WidescreenGameHacks=no";
        assert_eq!((&arguments[1][..], file), (expected, None));

        let (arguments, file) = drawn("ppsspp", MORE, "");
        assert_eq!(arguments, ["--appendconfig=/own/hub-picture.ini"]);
        let (path, contents) = file.unwrap();
        assert_eq!(path, Path::new("/own/hub-picture.ini"));
        assert!(contents.contains("\nInternalResolution = 4\nMultiSampleLevel = 2\nGraphics"));
        let usual = "[Graphics]\nInternalResolution = 1\nMultiSampleLevel = 0\n";
        assert_eq!(ppsspp(1, 0), usual);
    }

    #[test]
    fn a_file_has_every_change_and_none_that_cannot_be_read_is_replaced() {
        let path = || PathBuf::from("/own/a.ini");
        let gone = |_: &Path| Err(ErrorKind::NotFound.into());
        let mut files = Files::new(&gone, Some((path(), "first ".into())));
        files.change(path(), |was| format!("{was}keys "));
        files.change(path(), |was| format!("{was}picture"));
        let changed: Vec<_> = files.changed().collect();
        assert_eq!(changed, [(path(), "first keys picture".into())]);

        let unreadable = |_: &Path| Err(ErrorKind::PermissionDenied.into());
        let mut files = Files::new(&unreadable, None);
        files.change(path(), |was| format!("{was}keys "));
        assert_eq!(files.changed().next(), None);
    }
}
