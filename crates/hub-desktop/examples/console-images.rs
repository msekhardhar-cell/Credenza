//! Draws the covers and backgrounds of consoles that come with Hub (ADR-0087), from its drawings
//! of gamepads:
//!
//!     cargo run -p hub-desktop --example console-images
//!
//! They are in the source, as nothing else needs them drawn anew: run this after a change to a
//! drawing, or for a new console, and commit what it makes.

use std::path::Path;

use anyhow::{Context, Result};
use hub_core::{Drawing, System};
use image::codecs::jpeg::JpegEncoder;
use resvg::{tiny_skia, usvg};

/// What the games of a console are on, which tells those with the same gamepad apart.
enum Medium {
    Cartridge,
    Card,
    Floppy,
    Disc,
    /// Those that have their games inside, or are a screen themselves.
    Screen,
}

/// The colors at the top and the bottom, and what lies behind the gamepad.
fn look(system: System) -> (&'static str, &'static str, Medium) {
    use Medium::{Card, Cartridge, Disc, Floppy, Screen};
    match system {
        System::Atari2600 => ("#d9783a", "#6b2a16", Cartridge),
        System::Atari5200 => ("#5b8fc9", "#1d3560", Cartridge),
        System::Atari7800 => ("#c95a4e", "#511b2c", Cartridge),
        System::Lynx => ("#e0a63c", "#7a3f14", Card),
        System::Jaguar => ("#d8434a", "#4c0f1d", Cartridge),
        System::ColecoVision => ("#4fa3b8", "#173f58", Cartridge),
        System::Intellivision => ("#c79a55", "#5a3820", Cartridge),
        System::Vectrex => ("#58b7d6", "#122b4d", Screen),
        System::Nes => ("#e2574f", "#6d1a2a", Cartridge),
        System::FamicomDisk => ("#f0c04a", "#a04a1c", Floppy),
        System::Snes => ("#a08be0", "#3d2f7c", Cartridge),
        System::Nintendo64 => ("#4fb277", "#14503f", Cartridge),
        System::GameCube => ("#8579d8", "#2c2570", Disc),
        System::Wii => ("#8fd3e8", "#2f7ea6", Disc),
        System::GameBoy => ("#b5c25a", "#4f6a2a", Cartridge),
        System::GameBoyAdvance => ("#8a7be6", "#3a2a86", Cartridge),
        System::NintendoDs => ("#9fb4c9", "#46607c", Card),
        System::VirtualBoy => ("#e23a3a", "#3f0710", Cartridge),
        System::Sg1000 => ("#6fa8d8", "#264a7a", Cartridge),
        System::MasterSystem => ("#e0605a", "#5c1626", Cartridge),
        System::GameGear => ("#4fb5a8", "#174e58", Cartridge),
        System::Genesis => ("#4a80d8", "#14275e", Cartridge),
        System::SegaCd => ("#6b9be6", "#1f2c66", Disc),
        System::Sega32x => ("#e0b24a", "#7a3a1c", Cartridge),
        System::Saturn => ("#7a88c4", "#2a2f5c", Disc),
        System::Dreamcast => ("#f09a4a", "#a8431c", Disc),
        System::PcEngine => ("#f0894a", "#8c2f22", Card),
        System::PcEngineCd => ("#d8647a", "#5c1c48", Disc),
        System::NeoGeo => ("#e8c25a", "#8a5a1c", Cartridge),
        System::NeoGeoPocket => ("#5aa0d8", "#1f3f7c", Cartridge),
        System::WonderSwan => ("#6cc4a4", "#1f665c", Cartridge),
        System::ThreeDo => ("#c8a24f", "#4f3a22", Disc),
        System::Arcade => ("#e05aa8", "#43186c", Screen),
        System::PlayStation => ("#a9b0bd", "#4a5264", Disc),
        System::PlayStation2 => ("#4a6ee0", "#101c56", Disc),
        System::PlayStation3 => ("#c04a55", "#2c1020", Disc),
        System::PlayStationPortable => ("#6fb0c4", "#22455c", Disc),
        System::Xbox => ("#8cc84a", "#2a5c1c", Disc),
        System::Xbox360 => ("#c0d890", "#5c8a34", Disc),
        System::Pc => ("#5a8cc8", "#1c2f54", Screen),
    }
}

