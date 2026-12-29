//! Where on the screen the player is.

use smithay::utils::{Logical, Point, Rectangle, Size};

/// A part of the screen, in fractions of it, so that it is the same on any.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Region {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Region {
    /// The whole screen.
    pub const WHOLE: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };

    /// Reads `x,y,width,height`. Nothing if some of it would not be on the screen.
    pub fn parse(text: &str) -> Option<Self> {
        let numbers: Result<Vec<f64>, _> = text.split(',').map(str::parse).collect();
        let &[x, y, width, height] = numbers.ok()?.as_slice() else {
            return None;
        };
        // Sums of fractions are not exact.
        let fits = |from: f64, size: f64| from >= 0.0 && size > 0.0 && from + size <= 1.0 + 1e-6;
        (fits(x, width) && fits(y, height)).then_some(Self {
            x,
            y,
            width,
            height,
        })
    }

    /// The pixels of it on a screen of this `size`. An even number each way, as some players take
    /// no other, and never none.
    pub fn on(self, size: Size<i32, Logical>) -> Rectangle<i32, Logical> {
        let along = |from: f64, part: f64, whole: i32| {
            let start = (from * f64::from(whole)).round() as i32;
            let length = (part * f64::from(whole)).round() as i32;
            // A screen with an odd size is still to be filled.
            let length = if length == whole { whole } else { length & !1 };
            (start, length.max(2))
        };
        let (x, width) = along(self.x, self.width, size.w);
        let (y, height) = along(self.y, self.height, size.h);
        Rectangle::new((x, y).into(), (width, height).into())
    }
}

/// Where something of this `size` is, in the middle of `area`.
pub fn centered(size: Size<i32, Logical>, area: Rectangle<i32, Logical>) -> Point<i32, Logical> {
    let rest = area.size.to_point() - size.to_point();
    area.loc + Point::from((rest.x / 2, rest.y / 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(region: &str, width: i32, height: i32) -> (i32, i32, i32, i32) {
        let area = Region::parse(region).unwrap().on((width, height).into());
        (area.loc.x, area.loc.y, area.size.w, area.size.h)
    }

    #[test]
    fn a_region_is_the_same_part_of_any_screen() {
        assert_eq!(pixels("0,0,1,1", 1920, 1080), (0, 0, 1920, 1080));
        assert_eq!(
            pixels("0.125,0.125,0.75,0.75", 1920, 1080),
            (240, 135, 1440, 810)
        );
        assert_eq!(
            pixels("0.125,0.125,0.75,0.75", 1280, 800),
            (160, 100, 960, 600)
        );
    }

    #[test]
    fn its_sizes_are_even_unless_it_is_the_whole_screen() {
        assert_eq!(pixels("0,0,0.5,0.5", 1366, 767), (0, 0, 682, 384));
        assert_eq!(pixels("0,0,1,1", 1367, 767), (0, 0, 1367, 767));
        assert_eq!(pixels("0,0,0.0001,1", 100, 100), (0, 0, 2, 100));
    }

    #[test]
    fn what_is_not_on_the_screen_is_no_region() {
        for text in [
            "",
            "0,0,1",
            "0,0,1,1,1",
            "0.5,0,0.6,1",
            "-0.1,0,1,1",
            "0,0,0,1",
            "a,0,1,1",
            "0,0,NaN,1",
        ] {
            assert_eq!(Region::parse(text), None, "{text}");
        }
        assert!(Region::parse("0.1,0.2,0.9,0.8").is_some());
    }

    #[test]
    fn what_is_smaller_is_in_the_middle() {
        let area = Rectangle::new((100, 50).into(), (800, 600).into());
        assert_eq!(centered((400, 300).into(), area), (300, 200).into());
        assert_eq!(centered((800, 600).into(), area), (100, 50).into());
        assert_eq!(centered((1000, 600).into(), area), (0, 50).into());
    }
}
