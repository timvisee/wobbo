//! Recurring schedules, stored as a small subset of iCalendar RRULEs:
//!
//! - `FREQ=DAILY|WEEKLY|MONTHLY|YEARLY` (required)
//! - `INTERVAL=n`, up to a century
//! - `BYDAY=MO,TU,...` with weekly rules
//! - `BYDAY=1MO` with monthly rules, up to the fourth, `-1MO` is the last one
//! - `BYMONTHDAY=n` with monthly and yearly rules, `-1` is the last day
//! - `FROM=DONE`, our own extension: count from the day the task was completed
//!   rather than from the day it was due
//! - `FLEX=1`, ours as well: roughly this often. Always counts from the day the
//!   task was completed, and only takes `FREQ` and `INTERVAL`
//! - `UNTIL=20270131`, the last day that it can be due
//!
//! `web/src/lib/recurrence.ts` does the same for use while offline.

use chrono::{Datelike, Days, Months, NaiveDate, Weekday};

#[derive(Debug, PartialEq, Clone, Copy)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, PartialEq, Clone)]
pub struct Rule {
    freq: Freq,
    interval: u32,
    days: Vec<Weekday>,
    /// Such as the first Monday of the month, with -1 for the last.
    nth_day: Option<(i32, Weekday)>,
    month_day: Option<i32>,
    from_done: bool,
    flex: bool,
    until: Option<NaiveDate>,
}

impl Rule {
    pub fn parse(text: &str) -> Option<Self> {
        // Longer than any that makes sense. Every day in a list costs time.
        if text.len() > 100 {
            return None;
        }
        let mut freq = None;
        let mut rule = Rule {
            freq: Freq::Daily,
            interval: 1,
            days: vec![],
            nth_day: None,
            month_day: None,
            from_done: false,
            flex: false,
            until: None,
        };
        for part in text.split(';') {
            match part.split_once('=')? {
                ("FREQ", value) => {
                    freq = Some(match value {
                        "DAILY" => Freq::Daily,
                        "WEEKLY" => Freq::Weekly,
                        "MONTHLY" => Freq::Monthly,
                        "YEARLY" => Freq::Yearly,
                        _ => return None,
                    })
                }
                ("INTERVAL", value) => rule.interval = value.parse().ok().filter(|n| *n >= 1)?,
                ("BYDAY", value) if value.contains(|c: char| c.is_ascii_digit()) => {
                    let (nth, day) = value.split_at_checked(value.len().checked_sub(2)?)?;
                    let nth = match nth {
                        "1" => 1,
                        "2" => 2,
                        "3" => 3,
                        "4" => 4,
                        "-1" => -1,
                        _ => return None,
                    };
                    rule.nth_day = Some((nth, parse_day(day)?));
                }
                ("BYDAY", value) => {
                    rule.days = value.split(',').map(parse_day).collect::<Option<_>>()?
                }
                ("BYMONTHDAY", value) => {
                    let day = value.parse().ok();
                    rule.month_day = Some(day.filter(|d| *d == -1 || (1..=31).contains(d))?)
                }
                ("FROM", "DONE") => rule.from_done = true,
                ("FLEX", "1") => rule.flex = true,
                ("UNTIL", value) => {
                    let is_date = value.len() == 8 && value.bytes().all(|b| b.is_ascii_digit());
                    let date = NaiveDate::parse_from_str(value, "%Y%m%d").ok();
                    rule.until = Some(date.filter(|_| is_date)?);
                }
                _ => return None,
            }
        }
        rule.freq = freq?;
        // Up to a century, which keeps dates and calculations within bounds.
        let max_interval = match rule.freq {
            Freq::Daily => 36_500,
            Freq::Weekly => 5_200,
            Freq::Monthly => 1_200,
            Freq::Yearly => 100,
        };
        let days_ok = rule.days.is_empty() || rule.freq == Freq::Weekly;
        let month_day_ok =
            rule.month_day.is_none() || matches!(rule.freq, Freq::Monthly | Freq::Yearly);
        let nth_ok = rule.nth_day.is_none()
            || (rule.freq == Freq::Monthly && rule.month_day.is_none() && rule.days.is_empty());
        let flex_ok = !rule.flex
            || (rule.days.is_empty() && rule.month_day.is_none() && rule.nth_day.is_none());
        rule.from_done |= rule.flex;
        (days_ok && month_day_ok && nth_ok && flex_ok && rule.interval <= max_interval)
            .then_some(rule)
    }

