//! What is read from the files of tracks on threads of its own: texts, pictures
//! and lyrics.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result};
use hub_colors::Colors;
use image::imageops::FilterType;
use image::{ImageReader, RgbaImage};
use slint::{Rgba8Pixel, SharedPixelBuffer};

use crate::lyrics::Lyrics;
use crate::track::Track;

/// The most pixels a side of a picture is shown with, on a screen of 4K.
const LARGEST: u32 = 1080;
/// The most a side may have. Beyond that it is no cover.
const LIMIT: u32 = 16_384;
/// After how many tracks to tell what was read.
const AT_ONCE: usize = 64;

pub type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// How wide the round picture on a record is.
const LABEL: u32 = 384;

/// The picture of a track.
pub struct Cover {
    pub pixels: Pixels,
    /// What goes with it.
    pub colors: Colors,
    /// The same in a circle, as on a record.
    pub label: Pixels,
}

/// The picture of `track`, if there is one, given to `done` on another thread.
pub fn read_cover(track: Track, done: impl FnOnce(Option<Cover>) + Send + 'static) {
    spawn("cover", move || {
        let name = track.name();
        let picture = track.picture().map(|bytes| decode(&bytes));
        done(picture.and_then(|picture| {
            picture
                .inspect_err(|error| tracing::warn!(track = name, "no cover: {error:#}"))
                .ok()
        }));
    });
}

/// The lyrics of `track`, if there are any, given to `done` on another thread.
pub fn read_lyrics(track: Track, done: impl FnOnce(Option<Lyrics>) + Send + 'static) {
    spawn("lyrics", move || done(track.lyrics()));
}

fn decode(bytes: &[u8]) -> Result<Cover> {
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes));
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(LIMIT);
    limits.max_image_height = Some(LIMIT);
    reader.limits(limits);
    let reader = reader.with_guessed_format()?;
    let picture = reader.decode().context("the picture is broken")?;
    let picture = if picture.width().max(picture.height()) > LARGEST {
        picture.thumbnail(LARGEST, LARGEST)
    } else {
        picture
    };
    let label = picture.resize_to_fill(LABEL, LABEL, FilterType::Triangle);
    let mut label = label.into_rgba8();
    let radius = LABEL as f32 / 2.0;
    for (x, y, pixel) in label.enumerate_pixels_mut() {
        let far = (x as f32 + 0.5 - radius).hypot(y as f32 + 0.5 - radius);
        // The edge is smooth.
        let covered = (radius - far).clamp(0.0, 1.0);
        pixel.0[3] = (f32::from(pixel.0[3]) * covered) as u8;
    }
    let picture = picture.into_rgba8();
    Ok(Cover {
        colors: hub_colors::of_picture(picture.as_raw()),
        pixels: pixels(&picture),
        label: pixels(&label),
    })
}

fn pixels(picture: &RgbaImage) -> Pixels {
    Pixels::clone_from_slice(picture.as_raw(), picture.width(), picture.height())
}

/// How long each of these `tracks` is, given to `done` on another thread.
pub fn read_lengths(
    tracks: Vec<(u64, Track)>,
    done: impl FnOnce(Vec<(u64, Option<Duration>)>) + Send + 'static,
) {
    spawn("lengths", move || {
        let lengths = tracks.into_iter().map(|(id, track)| (id, track.length()));
        done(lengths.collect());
    });
}

/// Reads the tags of a whole queue, one queue at a time.
#[derive(Default)]
pub struct Tags {
    /// Counts the queues.
    newest: Arc<AtomicU64>,
}

impl Tags {
    /// Gives `found` what is in the tags of these `tracks`, some at a time and on another
    /// thread. Those of an earlier call are left.
    pub fn read(
        &self,
        tracks: Vec<(u64, Track)>,
        found: impl Fn(Vec<(u64, Track)>) + Send + 'static,
    ) {
        let this = self.newest.fetch_add(1, Ordering::Relaxed) + 1;
        if tracks.is_empty() {
            return;
        }
        let newest = self.newest.clone();
        spawn("tags", move || {
            for tracks in tracks.chunks(AT_ONCE) {
                if newest.load(Ordering::Relaxed) != this {
                    return;
                }
                let mut tracks = tracks.to_vec();
                for (_, track) in &mut tracks {
                    track.read_tags();
                }
                // Nothing to tell about those without tags.
                tracks.retain(|(_, track)| !track.is_unknown());
                if !tracks.is_empty() {
                    found(tracks);
                }
            }
        });
    }
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().name(name.into()).spawn(work);
    if let Err(error) = thread {
        tracing::error!(%error, "cannot start a thread");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_pictures_are_made_smaller_and_broken_ones_told() {
        let mut bytes = std::io::Cursor::new(Vec::new());
        let picture = image::RgbImage::from_pixel(2160, 1080, image::Rgb([200, 10, 10]));
        let written = picture.write_to(&mut bytes, image::ImageFormat::Png);
        written.unwrap();
        let cover = decode(bytes.get_ref()).unwrap();
        let (pixels, colors) = (cover.pixels, cover.colors);
        assert_eq!((pixels.width(), pixels.height()), (1080, 540));
        assert_eq!(pixels.as_slice()[0], Rgba8Pixel::new(200, 10, 10, 255));
        assert_ne!(colors, Colors::default());
        let label = |x: u32, y: u32| cover.label.as_slice()[(y * LABEL + x) as usize].a;
        assert_eq!((label(0, 0), label(LABEL / 2, LABEL / 2)), (0, 255));
        assert!(decode(b"no picture").is_err());
    }
}
