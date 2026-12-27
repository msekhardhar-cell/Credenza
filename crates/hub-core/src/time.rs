//! The date and the time of day, as they are shown (ADR-0068). What time it is, the adapter says.

use crate::language::Texts;

/// How the time of day is shown.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ClockStyle {
    /// As 22:56.
    #[default]
    Hours24,
    /// As 10:56 PM.
    Hours12,
    /// Not in the bar at the top. Elsewhere it is as 22:56.
    Off,
}

impl ClockStyle {
    /// Every style, in the order to offer them.
    pub const ALL: [Self; 3] = [Self::Hours24, Self::Hours12, Self::Off];
}

/// How a date is shown.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum DateStyle {
    /// As 2026-12-26.
    #[default]
    Iso,
    /// As 26 Dec 2026.
    DayFirst,
    /// As Dec 26, 2026.
    MonthFirst,
}

impl DateStyle {
    /// Every style, in the order to offer them.
    pub const ALL: [Self; 3] = [Self::Iso, Self::DayFirst, Self::MonthFirst];
}

/// The names of all time zones that are offered: those of zone.tab in the database of IANA, one
/// for each place where people have their own. Older names for the same places are left out.
const ZONES: &str = include_str!("zones.txt");

/// A time zone, by its name in the database of IANA, such as `Asia/Ho_Chi_Minh`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TimeZone(&'static str);

impl TimeZone {
    /// All there are to choose from, sorted by name.
    pub fn all() -> impl Iterator<Item = Self> {
        ZONES.lines().map(Self)
    }

    /// The one with this name.
    pub fn named(name: &str) -> Option<Self> {
        Self::all().find(|zone| zone.0 == name)
    }

    /// Its name.
    pub fn name(self) -> &'static str {
        self.0
    }

    /// The part of the world it is in.
    pub fn region(self) -> &'static str {
        self.0.split_once('/').map_or(self.0, |(region, _)| region)
    }

    /// The city it is named after, for people, with what that is in if the name has it.
    pub fn city(self) -> String {
        let place = self.0.split_once('/').map_or(self.0, |(_, place)| place);
        let place = match place.split_once('/') {
            Some((state, city)) => format!("{city}, {state}"),
            None => place.into(),
        };
        place.replace('_', " ")
    }

    /// The parts of the world, sorted by name.
    pub fn regions() -> Vec<&'static str> {
        let mut regions: Vec<_> = Self::all().map(Self::region).collect();
        regions.dedup();
        regions
    }
}

/// How dates and times are shown.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct TimeStyle {
    /// The time of day.
    pub clock: ClockStyle,
    /// Whether the date is in the bar at the top, too.
    pub shows_date: bool,
    /// A date.
    pub date: DateStyle,
    /// Where it is that time; `None` for where the system says.
    pub zone: Option<TimeZone>,
}

/// A date and a time of day, in the time zone it is shown in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Moment {
    /// The year.
    pub year: i32,
    /// The month, from 1.
    pub month: u32,
    /// The day of the month, from 1.
    pub day: u32,
    /// The day of the week, from 0 for Monday.
    pub weekday: u32,
    /// The hour, from 0 to 23.
    pub hour: u32,
    /// The minute.
    pub minute: u32,
}

impl TimeStyle {
    /// The time of day of `moment`.
    pub fn time(&self, moment: &Moment, texts: &Texts) -> String {
        let Moment { hour, minute, .. } = *moment;
        match self.clock {
            ClockStyle::Hours24 | ClockStyle::Off => format!("{hour:02}:{minute:02}"),
            ClockStyle::Hours12 => {
                let half = texts.dates.halves[usize::from(hour >= 12)];
                format!("{}:{minute:02} {half}", (hour + 11) % 12 + 1)
            }
        }
    }

    /// The date of `moment`.
    pub fn day(&self, moment: &Moment, texts: &Texts) -> String {
        let Moment {
            year, month, day, ..
        } = *moment;
        let name = named(&texts.dates.months, month.saturating_sub(1));
        match self.date {
            DateStyle::Iso => format!("{year:04}-{month:02}-{day:02}"),
            DateStyle::DayFirst => format!("{day} {name} {year}"),
            DateStyle::MonthFirst => format!("{name} {day}, {year}"),
        }
    }

    /// The time for the bar at the top. Empty if there is to be none.
    pub fn bar_time(&self, now: &Moment, texts: &Texts) -> String {
        match self.clock {
            ClockStyle::Off => String::new(),
            _ => self.time(now, texts),
        }
    }

    /// The date for the bar at the top, without the year. Empty if there is to be none.
    pub fn bar_date(&self, now: &Moment, texts: &Texts) -> String {
        if !self.shows_date {
            return String::new();
        }
        let weekday = named(&texts.dates.weekdays, now.weekday);
        let month = named(&texts.dates.months, now.month.saturating_sub(1));
        match self.date {
            DateStyle::Iso | DateStyle::DayFirst => format!("{weekday} {} {month}", now.day),
            DateStyle::MonthFirst => format!("{weekday}, {month} {}", now.day),
        }
    }
}

fn named(names: &[&'static str], at: u32) -> &'static str {
    names.get(at as usize).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::Language;

    fn at(hour: u32) -> Moment {
        Moment {
            year: 2026,
            month: 12,
            day: 6,
            weekday: 6,
            hour,
            minute: 5,
        }
    }

    #[test]
    fn a_time_is_shown_in_each_style() {
        let texts = Language::English.texts();
        let with = |clock| TimeStyle {
            clock,
            ..TimeStyle::default()
        };
        let half = with(ClockStyle::Hours12);
        let shown = [0, 1, 11, 12, 13, 23].map(|hour| half.time(&at(hour), texts));
        let right = [
            "12:05 AM", "1:05 AM", "11:05 AM", "12:05 PM", "1:05 PM", "11:05 PM",
        ];
        assert_eq!(shown, right);
        assert_eq!(with(ClockStyle::Hours24).time(&at(0), texts), "00:05");
        let off = with(ClockStyle::Off);
        assert_eq!(off.time(&at(23), texts), "23:05");
        assert_eq!(off.bar_time(&at(23), texts), "");
    }

    #[test]
    fn a_date_is_shown_in_each_style() {
        let texts = Language::English.texts();
        let shown = DateStyle::ALL.map(|date| {
            let style = TimeStyle {
                date,
                shows_date: true,
                ..TimeStyle::default()
            };
            (style.day(&at(0), texts), style.bar_date(&at(0), texts))
        });
        let right = [
            ("2026-12-06", "Sun 6 Dec"),
            ("6 Dec 2026", "Sun 6 Dec"),
            ("Dec 6, 2026", "Sun, Dec 6"),
        ];
        let right = right.map(|(day, bar)| (day.to_string(), bar.to_string()));
        assert_eq!(shown, right);
        assert_eq!(TimeStyle::default().bar_date(&at(0), texts), "");
    }

    #[test]
    fn a_time_zone_has_a_region_and_a_city() {
        let zone = TimeZone::named("Asia/Ho_Chi_Minh").unwrap();
        assert_eq!((zone.region(), &*zone.city()), ("Asia", "Ho Chi Minh"));
        let deep = TimeZone::named("America/Argentina/Buenos_Aires").unwrap();
        assert_eq!(deep.city(), "Buenos Aires, Argentina");
        assert_eq!(TimeZone::named("Mars/Olympus_Mons"), None);
        let regions = TimeZone::regions();
        assert!(regions.is_sorted() && regions.contains(&"Europe"));
        assert_eq!(regions.last(), Some(&"UTC"));
    }
}
