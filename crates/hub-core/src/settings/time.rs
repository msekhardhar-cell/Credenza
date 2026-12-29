//! How dates and times are shown.

use crate::time::{ClockStyle, DateStyle, Moment, TimeStyle, TimeZone};

use super::{Action, Page, Row, SettingsPages, SettingsRequest, ViewControl};

/// What the styles are shown by: a day that cannot be taken for a month.
const EXAMPLE: Moment = Moment {
    year: 2026,
    month: 12,
    day: 26,
    weekday: 5,
    hour: 0,
    minute: 0,
};

impl SettingsPages {
    pub(super) fn time_rows(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let time = self.preferences.time;
        let with_clock = |clock| TimeStyle { clock, ..time };
        let with_date = |date| TimeStyle { date, ..time };
        let clock = self.choice(
            texts.clock,
            &ClockStyle::ALL,
            time.clock,
            |clock| (texts.clock_style)(clock).into(),
            |clock| SettingsRequest::Time(with_clock(clock)),
        );
        let other = SettingsRequest::Time(TimeStyle {
            shows_date: !time.shows_date,
            ..time
        });
        let date = Row::new(texts.date, Action::Request(other))
            .control(ViewControl::Switch(time.shows_date));
        let style = self.choice(
            texts.date_style,
            &DateStyle::ALL,
            time.date,
            |date| with_date(date).day(&EXAMPLE, self.texts()),
            |date| SettingsRequest::Time(with_date(date)),
        );
        vec![clock, date, style, self.zone_setting()]
    }

    /// The setting for the time zone.
    pub(super) fn zone_setting(&self) -> Row {
        let texts = &self.texts().settings;
        let zone = self.preferences.time.zone;
        let zone = zone.map_or(texts.system_zone.into(), TimeZone::city);
        Row::new(texts.time_zone, Action::Open(Page::Regions)).value(zone)
    }

    /// The parts of the world, after what the system says. One without cities is a time zone by
    /// itself.
    pub(super) fn regions(&self) -> Vec<Row> {
        let chosen = self.preferences.time.zone;
        let system = self
            .zone_row(self.texts().settings.system_zone, None)
            .chosen(chosen.is_none());
        let regions = TimeZone::regions().into_iter().map(|region| {
            if let Some(zone) = TimeZone::named(region) {
                return self
                    .zone_row(region, Some(zone))
                    .chosen(chosen == Some(zone));
            }
            let city = chosen.filter(|zone| zone.region() == region);
            Row::new(region, Action::Open(Page::Zones(region)))
                .value(city.map_or(String::new(), TimeZone::city))
        });
        std::iter::once(system).chain(regions).collect()
    }

    pub(super) fn zones(&self, region: &str) -> Vec<Row> {
        let chosen = self.preferences.time.zone;
        let zones = zones_of(region).into_iter();
        let rows = zones.map(|(city, zone)| {
            self.zone_row(&city, Some(zone))
                .chosen(chosen == Some(zone))
        });
        rows.collect()
    }

    /// Which row of a region the chosen time zone is, or the first.
    pub(super) fn zone_in(&self, region: &str) -> usize {
        let chosen = self.preferences.time.zone;
        let mut zones = zones_of(region).into_iter();
        let at = zones.position(|(_, zone)| Some(zone) == chosen);
        at.unwrap_or(0)
    }

    /// The row that chooses `zone`.
    fn zone_row(&self, label: &str, zone: Option<TimeZone>) -> Row {
        let time = TimeStyle {
            zone,
            ..self.preferences.time
        };
        Row::new(label, Action::Finish(SettingsRequest::Time(time)))
    }
}

/// The time zones of a region, by the names people look for.
fn zones_of(region: &str) -> Vec<(String, TimeZone)> {
    let zones = TimeZone::all().filter(|zone| zone.region() == region);
    let mut zones: Vec<_> = zones.map(|zone| (zone.city(), zone)).collect();
    zones.sort_by(|(one, _), (other, _)| one.cmp(other));
    zones
}
