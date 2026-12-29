use super::*;
use crate::time::{ClockStyle, DateStyle, TimeStyle, TimeZone};

/// The page about dates and times, as `time` is set.
fn page(time: TimeStyle) -> SettingsPages {
    let mut pages = pages(Preferences {
        time,
        ..preferences()
    });
    press(&mut pages, &[Confirm, Down, Down, Down, Down, Confirm]);
    pages
}

fn values(pages: &SettingsPages) -> Vec<String> {
    let rows = pages.view().rows.into_iter();
    rows.map(|row| row.value).collect()
}

#[test]
fn the_styles_are_chosen_by_examples() {
    let usual = TimeStyle::default();
    let mut pages = page(usual);
    let shown = ["24-hour", "", "2026-12-26", "Same as the system"];
    assert_eq!(values(&pages), shown);
    let asked = |time| Some(SettingsRequest::Time(time));
    let off = TimeStyle {
        clock: ClockStyle::Off,
        ..usual
    };
    let last = [&[Confirm][..], &[Down; 9], &[Confirm]].concat();
    assert_eq!(press(&mut pages, &last), asked(off));
    let date = TimeStyle {
        shows_date: true,
        ..usual
    };
    assert_eq!(press(&mut pages, &[Down, Confirm]), asked(date));
    let day_first = TimeStyle {
        date: DateStyle::DayFirst,
        ..usual
    };
    press(&mut pages, &[Down, Confirm]);
    assert_eq!(labels(&pages)[0], "2026-12-26 ✓");
    assert_eq!(press(&mut pages, &[Down, Confirm]), asked(day_first));
}

#[test]
fn a_time_zone_is_chosen_by_region_and_city() {
    let usual = TimeStyle::default();
    let mut pages = page(usual);
    press(&mut pages, &[Down, Down, Down, Confirm]);
    let regions = pages.view().rows;
    assert_eq!(regions[0].control, ViewControl::Chosen);
    let asia = regions.iter().position(|row| row.label == "Asia").unwrap();
    press(&mut pages, &vec![Down; asia]);
    press(&mut pages, &[Confirm]);
    let zone = TimeZone::named("Asia/Aden");
    let chosen = press(&mut pages, &[Confirm]);
    let chosen_time = TimeStyle { zone, ..usual };
    assert_eq!(chosen, Some(SettingsRequest::Time(chosen_time)));
    // All there was to do about it.
    assert_eq!(pages.view().page, "Time");
}

#[test]
fn the_chosen_time_zone_is_where_its_region_opens() {
    let zone = TimeZone::named("Asia/Ho_Chi_Minh");
    let time = TimeStyle {
        zone,
        ..TimeStyle::default()
    };
    let mut pages = page(time);
    assert_eq!(values(&pages)[3], "Ho Chi Minh");
    press(&mut pages, &[Down, Down, Down, Confirm]);
    let regions = pages.view().rows;
    let asia = regions.iter().position(|row| row.label == "Asia").unwrap();
    assert_eq!(regions[asia].value, "Ho Chi Minh");
    press(&mut pages, &vec![Down; asia]);
    press(&mut pages, &[Confirm]);
    let view = pages.view();
    let focused = &view.rows[view.focused];
    assert_eq!(focused.label, "Ho Chi Minh");
    assert_eq!(focused.control, ViewControl::Chosen);
    // Back to what the system says.
    let first = press(&mut pages, &[Back, Up, Up, Up, Up, Up, Up, Confirm]);
    assert_eq!(first, Some(SettingsRequest::Time(TimeStyle::default())));
}