/// It, around where nothing is moved to.
fn drawn(medium: &Medium) -> &'static str {
    match medium {
        Medium::Cartridge => {
            r##"<path d="M-120 -165 H120 A14 14 0 0 1 134 -151 V150 H100 V172 H-100 V150 H-134 V-151 A14 14 0 0 1 -120 -165 Z"/>
            <path d="M-92 -122 H92 V52 H-92 Z" fill-opacity="0.14"/>"##
        }
        Medium::Card => {
            r##"<path d="M-104 -165 H76 L118 -123 V151 A14 14 0 0 1 104 165 H-104 A14 14 0 0 1 -118 151 V-151 A14 14 0 0 1 -104 -165 Z"/>
            <path d="M-92 112 H92 V146 H-92 Z" fill-opacity="0.14"/>"##
        }
        Medium::Floppy => {
            r##"<path d="M-126 -165 H126 A12 12 0 0 1 138 -153 V153 A12 12 0 0 1 126 165 H-126 A12 12 0 0 1 -138 153 V-153 A12 12 0 0 1 -126 -165 Z"/>
            <path d="M-100 -140 H100 V-60 H-100 Z M-34 60 H34 V165 H-34 Z" fill-opacity="0.14"/>"##
        }
        Medium::Disc => {
            r##"<path fill-rule="evenodd" d="M-168 0 A168 168 0 1 1 168 0 A168 168 0 1 1 -168 0 Z M-26 0 A26 26 0 1 0 26 0 A26 26 0 1 0 -26 0 Z"/>
            <path fill-rule="evenodd" d="M-62 0 A62 62 0 1 1 62 0 A62 62 0 1 1 -62 0 Z M-26 0 A26 26 0 1 0 26 0 A26 26 0 1 0 -26 0 Z" fill-opacity="0.14"/>"##
        }
        Medium::Screen => {
            r##"<path d="M-146 -150 H146 A16 16 0 0 1 162 -134 V86 A16 16 0 0 1 146 102 H-146 A16 16 0 0 1 -162 86 V-134 A16 16 0 0 1 -146 -150 Z M-40 102 H40 L54 146 H-54 Z"/>
            <path d="M-138 -126 H138 V78 H-138 Z" fill-opacity="0.14"/>"##
        }
    }
}

/// An image of this size, with the medium and the gamepad around `middle`, the latter within
/// `room` and on a floor at `floor`.
struct Sheet {
    size: (u32, u32),
    middle: f32,
    medium: (f32, f32),
    room: (f32, f32),
    floor: f32,
    /// How dark it is made, for texts that are over it.
    dark: f32,
}

const COVER: Sheet = Sheet {
    size: (400, 600),
    middle: 200.0,
    medium: (236.0, 1.0),
    room: (356.0, 300.0),
    floor: 440.0,
    dark: 0.0,
};

/// What it is about is on the right, as texts are on the left.
const BACKGROUND: Sheet = Sheet {
    size: (1280, 720),
    middle: 900.0,
    medium: (300.0, 1.7),
    room: (560.0, 400.0),
    floor: 520.0,
    dark: 0.35,
};

impl Sheet {
    fn svg(&self, system: System) -> Result<String> {
        let (top, bottom, medium) = look(system);
        let medium = drawn(&medium);
        let gamepad = Drawing::of(system).gamepad();
        let drawing = usvg::Tree::from_str(&gamepad, &usvg::Options::default())?;
        // They are of all shapes, and stand on one line.
        let there = drawing.root().abs_bounding_box();
        let scale = (self.room.0 / there.width()).min(self.room.1 / there.height());
        let x = self.middle - scale * (there.left() + there.width() / 2.0);
        let y = self.floor - scale * there.bottom();
        let shade = scale * there.width() / 2.0;
        // Inside of another one it would be as large as that.
        let size = format!(
            r#"<svg width="{}" height="{}" "#,
            Drawing::WIDTH,
            Drawing::HEIGHT
        );
        let gamepad = gamepad.replacen("<svg ", &size, 1);
        let (width, height) = self.size;
        let (middle, floor, dark) = (self.middle, self.floor, self.dark);
        let (medium_at, medium_scale) = self.medium;
        Ok(format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}">
            <defs>
                <linearGradient id="sheet" x1="0" y1="0" x2="0.35" y2="1">
                    <stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{bottom}"/>
                </linearGradient>
                <radialGradient id="shade">
                    <stop offset="0" stop-color="#000" stop-opacity="0.45"/>
                    <stop offset="1" stop-color="#000" stop-opacity="0"/>
                </radialGradient>
            </defs>
            <path d="M0 0 H{width} V{height} H0 Z" fill="url(#sheet)"/>
            <g transform="translate({middle} {medium_at}) rotate(-9) scale({medium_scale})"
                fill="#fff" fill-opacity="0.2">{medium}</g>
            <ellipse cx="{middle}" cy="{}" rx="{shade}" ry="30" fill="url(#shade)"/>
            <g transform="translate({x} {y}) scale({scale})">{gamepad}</g>
            <path d="M0 0 H{width} V{height} H0 Z" fill="#000" fill-opacity="{dark}"/>
            </svg>"##,
            floor + 2.0
        ))
    }

    fn write(&self, system: System, file: &Path) -> Result<()> {
        let tree = usvg::Tree::from_str(&self.svg(system)?, &usvg::Options::default())?;
        let (width, height) = self.size;
        let mut pixels = tiny_skia::Pixmap::new(width, height).context("no room for it")?;
        resvg::render(
            &tree,
            tiny_skia::Transform::identity(),
            &mut pixels.as_mut(),
        );
        // Nothing of it is transparent, so these are the colors as they are.
        let image = image::RgbaImage::from_raw(width, height, pixels.take())
            .context("no image of that size")?;
        let image = image::DynamicImage::from(image).into_rgb8();
        let mut out = std::fs::File::create(file)?;
        JpegEncoder::new_with_quality(&mut out, 92).encode_image(&image)?;
        Ok(())
    }
}

fn main() -> Result<()> {
    let consoles = hub_library::about::source();
    for system in System::ALL {
        let folder = consoles.join(system.folder());
        for (sheet, name) in [(COVER, "cover.jpg"), (BACKGROUND, "fanart.jpg")] {
            let file = folder.join(name);
            sheet
                .write(system, &file)
                .with_context(|| format!("drawing {}", file.display()))?;
        }
    }
    Ok(())
}
