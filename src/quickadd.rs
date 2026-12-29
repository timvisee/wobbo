//! Understands task details typed as text, such as "Pay rent every 1st 9:00 p1",
//! for the API.
//!
//! The app does the same in `web/src/lib/quickadd.ts`, to work offline and while
//! typing. Keep them equal, both are tested with `tests/quickadd.json`.

use std::sync::LazyLock;

use chrono::{Datelike, Days, Months, NaiveDate, NaiveTime, TimeDelta, Timelike};
use fancy_regex::{Captures, Regex};

#[derive(Default)]
pub struct Named {
    pub id: String,
    /// What it can be called.
    pub names: Vec<String>,
    /// For sections and people.
    pub project_id: String,
}

/// What the text can refer to. Leave out what should not be recognized.
pub struct Context {
    pub today: NaiveDate,
    /// To move times that have passed to tomorrow.
    pub now: NaiveTime,
    pub schedule: bool,
    pub priority: bool,
    pub wait: bool,
    pub projects: Vec<Named>,
    pub sections: Vec<Named>,
    pub people: Vec<Named>,
    /// Where the task goes unless the text says otherwise.
    pub project_id: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    /// What is left of the text.
    pub content: String,
    pub due_date: Option<NaiveDate>,
    pub due_time: Option<NaiveTime>,
    pub recurrence: Option<String>,
    pub wait_until: Option<NaiveDate>,
    pub priority: Option<i64>,
    pub project_id: Option<String>,
    pub section_id: Option<String>,
    pub assignee_id: Option<String>,
    pub labels: Vec<String>,
}

const DAY: &str = "(?:mon|tues?|wed(?:nes)?|thu(?:rs?)?|fri|sat(?:ur)?|sun)(?:day)?";
const MONTH: &str = "(?:jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sep(?:t(?:ember)?)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)";
/// Makes a schedule flexible, like "~" and "or so" do.
const ROUGHLY: &str = "(?:about|roughly|around)";
/// Between the days in a list.
const AND: &str = "(?:,(?: )?(?:and )?| and | & )";
const NUMBER: &str = "one|two|three|four|five|six|seven|eight|nine|ten";
/// What has to follow words that also mean something else, such as "sun" and
/// "daily": the end, or another detail.
const DETAIL: &str = r"(?=\s*$| (?:at |@|#|/|\+|p[1-4](?!\S)|[0-9]{1,2}(?::[0-9]|(?: )?[ap]m)|every |each |wait |hide ))";
const NTH: &str = "([0-9]{1,2})(?:st|nd|rd|th)";
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const DAYS: [&str; 7] = ["mo", "tu", "we", "th", "fr", "sa", "su"];

/// The texts of the groups in a pattern.
struct Groups<'a>(Captures<'a, str>);

impl<'a> Groups<'a> {
    fn get(&self, index: usize) -> Option<&'a str> {
        self.0.get(index).map(|group| group.as_str())
    }

    fn number(&self, index: usize) -> Option<u32> {
        self.get(index)?.parse().ok()
    }
}

/// Such as "3", "three" and "other", or one without.
fn count(text: Option<&str>) -> Option<u32> {
    let Some(text) = text.map(str::to_lowercase) else {
        return Some(1);
    };
    if let Some(index) = NUMBER.split('|').position(|name| name == text) {
        return Some(index as u32 + 1);
    }
    match text.as_str() {
        "a" | "an" => Some(1),
        "other" | "second" => Some(2),
        "third" => Some(3),
        // A couple of.
        _ if text.starts_with('a') => Some(2),
        _ => text.parse().ok(),
    }
}

/// Matches whole words. A space stands for any amount of them.
fn words(pattern: &str) -> Regex {
    let pattern = pattern.replace(' ', r"\s+");
    Regex::new(&format!(r"(?i)(?<!\S)(?:{pattern})(?!\S)")).expect("patterns are valid")
}

fn day_index(text: &str) -> u32 {
    let start = text[..2].to_lowercase();
    DAYS.iter().position(|day| *day == start).unwrap_or(0) as u32
}

fn month_number(text: &str) -> u32 {
    let start = text[..3].to_lowercase();
    MONTHS.iter().position(|month| *month == start).unwrap_or(0) as u32 + 1
}

/// From 0 for Monday.
fn weekday(date: NaiveDate) -> u32 {
    date.weekday().num_days_from_monday()
}

