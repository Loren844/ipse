//! People the person has not seen in a while, for the AI's `now` answer (issue #273):
//! the usual rhythm of each person, from the events the client may read, and those
//! well past it. Routine series and crowds are left out as in "most often with"
//! (issue #264, [`crate::search::COMPANY_RULE`]).

use jiff::Timestamp;
use jiff::civil::Date;
use serde::Serialize;

use super::Access;
use super::browse::LinkOut;
use crate::slug::to_file_stem;
use crate::vault::{LinkOrText, MemoryFile, WikiLink};

/// The most people [`Access::lost_touch`] returns.
pub const MAX_LOST_TOUCH: usize = 5;

/// Days someone must have been seen on to have a rhythm: four days make three gaps.
const MIN_DAYS_SEEN: usize = 4;

/// The recent gaps that make the usual rhythm: the last six.
const RHYTHM_GAPS: usize = 6;

/// Someone seen less often than every three months is not someone close.
const MAX_USUAL_GAP_DAYS: i64 = 90;

/// A silence shorter than this is not drifting away, whatever the rhythm.
const MIN_SILENCE_DAYS: i64 = 28;

/// A silence is long when it lasts this many usual gaps.
const SILENCE_FACTOR: i64 = 3;

/// Someone not seen for this long is no longer a recent loss.
const FORGOTTEN_AFTER_DAYS: i64 = 730;

/// Someone the person used to see regularly and has not seen for much longer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LostTouchOut {
    /// Who.
    pub person: LinkOut,
    /// The last day they were seen, `YYYY-MM-DD`.
    pub last_seen: String,
    /// Days since then.
    pub days_since: i64,
    /// Their usual gap between two meetings, in days.
    pub usual_gap_days: i64,
}

impl Access<'_> {
    /// The people this client may read whom the person used to see regularly and has
    /// not seen for at least three of their usual gaps (and four weeks), the longest
    /// silence compared with the rhythm first, at most [`MAX_LOST_TOUCH`] (issue #273).
    /// The rhythm is the median of the last gaps between days they were seen; someone
    /// with fewer than four days, a gap over three months, an event still to come, or
    /// not seen for two years is left out; so is anyone whose file has a former
    /// relation (`ex`, `former…`, `ancien…`) or a relation this client may not read.
    #[must_use]
    pub fn lost_touch(&self) -> Vec<LostTouchOut> {
        let today = Timestamp::now()
            .to_zoned_datetime(self.time_zone().clone())
            .date();
        self.lost_touch_at(today)
    }

    /// [`Access::lost_touch`] for the day `today`.
    #[must_use]
    pub fn lost_touch_at(&self, today: Date) -> Vec<LostTouchOut> {
        let index = &self.gateway.index;
        let reads = |c: &crate::vault::Category| self.reads(c.as_str());
        let owner = self
            .gateway
            .vault
            .owner_file()
            .file_stem()
            .map(|s| s.to_string_lossy().to_ascii_lowercase());
        let left_out = index.left_out_of_company(reads);
        let days = index.days_with_people(
            reads,
            |stem| index.person_path(stem, reads).is_some(),
            &left_out,
        );
        let mut drifting: Vec<(i64, i64, String, LostTouchOut)> = Vec::new();
        for (stem, days) in days {
            if owner.as_deref() == Some(stem.as_str()) || days.last().is_some_and(|d| *d > today) {
                continue;
            }
            let Some((usual, last)) = rhythm(&days) else {
                continue;
            };
            let since = i64::from((today - last).get_days());
            if usual > MAX_USUAL_GAP_DAYS
                || since < MIN_SILENCE_DAYS.max(usual * SILENCE_FACTOR)
                || since > FORGOTTEN_AFTER_DAYS
            {
                continue;
            }
            let Some(path) = index.person_path(&stem, reads) else {
                continue;
            };
            let Some(category) = self.may_mention(path) else {
                continue;
            };
            self.returned(&category);
            let link = LinkOrText::Link(WikiLink {
                target: stem.clone(),
                display: None,
            });
            drifting.push((
                since * 100 / usual,
                since,
                stem,
                LostTouchOut {
                    person: self.link(&link),
                    last_seen: last.to_string(),
                    days_since: since,
                    usual_gap_days: usual,
                },
            ));
        }
        drifting.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(&b.2)));
        drifting.truncate(MAX_LOST_TOUCH);
        drifting.into_iter().map(|(_, _, _, out)| out).collect()
    }

    /// The category of the person's file at `path` when it is fine to mention them as
    /// drifting away: none of their relations is a former one or hidden from this
    /// client.
    fn may_mention(&self, path: &std::path::Path) -> Option<String> {
        let file = MemoryFile::read(self.gateway.vault.root().join(path)).ok()?;
        let category = file.common().category.to_string();
        if !self.reads(&category) {
            return None;
        }
        let mentionable = file.sections().relations.iter().all(|r| {
            let word = to_file_stem(&r.word).unwrap_or_default();
            let former = word == "ex"
                || word.starts_with("ex-")
                || word.starts_with("former")
                || word.starts_with("ancien");
            !former && self.follows(&r.link.target)
        });
        mentionable.then_some(category)
    }
}

/// The usual gap, in days, and the last day, of someone seen on these `days` (oldest
/// first, without repeats); none when they were seen on too few days. The usual gap is
/// the median of the last [`RHYTHM_GAPS`] gaps, at least one day.
fn rhythm(days: &[Date]) -> Option<(i64, Date)> {
    if days.len() < MIN_DAYS_SEEN {
        return None;
    }
    let from = days.len().saturating_sub(RHYTHM_GAPS + 1);
    let mut gaps: Vec<i64> = days[from..]
        .windows(2)
        .map(|pair| i64::from((pair[1] - pair[0]).get_days()))
        .collect();
    gaps.sort_unstable();
    let usual = gaps[gaps.len() / 2].max(1);
    Some((usual, *days.last()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(n: i64) -> Date {
        jiff::civil::date(2026, 1, 1)
            .checked_add(jiff::Span::new().days(n))
            .unwrap()
    }

    #[test]
    fn the_rhythm_is_the_median_of_the_recent_gaps() {
        let days: Vec<Date> = [0, 21, 42, 63, 70].iter().map(|n| day(*n)).collect();
        assert_eq!(rhythm(&days), Some((21, day(70))));
    }

    #[test]
    fn three_days_are_not_a_rhythm() {
        let days: Vec<Date> = [0, 21, 42].iter().map(|n| day(*n)).collect();
        assert_eq!(rhythm(&days), None);
    }
}