    /// The same as an iCalendar rule, for a task due on `due`. There is none when
    /// the next date depends on when the task gets completed.
    pub fn ical(&self, due: NaiveDate, has_time: bool) -> Option<String> {
        if self.from_done {
            return None;
        }
        let freq = match self.freq {
            Freq::Daily => "DAILY",
            Freq::Weekly => "WEEKLY",
            Freq::Monthly => "MONTHLY",
            Freq::Yearly => "YEARLY",
        };
        let mut rule = format!("FREQ={freq};INTERVAL={}", self.interval);
        if !self.days.is_empty() {
            let days: Vec<_> = self.days.iter().map(|day| day.to_string()).collect();
            let codes: Vec<_> = days.iter().map(|day| day[..2].to_uppercase()).collect();
            rule += &format!(";BYDAY={}", codes.join(","));
        }
        if self.freq == Freq::Yearly {
            rule += &format!(";BYMONTH={}", due.month());
        }
        if let Some((nth, day)) = self.nth_day {
            rule += &format!(";BYDAY={nth}{}", day.to_string()[..2].to_uppercase());
        } else if matches!(self.freq, Freq::Monthly | Freq::Yearly) {
            // Calendars skip months without the day, we take the last day.
            rule += &match self.month_day.unwrap_or(due.day() as i32) {
                day @ ..=28 => format!(";BYMONTHDAY={day}"),
                day => {
                    let days: Vec<_> = (28..=day).map(|day| day.to_string()).collect();
                    format!(";BYMONTHDAY={};BYSETPOS=-1", days.join(","))
                }
            };
        }
        if let Some(until) = self.until {
            rule += &format!(";UNTIL={}", until.format("%Y%m%d"));
            // Has to be the same kind as the start.
            rule += if has_time { "T235959" } else { "" };
        }
        Some(rule)
    }

    /// The same in English, for a task due on `due`, as other apps understand it.
    /// There is none for what they may take for something else.
    pub fn words(&self, due: NaiveDate, time: Option<&str>) -> Option<String> {
        let mut words = self.words_without_end(due)?;
        if let Some(time) = time {
            words += &format!(" at {time}");
        }
        if let Some(until) = self.until {
            words += &format!(" ending {until}");
        }
        Some(words)
    }