fn add_days(date: NaiveDate, days: u32) -> Option<NaiveDate> {
    date.checked_add_days(Days::new(days.into()))
}

/// The first day matching a weekday, on or after a date.
fn next_weekday(from: NaiveDate, day: u32) -> Option<NaiveDate> {
    add_days(from, (day + 7 - weekday(from)) % 7)
}

/// A century, which is also the most that a rule accepts.
fn most(unit: &str) -> u32 {
    match unit {
        "day" => 36_500,
        "week" => 5_200,
        "month" => 1_200,
        _ => 100,
    }
}

fn with_interval(rule: &str, interval: u32) -> String {
    match interval {
        1 => rule.to_owned(),
        _ => format!("{rule};INTERVAL={interval}"),
    }
}

/// Roughly as often as a rule, unless that is on several days.
fn flexible(rule: &str) -> Option<String> {
    let several = |part: &&str| part.starts_with("BYDAY=") && part.contains(',');
    let parts: Vec<_> = rule.split(';').collect();
    if parts.iter().any(several) {
        return None;
    }
    let kept = parts.into_iter().filter(|part| !part.starts_with("BY"));
    Some(kept.chain(["FLEX=1"]).collect::<Vec<_>>().join(";"))
}

type Repeat = Option<(String, NaiveDate)>;

/// On a day of the month, or the last one without.
fn monthly(interval: u32, day: Option<u32>, today: NaiveDate) -> Repeat {
    if day.is_some_and(|day| !(1..=31).contains(&day)) {
        return None;
    }
    let on = |month: NaiveDate| {
        let last = u32::from(month.num_days_in_month());
        month.with_day(day.map_or(last, |day| day.min(last)))
    };
    let first = today.with_day(1)?;
    let start = on(first)
        .filter(|date| *date >= today)
        .or_else(|| on(first.checked_add_months(Months::new(1))?))?;
    let rule = with_interval("FREQ=MONTHLY", interval);
    let day = day.map_or("-1".to_owned(), |day| day.to_string());
    Some((format!("{rule};BYMONTHDAY={day}"), start))
}

fn workdays(today: NaiveDate) -> Repeat {
    let start = if weekday(today) > 4 {
        next_weekday(today, 0)?
    } else {
        today
    };
    Some(("FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR".into(), start))
}

fn weekly(interval: u32, list: &str, today: NaiveDate) -> Repeat {
    static NAMES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!("(?i){DAY}")).expect("patterns are valid"));
    let mut days: Vec<u32> = NAMES
        .find_iter(list)
        .map_while(Result::ok)
        .map(|day| day_index(day.as_str()))
        .collect();
    days.sort_unstable();
    days.dedup();
    let start = days
        .iter()
        .filter_map(|day| next_weekday(today, *day))
        .min()?;
    let codes: Vec<_> = days
        .iter()
        .map(|day| DAYS[*day as usize].to_uppercase())
        .collect();
    let rule = with_interval("FREQ=WEEKLY", interval);
    Some((format!("{rule};BYDAY={}", codes.join(",")), start))
}

fn next_year_day(from: NaiveDate, month: u32, day: u32) -> Option<NaiveDate> {
    // Up to eight years ahead, for February 29.
    (0..=8)
        .filter_map(|n| NaiveDate::from_ymd_opt(from.year() + n, month, day))
        .find(|date| *date >= from)
}

/// Reads the groups of `month_day`, starting at one of them.
fn month_and_day(groups: &Groups, first: usize) -> Option<(u32, u32)> {
    let month = groups.get(first).or(groups.get(first + 3))?;
    let day = groups.number(first + 1).or(groups.number(first + 2))?;
    Some((month_number(month), day))
}

type Pattern<T> = (Regex, fn(&Groups, NaiveDate) -> Option<T>);

/// Such as "apr 15", "april 15th", "15 apr" and "15th of april".
fn month_day() -> String {
    format!(
        "(?:({MONTH}) (?:the )?([0-9]{{1,2}})(?:st|nd|rd|th)?(?! (?:miles|km|kilometers|meters|people|times|laps|minutes|hours|days|weeks|months|years)(?!\\S))|([0-9]{{1,2}})(?:st|nd|rd|th)? (?:of )?({MONTH}))"
    )
}

