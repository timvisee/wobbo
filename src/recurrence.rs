//! Recurring schedules, stored as a small subset of iCalendar RRULEs:
//!
//! - `FREQ=DAILY|WEEKLY|MONTHLY|YEARLY` (required)
//! - `INTERVAL=n`
//! - `BYDAY=MO,TU,...` with weekly rules
//! - `BYMONTHDAY=n` with monthly and yearly rules, `-1` is the last day
//! - `FROM=DONE`, our own extension: count from the day the task was completed
//!   rather than from the day it was due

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
    month_day: Option<i32>,
    from_done: bool,
}

impl Rule {
    pub fn parse(text: &str) -> Option<Self> {
        let mut freq = None;
        let mut rule = Rule {
            freq: Freq::Daily,
            interval: 1,
            days: vec![],
            month_day: None,
            from_done: false,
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
                ("INTERVAL", value) => {
                    rule.interval = value.parse().ok().filter(|n| (1..=999).contains(n))?
                }
                ("BYDAY", value) => {
                    rule.days = value.split(',').map(parse_day).collect::<Option<_>>()?
                }
                ("BYMONTHDAY", value) => {
                    let day = value.parse().ok();
                    rule.month_day = Some(day.filter(|d| *d == -1 || (1..=31).contains(d))?)
                }
                ("FROM", "DONE") => rule.from_done = true,
                _ => return None,
            }
        }
        rule.freq = freq?;
        let days_ok = rule.days.is_empty() || rule.freq == Freq::Weekly;
        let month_day_ok =
            rule.month_day.is_none() || matches!(rule.freq, Freq::Monthly | Freq::Yearly);
        (days_ok && month_day_ok).then_some(rule)
    }

    /// The occurrence that follows once the one at `due` is completed on
    /// `today`. Always later than both, so an overdue task catches up at once.
    pub fn next(&self, due: NaiveDate, today: NaiveDate) -> Option<NaiveDate> {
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

    /// 2026-01-05 is a Monday.
    #[track_caller]
    fn check(rule: &str, due: &str, today: &str, expected: &str) {
        let next = Rule::parse(rule)
            .expect("valid rule")
            .next(due.parse().unwrap(), today.parse().unwrap());
        assert_eq!(next, Some(expected.parse().unwrap()), "{rule}");
    }

    #[test]
    fn daily() {
        check("FREQ=DAILY", "2026-01-05", "2026-01-05", "2026-01-06");
        // Completed early, and long overdue.
        check("FREQ=DAILY", "2026-01-05", "2026-01-01", "2026-01-06");
        check("FREQ=DAILY", "2020-01-05", "2026-01-05", "2026-01-06");
        check(
            "FREQ=DAILY;INTERVAL=3",
            "2026-01-01",
            "2026-01-05",
            "2026-01-07",
        );
        check(
            "FREQ=DAILY;INTERVAL=3;FROM=DONE",
            "2026-01-01",
            "2026-01-05",
            "2026-01-08",
        );
    }

    #[test]
    fn weekly() {
        check("FREQ=WEEKLY", "2026-01-05", "2026-01-07", "2026-01-12");
        check(
            "FREQ=WEEKLY;BYDAY=MO,TH",
            "2026-01-05",
            "2026-01-05",
            "2026-01-08",
        );
        check(
            "FREQ=WEEKLY;BYDAY=MO,TH",
            "2026-01-08",
            "2026-01-08",
            "2026-01-12",
        );
        check(
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO",
            "2026-01-05",
            "2026-01-05",
            "2026-01-19",
        );
        check(
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH",
            "2026-01-08",
            "2026-01-08",
            "2026-01-19",
        );
        check(
            "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR",
            "2026-01-09",
            "2026-01-09",
            "2026-01-12",
        );
        check(
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO",
            "2026-01-05",
            "2026-01-13",
            "2026-01-19",
        );
    }

    #[test]
    fn monthly_and_yearly() {
        check(
            "FREQ=MONTHLY;BYMONTHDAY=31",
            "2026-01-31",
            "2026-01-31",
            "2026-02-28",
        );
        check(
            "FREQ=MONTHLY;BYMONTHDAY=31",
            "2026-02-28",
            "2026-02-28",
            "2026-03-31",
        );
        check(
            "FREQ=MONTHLY;BYMONTHDAY=-1",
            "2026-04-30",
            "2026-04-30",
            "2026-05-31",
        );
        check(
            "FREQ=MONTHLY;INTERVAL=3",
            "2026-01-15",
            "2026-01-15",
            "2026-04-15",
        );
        check("FREQ=YEARLY", "2026-03-01", "2026-03-01", "2027-03-01");
        check(
            "FREQ=YEARLY;BYMONTHDAY=29",
            "2027-02-28",
            "2027-02-28",
            "2028-02-29",
        );
    }

    #[test]
    fn rejects_invalid() {
        for rule in [
            "",
            "FREQ=HOURLY",
            "INTERVAL=2",
            "FREQ=DAILY;INTERVAL=0",
            "FREQ=DAILY;BYDAY=MO",
            "FREQ=WEEKLY;BYDAY=XX",
            "FREQ=MONTHLY;BYMONTHDAY=32",
            "FREQ=DAILY;X=1",
        ] {
            assert_eq!(Rule::parse(rule), None, "{rule}");
        }
    }
}
