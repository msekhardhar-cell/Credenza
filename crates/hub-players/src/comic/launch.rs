//! The command line of the comic-reader.

use std::ffi::OsString;
use std::path::Path;

use hub_core::{ComicSettings, Mode, PageBackground, PageFit, ReadingDirection};
use hub_traits::LaunchPlan;
use serde::Serialize;

/// What Hub says about how to show a comic. The rest is up to the reader.
fn arguments(
    settings: &ComicSettings,
    usual: Option<ReadingDirection>,
    gamepad_mappings: &[String],
) -> Vec<OsString> {
    let direction = |direction| match direction {
        ReadingDirection::LeftToRight => "ltr",
        ReadingDirection::RightToLeft => "rtl",
        ReadingDirection::Strip => "strip",
    };
    let fit = |fit| match fit {
        PageFit::Screen => "screen",
        PageFit::Width => "width",
    };
    let background = |background| match background {
        PageBackground::Black => "black",
        PageBackground::Gray => "gray",
        PageBackground::White => "white",
    };
    let yes = |yes| if yes { "yes" } else { "no" };
    let options = [
        ("--direction", settings.direction.map(direction)),
        ("--default-direction", usual.map(direction)),
        ("--two-pages", settings.two_pages.map(yes)),
        ("--cover-alone", settings.cover_alone.map(yes)),
        ("--fit", settings.fit.map(fit)),
        ("--split-wide", settings.split_wide.map(yes)),
        ("--crop", settings.crop.map(yes)),
        ("--background", settings.background.map(background)),
    ];
    let options = options.iter().filter_map(|(name, value)| {
        let value = (*value)?;
        Some([*name, value])
    });
    let mappings = gamepad_mappings.iter();
    let mappings = mappings.map(|mapping| ["--gamepad-mapping", mapping]);
    options.chain(mappings).flatten().map(Into::into).collect()
}

/// Has `program`, a comic-reader, show the `comic` as `settings` say, in the `usual` direction
/// if neither they nor the comic say one. It says how far it is read, over its
/// output. If `anew`, it shows the first page, and else the one where the comic was left.
/// `gamepad_mappings` say where the buttons of gamepads are, as SDL writes it.
pub fn launch_plan(
    program: &Path,
    (comic, anew): (&Path, bool),
    (settings, usual): (&ComicSettings, Option<ReadingDirection>),
    gamepad_mappings: &[String],
) -> LaunchPlan {
    LaunchPlan::new(program)
        .args(arguments(settings, usual, gamepad_mappings))
        .args((settings.mode == Some(Mode::Decorated)).then_some("--decorated"))
        .args(if anew { &["--page", "1"][..] } else { &[] })
        .arg("--stdio")
        .arg(comic)
        .piped(hub_pipe::quit())
}

/// A line of the list of covers to make.
#[derive(Serialize)]
struct Cover<'a> {
    comic: &'a str,
    cover: &'a str,
}

/// Has `program`, a comic-reader, make an image of the front cover of each comic, in a JPEG
/// file. Each of `covers` is a comic and that file. They are listed in the file `list`.
pub fn covers_plan<'a>(
    program: &Path,
    covers: impl IntoIterator<Item = (&'a Path, &'a Path)>,
    list: &Path,
) -> LaunchPlan {
    let lines = covers.into_iter().filter_map(|(comic, cover)| {
        // What is not text cannot be listed.
        let (comic, cover) = (comic.to_str()?, cover.to_str()?);
        serde_json::to_string(&Cover { comic, cover }).ok()
    });
    let lines: Vec<_> = lines.collect();
    LaunchPlan::new(program)
        .arg("covers")
        .arg(list)
        .file(list, lines.join("\n"))
}

/// Has `program`, a comic-reader, say how far it knows each comic to be read.
pub fn positions_plan(program: &Path) -> LaunchPlan {
    LaunchPlan::new(program)
        .arg("positions")
        .piped(hub_pipe::quit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(
        settings: &ComicSettings,
        usual: Option<ReadingDirection>,
        pads: &[String],
    ) -> Vec<String> {
        let plan = launch_plan(
            Path::new("/bin/comic-reader"),
            (Path::new("/c/Một 1.cbz"), false),
            (settings, usual),
            pads,
        );
        assert_eq!(plan.program(), Path::new("/bin/comic-reader"));
        assert_eq!(plan.pipe(), Some(&*hub_pipe::quit()));
        let arguments = plan.args_slice().iter();
        let arguments = arguments.map(|argument| argument.to_str().unwrap().to_string());
        arguments.collect()
    }

    #[test]
    fn what_is_not_set_is_left_to_the_reader() {
        let nothing = ComicSettings::default();
        let expected = ["--stdio", "/c/Một 1.cbz"];
        assert_eq!(arguments(&nothing, None, &[]), expected);
    }

    #[test]
    fn everything_that_is_set_is_passed_on() {
        let everything = ComicSettings {
            direction: Some(ReadingDirection::Strip),
            two_pages: Some(true),
            cover_alone: Some(false),
            fit: Some(PageFit::Width),
            split_wide: Some(true),
            crop: Some(false),
            background: Some(PageBackground::Gray),
            mode: Some(Mode::Decorated),
        };
        let usual = Some(ReadingDirection::RightToLeft);
        let pads = ["03,Pad,a:b0".into(), "04,Pad,a:b1".into()];
        let expected = "--direction strip --default-direction rtl --two-pages yes \
                        --cover-alone no --fit width --split-wide yes --crop no \
                        --background gray --gamepad-mapping 03,Pad,a:b0 \
                        --gamepad-mapping 04,Pad,a:b1 --decorated --stdio /c/Một 1.cbz";
        assert_eq!(arguments(&everything, usual, &pads).join(" "), expected);
    }

    #[test]
    fn a_comic_can_begin_anew() {
        let nothing = ComicSettings::default();
        let comic = Path::new("/c/1.cbz");
        let plan = launch_plan(Path::new("r"), (comic, true), (&nothing, None), &[]);
        let expected = ["--page", "1", "--stdio", "/c/1.cbz"];
        assert_eq!(plan.args_slice(), expected);
    }

    #[test]
    fn covers_are_listed_in_a_file() {
        let covers = [("/c/A \"1\".cbz", "/d/1.jpg"), ("/c/2.cbz", "/d/2.jpg")];
        let covers = covers.map(|(comic, cover)| (Path::new(comic), Path::new(cover)));
        let plan = covers_plan(Path::new("comic-reader"), covers, Path::new("/d/list"));
        assert_eq!(plan.args_slice(), ["covers", "/d/list"]);
        let list = r#"{"comic":"/c/A \"1\".cbz","cover":"/d/1.jpg"}
{"comic":"/c/2.cbz","cover":"/d/2.jpg"}"#;
        assert_eq!(plan.files(), [("/d/list".into(), list.into())]);
    }
}