/// What can follow "every". The first group is for "every!".
static REPEATS: LazyLock<Vec<Pattern<(String, NaiveDate)>>> = LazyLock::new(|| {
    let every = |pattern: &str| {
        words(&format!(
            "(?:once )?(?:{ROUGHLY} )?(?:every|each)(!)? (?:~(?: )?|{ROUGHLY} )?{pattern}(?: or so)?"
        ))
    };
    // Without "every". The first group is never there.
    let other = |pattern: &str| words(&format!(r"(\b\B)?{pattern}"));
    let days = format!("{DAY}(?:{AND}{DAY})*");
    let long = "(?:mon|tues|wednes|thurs|fri|satur|sun)days";
    let month_day = month_day();
    vec![
        (every("(?:weekday|workday)s?"), |_, today| workdays(today)),
        (other("on (?:weekday|workday)s"), |_, today| workdays(today)),
        (every("weekend"), |_, today| {
            Some(("FREQ=WEEKLY;BYDAY=SA".into(), next_weekday(today, 5)?))
        }),
        // Before days of the month, as "every 15th apr" starts with one of those.
        (
            every(&format!("(?:year on (?:the )?)?{month_day}")),
            |groups, today| {
                let (month, day) = month_and_day(groups, 2)?;
                Some(("FREQ=YEARLY".into(), next_year_day(today, month, day)?))
            },
        ),
        // Before single days, as this also starts with a number.
        (
            every(&format!(
                "{NTH}(?! {DAY}(?!\\S))(?: day)?(?: of (?:the|every|each) month)?"
            )),
            |groups, today| monthly(1, Some(groups.number(2)?), today),
        ),
        (every("last day(?: of (?:the|every) month)?"), |_, today| {
            monthly(1, None, today)
        }),
        (
            every(&format!(
                "(?:(other|second|third|{NUMBER}|[0-9]{{1,5}}) )?(day|week|month|year)s?(?: on (?:the )?(?:{NTH}|(last day)|({days})))?"
            )),
            |groups, today| {
                let interval = count(groups.get(2))?;
                let unit = groups.get(3)?.to_lowercase();
                if interval < 1 || interval > most(&unit) {
                    return None;
                }
                if let Some(days) = groups.get(6) {
                    return (unit == "week").then(|| weekly(interval, days, today))?;
                }
                if groups.get(4).is_some() || groups.get(5).is_some() {
                    return (unit == "month")
                        .then(|| monthly(interval, groups.number(4), today))?;
                }
                let freq = match unit.as_str() {
                    "day" => "FREQ=DAILY",
                    "week" => "FREQ=WEEKLY",
                    "month" => return monthly(interval, Some(today.day()), today),
                    _ => "FREQ=YEARLY",
                };
                Some((with_interval(freq, interval), today))
            },
        ),
        (every(&format!("(?:(other) )?({days})")), |groups, today| {
            let interval = if groups.get(2).is_some() { 2 } else { 1 };
            weekly(interval, groups.get(3)?, today)
        }),
        (every("quarter"), |_, today| {
            monthly(3, Some(today.day()), today)
        }),
        (
            other(&format!("on ({long}(?:{AND}{long})*)")),
            |groups, today| weekly(1, groups.get(2)?, today),
        ),
        (
            // Not a "weekly report", nor "the daily".
            other(&format!(
                r"(?:once (?:a|per) (day|week|month|year)|(?<=\S\s)(?<!the\s)(daily|weekly|monthly|yearly|annually){DETAIL})"
            )),
            |groups, today| {
                let often = groups.get(2).or(groups.get(3))?.to_lowercase();
                Some(match &often[..1] {
                    "d" => ("FREQ=DAILY".into(), today),
                    "w" => ("FREQ=WEEKLY".into(), today),
                    "m" => return monthly(1, Some(today.day()), today),
                    _ => ("FREQ=YEARLY".into(), today),
                })
            },
        ),
    ]
});

static DATES: LazyLock<Vec<Pattern<NaiveDate>>> = LazyLock::new(|| {
    let mut patterns = dates("(?:(?:due )?(?:(?:on|by|from|starting) )?)");
    // Not "the 15th floor".
    patterns.push((
        words(&format!(
            r"(?<!week\s)(?<!weeks\s)(?:due )?(?:on|by|from|starting) (?:the )?{NTH}{DETAIL}"
        )),
        |groups, today| monthly(1, groups.number(1), today).map(|(_, date)| date),
    ));
    patterns
});
/// Such as "wait until friday".
static WAITS: LazyLock<Vec<Pattern<NaiveDate>>> =
    LazyLock::new(|| dates("(?:wait|hide) (?:until|till) (?:on )?"));

