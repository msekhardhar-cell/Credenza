//! The colors of a cover, for what is around it and for what moves with the music.

/// Red, green and blue, each from 0 to 1.
pub type Color = [f32; 3];

/// Two colors that go together.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Colors {
    /// For what is quiet.
    pub low: Color,
    /// For what is loud.
    pub high: Color,
}

/// Without a cover, or with one that has no colors.
impl Default for Colors {
    fn default() -> Self {
        Self {
            low: [0.30, 0.38, 0.92],
            high: [0.82, 0.46, 0.94],
        }
    }
}

/// How colorful and how light [`Colors::ground`] is.
const GROUND: (f32, f32) = (0.62, 0.21);

impl Colors {
    /// One to have light text on, and around what they are of: the first of them, but dark.
    pub fn ground(&self) -> Color {
        let (hue, ..) = hsv(self.low);
        rgb(hue, GROUND.0, GROUND.1)
    }
}

/// How finely colors are told apart.
const HUES: usize = 24;
/// How far apart the two are at least, of [`HUES`].
const APART: usize = 3;
/// How many pixels are looked at, at most.
const LOOKED_AT: usize = 20_000;

/// The two that stand out in a picture, given as red, green, blue and alpha by turns.
pub fn of_picture(bytes: &[u8]) -> Colors {
    let (pixels, _) = bytes.as_chunks::<4>();
    // How much there is of each hue: the more colorful, the more it counts.
    let mut hues = [0.0_f32; HUES];
    let step = pixels.len().div_ceil(LOOKED_AT).max(1);
    for [red, green, blue, _] in pixels.iter().step_by(step) {
        let (hue, saturation, value) =
            hsv([*red, *green, *blue].map(|part| f32::from(part) / 255.0));
        hues[(hue * HUES as f32) as usize % HUES] += saturation * saturation * value;
    }
    let looked_at = pixels.len().div_ceil(step).max(1) as f32;
    let strongest = |hues: &[f32; HUES], far_from: Option<usize>| {
        let far = |hue: &usize| {
            far_from.is_none_or(|other| {
                let apart = hue.abs_diff(other);
                apart.min(HUES - apart) >= APART
            })
        };
        let hue = (0..HUES).filter(far);
        hue.max_by(|one, other| hues[*one].total_cmp(&hues[*other]))
    };
    let Some(first) = strongest(&hues, None).filter(|hue| hues[*hue] / looked_at > 0.01) else {
        return Colors::default();
    };
    let second = strongest(&hues, Some(first)).filter(|hue| hues[*hue] > hues[first] * 0.08);
    // A picture with one color gets one beside it.
    let second = second.unwrap_or((first + 2) % HUES);
    let bright =
        |hue: usize, saturation, value| rgb((hue as f32 + 0.5) / HUES as f32, saturation, value);
    Colors {
        low: bright(first, 0.78, 0.86),
        high: bright(second, 0.62, 1.0),
    }
}

fn hsv([red, green, blue]: Color) -> (f32, f32, f32) {
    let high = red.max(green).max(blue);
    let range = high - red.min(green).min(blue);
    if range <= 0.0 {
        return (0.0, 0.0, high);
    }
    let sixth = if high == red {
        ((green - blue) / range).rem_euclid(6.0)
    } else if high == green {
        (blue - red) / range + 2.0
    } else {
        (red - green) / range + 4.0
    };
    (sixth / 6.0, range / high, high)
}

fn rgb(hue: f32, saturation: f32, value: f32) -> Color {
    [5.0, 3.0, 1.0].map(|part| {
        let at = (part + hue * 6.0).rem_euclid(6.0);
        value - value * saturation * at.min(4.0 - at).clamp(0.0, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(parts: &[([u8; 3], usize)]) -> Vec<u8> {
        let parts = parts.iter();
        let bytes =
            parts.flat_map(|([red, green, blue], count)| [*red, *green, *blue, 255].repeat(*count));
        bytes.collect()
    }

    #[test]
    fn the_colors_that_stand_out_are_found() {
        let white = ([240, 240, 240], 5000);
        let both = picture(&[white, ([200, 20, 20], 900), ([20, 40, 190], 400)]);
        let Colors { low, high } = of_picture(&both);
        assert!(low[0] > 0.8 && low[1] < 0.4 && low[2] < 0.4, "{low:?}");
        assert!(high[2] > 0.9 && high[0] < 0.6, "{high:?}");
        let one = of_picture(&picture(&[white, ([20, 190, 30], 900)]));
        assert!(one.low[1] > 0.8 && one.high[1] > 0.8 && one.low != one.high);
    }

    #[test]
    fn without_colors_there_are_the_usual_ones() {
        assert_eq!(
            of_picture(&picture(&[([90, 90, 92], 900)])),
            Colors::default()
        );
        assert_eq!(of_picture(&[]), Colors::default());
    }

    #[test]
    fn light_text_can_be_read_on_every_ground() {
        let light = |color: Color| {
            let parts = color.map(|part| match part {
                part if part <= 0.04045 => part / 12.92,
                part => ((part + 0.055) / 1.055).powf(2.4),
            });
            0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2]
        };
        // The quiet color of the shell.
        let quiet = light([0.64, 0.68, 0.79]);
        for hue in 0..HUES {
            let low = rgb(hue as f32 / HUES as f32, 0.78, 0.86);
            let ground = Colors { low, high: low }.ground();
            let contrast = (quiet + 0.05) / (light(ground) + 0.05);
            assert!(contrast > 4.5, "{hue}: {contrast}");
            assert!((hsv(ground).0 - hsv(low).0).abs() < 0.01, "{hue}");
        }
    }

    #[test]
    fn hues_go_there_and_back() {
        for color in [[1.0, 0.5, 0.0], [0.2, 0.8, 0.4], [0.3, 0.1, 0.9]] {
            let (hue, saturation, value) = hsv(color);
            let back = rgb(hue, saturation, value);
            let near = back
                .iter()
                .zip(color)
                .all(|(one, other)| (one - other).abs() < 0.001);
            assert!(near, "{color:?} {back:?}");
        }
    }
}