    fn words_without_end(&self, due: NaiveDate) -> Option<String> {
        let nth = |day: u32| {
            let end = match (day % 10, day % 100) {
                (_, 11..=13) => "th",
                (1, _) => "st",
                (2, _) => "nd",
                (3, _) => "rd",
                _ => "th",
            };
            format!("{day}{end}")
        };
        let name = |day: &Weekday| day.to_string().to_lowercase();
        let n = self.interval;
        let plain = self.days.is_empty() && self.nth_day.is_none() && self.month_day.is_none();
        let unit = match self.freq {
            Freq::Daily => "day",
            Freq::Weekly => "week",
            Freq::Monthly => "month",
            Freq::Yearly => "year",
        };
        let every = match n {
            1 => unit.to_owned(),
            _ => format!("{n} {unit}s"),
        };
        if self.flex {
            return None;
        }
        if self.from_done {
            return plain.then(|| format!("every! {every}"));
        }
        let same_day = |day: i32| day == due.day() as i32;
        let what = match self.freq {
            Freq::Daily => every,
            Freq::Weekly if self.days.is_empty() => every,
            Freq::Weekly if n == 1 => {
                let days: Vec<_> = self.days.iter().map(name).collect();
                days.join(", ")
            }
            Freq::Weekly => (self.days == [due.weekday()]).then_some(every)?,
            Freq::Monthly => match (self.nth_day, self.month_day) {
                (Some((-1, day)), _) if n == 1 => format!("last {}", name(&day)),
                (Some((place, day)), _) if n == 1 => {
                    format!("{} {}", nth(place as u32), name(&day))
                }
                (Some(_), _) => return None,
                (None, Some(-1)) => (n == 1).then(|| "last day".to_owned())?,
                (None, day) if n == 1 => nth(day.map_or(due.day(), |day| day as u32)),
                (None, day) => day.is_none_or(same_day).then_some(every)?,
            },
            Freq::Yearly if !self.month_day.is_none_or(same_day) => return None,
            Freq::Yearly if n == 1 => due.format("%-d %b").to_string().to_lowercase(),
            Freq::Yearly => every,
        };
        Some(format!("every {what}"))
    }

    /// The occurrence that follows once the one at `due` is completed on
    /// `today`. Always later than both, so an overdue task catches up at once.
    ///
    /// Flexible schedules start over, which can also be before `due`. It is never
    /// the same day, as that is how we know which occurrence got completed.
    ///
    /// There is none after its end, nor after the year 9999, as dates are compared
    /// as text.
    pub fn next(&self, due: NaiveDate, today: NaiveDate) -> Option<NaiveDate> {
        self.find_next(due, today)
            .filter(|date| date.year() <= 9999)
            .filter(|date| self.until.is_none_or(|until| *date <= until))
    }

    /// The day of the month to remember when the next occurrence is in a month
    /// that is too short for it. It would stay on that earlier day otherwise.
    pub fn day_to_keep(&self, due: NaiveDate, next: NaiveDate) -> Option<u32> {
        let by_month = matches!(self.freq, Freq::Monthly | Freq::Yearly);
        let fixed =
            by_month && self.month_day.is_none() && self.nth_day.is_none() && !self.from_done;
        (fixed && next.day() < due.day()).then(|| due.day())
    }

    fn find_next(&self, due: NaiveDate, today: NaiveDate) -> Option<NaiveDate> {
        if self.flex {
            let count = self.interval;
            let next = match self.freq {
                Freq::Daily => today.checked_add_days(Days::new(count.into())),
                Freq::Weekly => today.checked_add_days(Days::new(u64::from(count) * 7)),
                Freq::Monthly => today.checked_add_months(Months::new(count)),
                Freq::Yearly => today.checked_add_months(Months::new(count * 12)),
            }?;
            return if next == due {
                next.succ_opt()
            } else {
                Some(next)
            };
        }
        let base = if self.from_done { today } else { due };
        let after = due.max(today);
        // Jump over whole periods first so that long overdue tasks stay cheap.
        let behind = (after - base).num_days().max(0) as u64;
        let interval = self.interval as u64;
        match self.freq {
            Freq::Daily => base.checked_add_days(Days::new((behind / interval + 1) * interval)),
            Freq::Weekly if self.days.is_empty() => {
                let step = interval * 7;
                base.checked_add_days(Days::new((behind / step + 1) * step))
            }
            Freq::Weekly => {
                let week = |date: NaiveDate| {
                    date.num_days_from_ce() - date.weekday().num_days_from_monday() as i32
                };
                let start = week(base);
                // One full cycle is guaranteed to contain a matching day.
                (1..=(interval + 1) * 7)
                    .filter_map(|n| after.checked_add_days(Days::new(n)))
                    .find(|date| {
                        self.days.contains(&date.weekday())
                            && (week(*date) - start) / 7 % self.interval as i32 == 0
                    })
            }
            Freq::Monthly | Freq::Yearly => {
                let step = self.interval * if self.freq == Freq::Yearly { 12 } else { 1 };
                let day = self.month_day.unwrap_or(base.day() as i32);
                let first = base.with_day(1)?;
                (0..)
                    .map(|n: u32| {
                        let month = first.checked_add_months(Months::new(n.checked_mul(step)?))?;
                        if let Some((nth, day)) = self.nth_day {
                            return nth_weekday(month, nth, day);
                        }
                        let last = month.num_days_in_month() as u32;
                        let day = if day == -1 {
                            last
                        } else {
                            last.min(day as u32)
                        };
                        month.with_day(day)
                    })
                    .take_while(Option::is_some)
                    .flatten()
                    .find(|date| *date > after)
            }
        }
    }
}