/// All ways to write a date, after something else.
fn dates(before: &str) -> Vec<Pattern<NaiveDate>> {
    let on = |pattern: &str| words(&format!("{before}{pattern}"));
    let month_day = month_day();
    vec![
        // Before what they contain.
        (on("(?:the )?day after tomorrow"), |_, today| {
            add_days(today, 2)
        }),
        (
            on(&format!("(?:next week (?:on )?({DAY})|({DAY}) next week)")),
            |groups, today| {
                let day = groups.get(1).or(groups.get(2))?;
                add_days(today, 7 - weekday(today) + day_index(day))
            },
        ),
        (on("next weekend"), |_, today| {
            add_days(today, 7 - weekday(today) + 5)
        }),
        (
            on(
                "(?:eod|eom|(?:at )?(?:the )?end of (?:(?:the|this) )?(day|week|month|year|next month))",
            ),
            |groups, today| {
                let last_day = |month: NaiveDate| month.with_day(month.num_days_in_month().into());
                let what = groups
                    .get(1)
                    .unwrap_or(&groups.get(0)?[groups.get(0)?.len() - 3..]);
                match what.to_lowercase().as_str() {
                    "day" | "eod" => Some(today),
                    // The one for work.
                    "week" => next_weekday(today, 4),
                    "month" | "eom" => last_day(today),
                    "year" => NaiveDate::from_ymd_opt(today.year(), 12, 31),
                    _ => last_day(today.with_day(1)?.checked_add_months(Months::new(1))?),
                }
            },
        ),
        (
            on("(?:today|tonight|this (?:morning|afternoon|evening))"),
            |_, today| Some(today),
        ),
        (on("(?:tomorrow|tmrw?)"), |_, today| add_days(today, 1)),
        (on("next year"), |_, today| {
            NaiveDate::from_ymd_opt(today.year() + 1, 1, 1)
        }),
        (on("next week"), |_, today| {
            add_days(today, 7 - weekday(today))
        }),
        (on("next month"), |_, today| {
            today.with_day(1)?.checked_add_months(Months::new(1))
        }),
        (on("(?:this |the )?weekend"), |_, today| {
            next_weekday(today, 5)
        }),
        (on(&format!("next ({DAY})")), |groups, today| {
            add_days(today, 7 - weekday(today) + day_index(groups.get(1)?))
        }),
        (
            on(&format!(
                "in ([0-9]{{1,5}}|an?|a couple of|{NUMBER}) (day|week|month|year)s?"
            )),
            |groups, today| {
                // Zero counts as one, like "a".
                let count = count(groups.get(1))?.max(1);
                let unit = groups.get(2)?.to_lowercase();
                if count > most(&unit) {
                    return None;
                }
                match unit.as_str() {
                    "day" => add_days(today, count),
                    "week" => add_days(today, count * 7),
                    "month" => today.checked_add_months(Months::new(count)),
                    _ => today.checked_add_months(Months::new(count * 12)),
                }
            },
        ),
        (on("([0-9]{4})-([0-9]{1,2})-([0-9]{1,2})"), |groups, _| {
            let year = groups.get(1)?.parse().ok()?;
            NaiveDate::from_ymd_opt(year, groups.number(2)?, groups.number(3)?)
        }),
        (
            on("([0-9]{1,2})([-.])([0-9]{1,2})\\2([0-9]{4})"),
            |groups, _| {
                let year = groups.get(4)?.parse().ok()?;
                NaiveDate::from_ymd_opt(year, groups.number(3)?, groups.number(1)?)
            },
        ),
        (
            on(&format!("{month_day}(?:,? ([0-9]{{4}}))?")),
            |groups, today| {
                let (month, day) = month_and_day(groups, 1)?;
                match groups.get(5) {
                    Some(year) => NaiveDate::from_ymd_opt(year.parse().ok()?, month, day),
                    None => next_year_day(today, month, day),
                }
            },
        ),
        // Before single days. Not "sun hats", "in the sun" and "Black Friday".
        (
            on(&format!(
                r"(?:(?:this |coming |this coming )({DAY})|(?<!the\s)(?<!in\s)(?<!black\s)(?<!good\s)(?:(sun|sat|wed){DETAIL}|(?!(?:sun|sat|wed)(?!\S))({DAY})))"
            )),
            |groups, today| {
                let day = (1..=3).find_map(|index| groups.get(index))?;
                next_weekday(add_days(today, 1)?, day_index(day))
            },
        ),
    ]
}

