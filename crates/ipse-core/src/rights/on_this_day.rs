//! On this day, for the AI's `now` answer (issue #275): what happened on today's day
//! and month in past years, from the events the client may read. Routine series and
//! crowds are left out as in "most often with" (issue #264,
//! [`crate::search::COMPANY_RULE`]).

use std::collections::HashMap;

use jiff::Timestamp;
use jiff::civil::Date;
use serde::Serialize;

use super::Access;

/// The most events [`Access::on_this_day`] returns.
pub const MAX_ON_THIS_DAY: usize = 5;

/// How many years back "on this day" looks.
const YEARS_BACK: i16 = 20;

/// Rank of an event with no place, between a rare place and a usual one.
const NO_PLACE_RANK: u32 = 3;

/// One event of a past year that fell on today's day and month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OnThisDayOut {
    /// How many years ago.
    pub years_ago: i16,
    /// The event's day, `YYYY-MM-DD`.
    pub date: String,
    /// The event's file id, for `get`.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its place, as a link or text, when this client may read it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// Who was there, as links or text this client may read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<String>,
}

impl Access<'_> {
    /// The events of past years that fell on today's day and month in the vault's time
    /// zone, at most [`MAX_ON_THIS_DAY`]: events at a place seen in few events come
    /// first, then the most recent year (issue #275). Repeating work events, crowds and
    /// every event this client may not read are left out.
    #[must_use]
    pub fn on_this_day(&self) -> Vec<OnThisDayOut> {
        let today = Timestamp::now()
            .to_zoned_datetime(self.time_zone().clone())
            .date();
        self.on_this_day_at(today)
    }

    /// [`Access::on_this_day`] for the day `today`.
    #[must_use]
    pub fn on_this_day_at(&self, today: Date) -> Vec<OnThisDayOut> {
        let index = &self.gateway.index;
        let reads = |c: &crate::vault::Category| self.reads(c.as_str());
        let left_out = index.left_out_of_company(reads);
        let series = self.series();
        let same_day = |d: Date| {
            d.month() == today.month()
                && d.day() == today.day()
                && d.year() < today.year()
                && d.year() >= today.year() - YEARS_BACK
        };
        // How many events each place holds: the fewer, the more it says.
        let mut at_place: HashMap<String, u32> = HashMap::new();
        for event in index.events(reads, |_| true) {
            if let Some(place) = event.place {
                *at_place.entry(place.to_ascii_lowercase()).or_default() += 1;
            }
        }
        let mut found: Vec<(u32, OnThisDayOut)> = Vec::new();
        for event in index.events(reads, |e| same_day(e.start.date())) {
            let Some(entry) = self.entry(event.path) else {
                continue;
            };
            if left_out.contains_text(&entry.id) || series.contains_key(&entry.id) {
                continue;
            }
            let date = event.start.date();
            let rank = event.place.map_or(NO_PLACE_RANK, |p| {
                at_place
                    .get(&p.to_ascii_lowercase())
                    .copied()
                    .unwrap_or(NO_PLACE_RANK)
            });
            found.push((
                rank,
                OnThisDayOut {
                    years_ago: today.year() - date.year(),
                    date: date.to_string(),
                    id: entry.id,
                    title: entry.name.unwrap_or_default(),
                    place: entry.place,
                    with: entry.participants,
                },
            ));
        }
        found.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.years_ago.cmp(&b.1.years_ago))
                .then_with(|| a.1.id.cmp(&b.1.id))
        });
        found.truncate(MAX_ON_THIS_DAY);
        found.into_iter().map(|(_, out)| out).collect()
    }
}