/// Such as the second Monday in the month of a date, or the last with -1.
pub fn nth_weekday(date: NaiveDate, nth: i32, day: Weekday) -> Option<NaiveDate> {
    let (year, month) = (date.year(), date.month());
    match u8::try_from(nth) {
        Ok(nth) => NaiveDate::from_weekday_of_month_opt(year, month, day, nth),
        Err(_) => (4..=5)
            .rev()
            .find_map(|nth| NaiveDate::from_weekday_of_month_opt(year, month, day, nth)),
    }
}

fn parse_day(text: &str) -> Option<Weekday> {
    Some(match text {
        "MO" => Weekday::Mon,
        "TU" => Weekday::Tue,
        "WE" => Weekday::Wed,
        "TH" => Weekday::Thu,
        "FR" => Weekday::Fri,
        "SA" => Weekday::Sat,
        "SU" => Weekday::Sun,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_mean_the_same() {
        let rules = [
            "FREQ=DAILY",
            "FREQ=DAILY;INTERVAL=3",
            "FREQ=WEEKLY",
            "FREQ=WEEKLY;INTERVAL=2",
            "FREQ=WEEKLY;BYDAY=MO,TH",
            "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR",
            "FREQ=WEEKLY;INTERVAL=3;BYDAY=FR",
            "FREQ=MONTHLY",
            "FREQ=MONTHLY;INTERVAL=2",
            "FREQ=MONTHLY;BYMONTHDAY=3",
            "FREQ=MONTHLY;BYMONTHDAY=-1",
            "FREQ=MONTHLY;BYDAY=2FR",
            "FREQ=MONTHLY;BYDAY=-1MO",
            "FREQ=YEARLY",
            "FREQ=YEARLY;INTERVAL=4",
            "FREQ=DAILY;INTERVAL=10;FROM=DONE",
            "FREQ=MONTHLY;FROM=DONE",
            "FREQ=DAILY;UNTIL=20270126",
            "FREQ=WEEKLY;BYDAY=MO,TH;UNTIL=20270301",
        ];
        // A Friday.
        let due = NaiveDate::from_ymd_opt(2027, 1, 22).unwrap();
        for text in rules {
            let rule = Rule::parse(text).unwrap();
            for time in [None, Some("09:30")] {
                let words = rule.words(due, time).unwrap();
                let context = crate::quickadd::Context {
                    today: due,
                    now: chrono::NaiveTime::MIN,
                    schedule: true,
                    priority: false,
                    wait: false,
                    flexible: false,
                    projects: vec![],
                    sections: vec![],
                    people: vec![],
                    project_id: String::new(),
                };
                let read = crate::quickadd::parse(&words, &context).recurrence;
                let read = Rule::parse(&read.expect(&words)).unwrap();
                // Weekly on a day is the same as weekly for one that is due then.
                let mut date = (due, due);
                for _ in 0..12 {
                    let next = rule.next(date.0, date.0);
                    assert_eq!(next, read.next(date.1, date.1), "{text} is {words}");
                    let Some(next) = next else { break };
                    date = (next, next);
                }
                assert_eq!(rule.from_done, read.from_done, "{words}");
            }
        }
        for text in [
            "FREQ=WEEKLY;FLEX=1",
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH",
            "FREQ=MONTHLY;INTERVAL=2;BYDAY=2FR",
            "FREQ=MONTHLY;INTERVAL=2;BYMONTHDAY=3",
        ] {
            assert_eq!(Rule::parse(text).unwrap().words(due, None), None, "{text}");
        }
    }

    /// Cases are shared with the web interface, which has to predict the same
    /// dates while offline. Rule, due, today, expected. 2026-01-05 is a Monday.
    #[test]
    fn next_occurrence() {
        let cases: Vec<(String, String, String, Option<String>)> =
            serde_json::from_str(include_str!("../tests/recurrence.json")).unwrap();
        for (rule, due, today, expected) in cases {
            let next = Rule::parse(&rule)
                .expect("valid rule")
                .next(due.parse().unwrap(), today.parse().unwrap());
            let next = next.map(|date| date.to_string());
            assert_eq!(next, expected, "{rule} from {due} on {today}");
        }
    }

    #[test]
    fn as_icalendar() {
        let due = "2026-01-31".parse().unwrap();
        for (rule, expected) in [
            ("FREQ=DAILY;INTERVAL=3", Some("FREQ=DAILY;INTERVAL=3")),
            ("FREQ=DAILY;FROM=DONE", None),
            (
                "FREQ=MONTHLY;BYDAY=-1FR",
                Some("FREQ=MONTHLY;INTERVAL=1;BYDAY=-1FR"),
            ),
            ("FREQ=WEEKLY;INTERVAL=2;FLEX=1", None),
            (
                "FREQ=WEEKLY;BYDAY=MO,SU",
                Some("FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,SU"),
            ),
            (
                "FREQ=MONTHLY;BYMONTHDAY=-1",
                Some("FREQ=MONTHLY;INTERVAL=1;BYMONTHDAY=-1"),
            ),
            (
                "FREQ=MONTHLY",
                Some("FREQ=MONTHLY;INTERVAL=1;BYMONTHDAY=28,29,30,31;BYSETPOS=-1"),
            ),
            (
                "FREQ=YEARLY;BYMONTHDAY=5",
                Some("FREQ=YEARLY;INTERVAL=1;BYMONTH=1;BYMONTHDAY=5"),
            ),
        ] {
            let rule = Rule::parse(rule).unwrap();
            assert_eq!(rule.ical(due, false).as_deref(), expected);
        }
    }

    #[test]
    fn rejects_invalid() {
        for rule in [
            "",
            "FREQ=HOURLY",
            "INTERVAL=2",
            "FREQ=DAILY;INTERVAL=0",
            "FREQ=DAILY;INTERVAL=36501",
            "FREQ=YEARLY;INTERVAL=101",
            "FREQ=DAILY;BYDAY=MO",
            "FREQ=WEEKLY;BYDAY=XX",
            "FREQ=MONTHLY;BYDAY=MO",
            "FREQ=MONTHLY;BYDAY=5MO",
            "FREQ=MONTHLY;BYDAY=1MO,2MO",
            "FREQ=MONTHLY;BYDAY=1",
            "FREQ=WEEKLY;BYDAY=1MO",
            "FREQ=MONTHLY;BYDAY=1MO;BYMONTHDAY=1",
            "FREQ=MONTHLY;BYDAY=1MO;FLEX=1",
            "FREQ=MONTHLY;BYMONTHDAY=32",
            "FREQ=DAILY;X=1",
            "FREQ=DAILY;UNTIL=20270231",
            "FREQ=DAILY;UNTIL=2027-02-01",
            "FREQ=DAILY;FLEX=2",
            "FREQ=WEEKLY;BYDAY=MO;FLEX=1",
            "FREQ=MONTHLY;BYMONTHDAY=1;FLEX=1",
        ] {
            assert_eq!(Rule::parse(rule), None, "{rule}");
        }
    }
}