fn regexes<T>(patterns: &[Pattern<T>]) -> impl Iterator<Item = &Regex> {
    patterns.iter().map(|(regex, _)| regex)
}

static TIME: LazyLock<Regex> = LazyLock::new(|| {
    let at = "(?:at |@(?: )?)";
    words(&format!(
        r"{at}?([0-9]{{1,2}})(?::([0-9]{{2}}))?\s?([ap]m|[ap]\.m\.)|{at}?([0-9]{{1,2}}):([0-9]{{2}})(?:\s?(?:hrs?|h))?|(?<!look\s)(?<!looking\s)at ([0-9]{{1,2}})(?:h|\s?o'?clock)?|{at}([0-9]{{1,2}})[.h]([0-9]{{2}})|at (noon)"
    ))
});
/// Only right after a date, unlike "High Noon".
static NOON: LazyLock<Regex> = LazyLock::new(|| words("noon"));
/// Such as "in half an hour".
static SOON: LazyLock<Regex> = LazyLock::new(|| {
    words(&format!(
        "in (?:([0-9]{{1,4}}|{NUMBER}) (minute|min)s?|(half an|[0-9]{{1,3}}|an|{NUMBER}) (?:hour|hr)s?)"
    ))
});
static ROUGH: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = format!(r"(?i)^(?:once\s+)?{ROUGHLY}|^(?:once\s+)?\S+\s+(?:~|{ROUGHLY})|\sso$");
    Regex::new(&pattern).expect("patterns are valid")
});
/// Not "the p1 bus" and "p2 of the manual".
static PRIORITY: LazyLock<Regex> = LazyLock::new(|| {
    words(r"(?<!the\s)p([1-4])(?! (?:of|bus|parking|garage|car park|level|visa|form)(?!\S))")
});
static LABEL: LazyLock<Regex> = LazyLock::new(|| words(r"@([^\s@]+)"));

fn time(groups: &Groups) -> Option<NaiveTime> {
    if groups.get(9).is_some() {
        return NaiveTime::from_hms_opt(12, 0, 0);
    }
    let mut hour = [1, 4, 6, 7].iter().find_map(|i| groups.number(*i))?;
    let minute = [2, 5, 8].iter().find_map(|i| groups.number(*i));
    let minute = minute.unwrap_or(0);
    if let Some(half) = groups.get(3) {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12
            + if half.to_lowercase().starts_with('p') {
                12
            } else {
                0
            };
    }
    NaiveTime::from_hms_opt(hour, minute, 0)
}

struct Parser<'a> {
    text: &'a str,
    /// Pieces of the text that were recognized.
    claimed: Vec<(usize, usize)>,
    /// What had a meaning but was followed by another of its kind. Parts of it
    /// have none.
    passed: Vec<(usize, usize)>,
}

impl Parser<'_> {
    /// Claim a piece of text, unless it is taken.
    fn claim(&mut self, start: usize, end: usize) -> bool {
        let free = self.claimed.iter().all(|(s, e)| start >= *e || end <= *s);
        if free {
            self.claimed.push((start, end));
        }
        free
    }

    /// Everything in the text that means something and isn't taken yet.
    fn scan<T>(&mut self, regex: &Regex, read: impl Fn(&Groups) -> Option<T>) -> Vec<T> {
        let mut found = Vec::new();
        for captures in regex.captures_iter(self.text).map_while(Result::ok) {
            let Some(all) = captures.get(0) else { continue };
            let (start, end) = (all.start(), all.end());
            if let Some(value) = read(&Groups(captures))
                && self.claim(start, end)
            {
                found.push(value);
            }
        }
        found
    }

    /// The last text that means something to one of the patterns, as people
    /// correct themselves by typing on. Where those overlap, the first is right.
    fn last<'r, T>(
        &mut self,
        patterns: impl IntoIterator<Item = &'r Regex>,
        read: impl Fn(usize, &Groups) -> Option<T>,
    ) -> Option<T> {
        let mut found: Vec<((usize, usize), T)> = Vec::new();
        for (index, regex) in patterns.into_iter().enumerate() {
            for captures in regex.captures_iter(self.text).map_while(Result::ok) {
                let Some(all) = captures.get(0) else { continue };
                let (start, end) = (all.start(), all.end());
                let mut taken = (self.claimed.iter())
                    .chain(&self.passed)
                    .chain(found.iter().map(|(range, _)| range));
                if taken.any(|(s, e)| start < *e && end > *s) {
                    continue;
                }
                if let Some(value) = read(index, &Groups(captures)) {
                    found.push(((start, end), value));
                }
            }
        }
        self.passed.extend(found.iter().map(|(range, _)| *range));
        let (range, value) = found.into_iter().max_by_key(|(range, _)| *range)?;
        self.claimed.push(range);
        Some(value)
    }

    /// Find the last name after a symbol. Names may contain spaces, the longest wins.
    fn named(&mut self, symbol: char, options: &[&Named]) -> Option<String> {
        let mut candidates: Vec<(&Named, String)> = options
            .iter()
            .flat_map(|option| option.names.iter().map(|name| (*option, name)))
            .map(|(option, name)| (option, name.to_lowercase()))
            .filter(|(_, name)| !name.is_empty())
            .collect();
        candidates.sort_by_key(|(_, name)| std::cmp::Reverse(name.chars().count()));
        for (at, _) in self.text.rmatch_indices(symbol) {
            if self.text[..at].ends_with(|c: char| !c.is_whitespace()) {
                continue;
            }
            let start = at + symbol.len_utf8();
            let rest = &self.text[start..];
            let found = candidates.iter().find_map(|(option, name)| {
                let length = starts_with(rest, name)?;
                let ends = !rest[length..].starts_with(|c: char| !c.is_whitespace());
                ends.then_some((option, length))
            });
            if let Some((option, length)) = found
                && self.claim(at, start + length)
            {
                return Some(option.id.clone());
            }
        }
        None
    }

    fn rest(mut self) -> String {
        self.claimed.sort_unstable();
        let mut rest = String::new();
        let mut from = 0;
        for (start, end) in self.claimed {
            rest += &self.text[from..start];
            from = end;
        }
        rest += &self.text[from..];
        rest.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// How much of the text a lowercase name takes, if the text starts with it.
fn starts_with(text: &str, name: &str) -> Option<usize> {
    let mut name = name.chars().peekable();
    for (at, char) in text.char_indices() {
        if name.peek().is_none() {
            return Some(at);
        }
        for lower in char.to_lowercase() {
            if name.next() != Some(lower) {
                return None;
            }
        }
    }
    name.peek().is_none().then_some(text.len())
}

pub fn parse(text: &str, context: &Context) -> Parsed {
    let today = context.today;
    let mut parsed = Parsed::default();
    let mut parser = Parser {
        text,
        claimed: Vec::new(),
        passed: Vec::new(),
    };

    // Before other dates, which it contains.
    if context.wait {
        parsed.wait_until = parser.last(regexes(&WAITS), |i, groups| {
            WAITS[i].1(groups, today).filter(|date| *date > today)
        });
    }
    if context.schedule {
        let repeat = parser.last(regexes(&REPEATS), |i, groups| {
            let (rule, start) = REPEATS[i].1(groups, today)?;
            let from_done = if groups.get(1).is_some() {
                ";FROM=DONE"
            } else {
                ""
            };
            let rough = ROUGH.is_match(groups.get(0)?).unwrap_or(false);
            match flexible(&rule).filter(|_| rough) {
                Some(rule) => Some((rule, start)),
                None => Some((rule + from_done, start)),
            }
        });
        let date = parser.last(regexes(&DATES), |i, groups| DATES[i].1(groups, today));
        // Where the date is in the text.
        let place = date.and_then(|_| parser.claimed.last().copied());
        parsed.due_time = parser.last([&*TIME], |_, groups| time(groups));
        if let (Some((start, end)), None) = (place, parsed.due_time) {
            let found = NOON.find_iter(text).map_while(Result::ok).find(|noon| {
                let between = text.get(end..noon.start()).or(text.get(noon.end()..start));
                between.is_some_and(|text| text.trim().is_empty())
            });
            if let Some(noon) = found
                && parser.claim(noon.start(), noon.end())
            {
                parsed.due_time = NaiveTime::from_hms_opt(12, 0, 0);
            }
        }
        // "Tonight at 8" is not in the morning.
        if let (Some((start, end)), Some(time)) = (place, parsed.due_time) {
            let date = text[start..end].to_lowercase();
            let late = ["tonight", "evening", "afternoon"]
                .iter()
                .any(|word| date.ends_with(word));
            let exact = parser
                .claimed
                .last()
                .is_some_and(|(start, end)| text[*start..*end].to_lowercase().contains('m'));
            if late && !exact && (1..12).contains(&time.hour()) {
                parsed.due_time = time.with_hour(time.hour() + 12);
            }
        }
        let (rule, start) = repeat.unzip();
        parsed.recurrence = rule;
        parsed.due_date = date.or(start);
        if parsed.due_date.is_none() && parsed.due_time.is_none() {
            let soon = parser.last([&*SOON], |_, groups| {
                let minutes = match (groups.get(1), groups.get(3)) {
                    (Some(minutes), _) => count(Some(minutes))?,
                    (_, Some(hours)) if hours.to_lowercase().starts_with("half") => 30,
                    (_, hours) => count(hours)? * 60,
                };
                let now = today.and_time(context.now);
                now.checked_add_signed(TimeDelta::minutes(minutes.into()))
            });
            parsed.due_date = soon.map(|soon| soon.date());
            parsed.due_time = soon.and_then(|soon| soon.time().with_second(0));
        }
        if let (Some(time), None) = (parsed.due_time, parsed.due_date) {
            let passed = time <= context.now;
            parsed.due_date = if passed {
                add_days(today, 1)
            } else {
                Some(today)
            };
        }
    }
    if context.priority {
        parsed.priority = parser.last([&*PRIORITY], |_, groups| groups.number(1).map(i64::from));
    }
    for label in parser.scan(&LABEL, |groups| {
        groups
            .get(1)
            .filter(|label| label.chars().count() <= 60)
            .map(str::to_owned)
    }) {
        if !parsed.labels.contains(&label) {
            parsed.labels.push(label);
        }
    }
    parsed.project_id = parser.named('#', &context.projects.iter().collect::<Vec<_>>());
    let project_id = parsed.project_id.as_ref().unwrap_or(&context.project_id);
    let within = |options: &'_ [Named]| -> Vec<usize> {
        let inside = |(i, option): (usize, &Named)| (option.project_id == *project_id).then_some(i);
        options.iter().enumerate().filter_map(inside).collect()
    };
    let sections: Vec<_> = within(&context.sections)
        .into_iter()
        .map(|i| &context.sections[i])
        .collect();
    let people: Vec<_> = within(&context.people)
        .into_iter()
        .map(|i| &context.people[i])
        .collect();
    parsed.section_id = parser.named('/', &sections);
    parsed.assignee_id = parser.named('+', &people);
    parsed.content = parser.rest();
    parsed
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn named(id: &str, names: &[&str], project_id: &str) -> Named {
        Named {
            id: id.into(),
            names: names.iter().map(|name| (*name).to_owned()).collect(),
            project_id: project_id.into(),
        }
    }

    #[test]
    fn same_as_the_app() {
        let path = std::env::var("QUICKADD_CASES").unwrap_or("tests/quickadd.json".into());
        let cases: Vec<(String, Value)> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        // The same as in quickadd.test.ts.
        let context = Context {
            today: NaiveDate::from_ymd_opt(2026, 1, 7).unwrap(),
            now: NaiveTime::from_hms_opt(12, 0, 0).unwrap(),
            schedule: true,
            priority: true,
            wait: true,
            projects: vec![
                named("home", &["Home"], ""),
                named("garden", &["Home garden"], ""),
            ],
            sections: vec![named("doing", &["In progress"], "home")],
            people: vec![named(
                "anna",
                &["Anna Smith", "Anna", "a@example.com"],
                "home",
            )],
            project_id: "inbox".into(),
        };
        assert!(cases.len() > 50);
        for (text, expected) in cases {
            let parsed = parse(&text, &context);
            let mut actual = json!({ "content": parsed.content });
            let mut set = |name: &str, value: Value| {
                if !value.is_null() && value != json!([]) {
                    actual[name] = value;
                }
            };
            set("due_date", json!(parsed.due_date));
            let time = parsed.due_time.map(|time| time.format("%H:%M").to_string());
            set("due_time", json!(time));
            set("recurrence", json!(parsed.recurrence));
            set("wait_until", json!(parsed.wait_until));
            set("priority", json!(parsed.priority));
            set("project_id", json!(parsed.project_id));
            set("section_id", json!(parsed.section_id));
            set("assignee_id", json!(parsed.assignee_id));
            set("labels", json!(parsed.labels));
            assert_eq!(actual, expected, "{text:?}");
        }
    }
}
