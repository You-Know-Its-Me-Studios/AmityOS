//! What the calendar above the clock shows (design screenshot 25): the month, the events
//! of the user's calendars, and when they are on the user's own clock.
//!
//! Events are read from iCalendar files (RFC 5545) in the user's calendars folder: each
//! `.ics` file directly in it is a calendar, and so is each folder of `.ics` files (one
//! event a file, as tools that keep calendars in step with a server store them). Nothing
//! is written. What is understood: events with a start and an end or a duration, whole
//! days, times in UTC, on a named place's clock or on the user's own, and repetition by
//! day, week, month or year with an interval, a count, an end and exceptions. An event
//! that repeats in another way is shown where it starts.

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use chrono::{Datelike, Days, Duration, Months, NaiveDate, NaiveDateTime, NaiveTime, Weekday};

/// How many events the calendar lists.
pub const LISTED: usize = 3;
/// How far ahead an event is looked for, in days.
const AHEAD: u64 = 60;
/// The most that is read: calendars, files, bytes of a file, events of a calendar and of
/// all calendars, the dates one event leaves out, and how often an event that repeats is
/// stepped.
const CALENDARS: usize = 32;
const FILES: usize = 2000;
const FILE_BYTES: u64 = 4 * 1024 * 1024;
const EVENTS: usize = 5000;
const ALL_EVENTS: usize = 20_000;
const EXCEPTIONS: usize = 1000;
const STEPS: usize = 20_000;
/// The most steps all events together are given each time the calendar is put together:
/// it is done on the interface's thread.
const BUDGET: usize = 400_000;
/// The longest an event lasts as far as the calendar is concerned, in days.
const LONGEST: i64 = 366;
/// The longest title and place that are kept, in characters.
const TEXT: usize = 120;

/// When an event starts or ends, as its file says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moment {
    /// A whole day.
    Day(NaiveDate),
    /// A time on the clock of wherever the user is.
    Floating(NaiveDateTime),
    /// A time in UTC.
    Utc(NaiveDateTime),
    /// A time on the clock of a named place.
    Zoned(NaiveDateTime, String),
}

impl Moment {
    /// The date and time as written, without where it is meant.
    fn written(&self) -> NaiveDateTime {
        match self {
            Moment::Day(day) => day.and_time(NaiveTime::MIN),
            Moment::Floating(time) | Moment::Utc(time) | Moment::Zoned(time, _) => *time,
        }
    }

    /// The same kind of moment at another written time: the repetitions of an event are
    /// on the clock its start is on.
    fn at(&self, written: NaiveDateTime) -> Moment {
        match self {
            Moment::Day(_) => Moment::Day(written.date()),
            Moment::Floating(_) => Moment::Floating(written),
            Moment::Utc(_) => Moment::Utc(written),
            Moment::Zoned(_, zone) => Moment::Zoned(written, zone.clone()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frequency {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

/// How an event repeats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub frequency: Frequency,
    /// Every how many days, weeks, months or years.
    pub interval: u32,
    /// How many times in all, the first included.
    pub count: Option<u32>,
    /// The last moment it may start at.
    pub until: Option<Moment>,
    /// The days of the week of a weekly event. Empty: the day it starts on.
    pub days: Vec<Weekday>,
}

/// An event of a calendar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub title: String,
    /// Where it is, or what it belongs to: the event's `LOCATION`.
    pub place: Option<String>,
    pub start: Moment,
    pub end: Option<Moment>,
    pub rule: Option<Rule>,
    /// Starts that are left out of the repetition.
    pub except: Vec<Moment>,
    /// Which calendar it is in, by the calendar's place in [`Calendars::names`].
    pub calendar: usize,
}

/// What an event's file says about one event, before the calendar is put together.
#[derive(Default)]
struct Parsed {
    uid: Option<String>,
    title: String,
    place: Option<String>,
    start: Option<Moment>,
    end: Option<Moment>,
    duration: Option<Duration>,
    rule: Option<Rule>,
    /// A rule was there and is not one that is understood.
    unknown_rule: bool,
    except: Vec<Moment>,
    /// The start this event stands in for, of the event with the same `UID`.
    instead_of: Option<Moment>,
    cancelled: bool,
}

/// The user's calendars.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Calendars {
    pub names: Vec<String>,
    pub events: Vec<Event>,
}

/// The clocks that are needed to say when an event is for the user.
pub trait Clocks {
    /// Seconds since 1970 of a time on the user's own clock.
    fn local_to_utc(&self, local: NaiveDateTime) -> i64;
    /// The time on the user's own clock at a moment.
    fn utc_to_local(&self, utc: i64) -> NaiveDateTime;
    /// How many seconds a named place is ahead of UTC at a moment. `None` for a place
    /// that is not known.
    fn offset(&self, zone: &str, utc: i64) -> Option<i32>;
}

fn seconds(written: NaiveDateTime) -> i64 {
    written.and_utc().timestamp()
}

/// The moment in seconds since 1970. A whole day begins at the user's midnight; a place
/// that is not known is taken for where the user is.
pub fn instant(moment: &Moment, clocks: &dyn Clocks) -> i64 {
    match moment {
        Moment::Day(day) => clocks.local_to_utc(day.and_time(NaiveTime::MIN)),
        Moment::Floating(time) => clocks.local_to_utc(*time),
        Moment::Utc(time) => seconds(*time),
        Moment::Zoned(time, zone) => {
            let written = seconds(*time);
            // The offset at the written time, then at the moment that gives: right on
            // both sides of a change of the clocks, except within the hour of it.
            let Some(first) = clocks.offset(zone, written) else {
                return clocks.local_to_utc(*time);
            };
            let second = clocks.offset(zone, written - i64::from(first)).unwrap_or(first);
            written - i64::from(second)
        }
    }
}

/// One time an event happens, on the user's own clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    /// The event, by its place in [`Calendars::events`].
    pub event: usize,
    pub start: NaiveDateTime,
    /// The end, if the event has one after its start.
    pub end: Option<NaiveDateTime>,
    pub whole_day: bool,
}

impl Occurrence {
    /// The days it is on: from the day it starts to the day it ends. An end at midnight
    /// belongs to the day before.
    fn days(&self) -> (NaiveDate, NaiveDate) {
        let first = self.start.date();
        let last = match self.end {
            Some(end) if end > self.start => (end - Duration::seconds(1)).date(),
            _ => first,
        };
        (first, last.max(first))
    }
}

/// How many steps of a rule can be passed over, because what they bring is before
/// `earliest`: the stepping begins a step before the one that reaches it.
fn steps_before(frequency: Frequency, interval: u32, first: NaiveDateTime, earliest: NaiveDateTime) -> u32 {
    let days = (earliest.date() - first.date()).num_days();
    let months = i64::from(earliest.year() - first.year()) * 12 + i64::from(earliest.month())
        - i64::from(first.month());
    let units = match frequency {
        Frequency::Daily => days,
        Frequency::Weekly => days / 7,
        Frequency::Monthly => months,
        Frequency::Yearly => months / 12,
    };
    u32::try_from(units.max(0) / i64::from(interval.max(1)))
        .unwrap_or(u32::MAX)
        .saturating_sub(1)
}

/// The written times an event starts at between `earliest` and `last` (as written), in
/// order. With a rule that is not understood there is the first only. Each step takes
/// one of `budget`; when that is used up, the stepping ends.
fn starts(
    event: &Event,
    earliest: NaiveDateTime,
    last: NaiveDateTime,
    clocks: &dyn Clocks,
    budget: &mut usize,
) -> Vec<NaiveDateTime> {
    let first = event.start.written();
    let Some(rule) = &event.rule else {
        return if first < earliest || first > last {
            Vec::new()
        } else {
            vec![first]
        };
    };
    if first > last {
        return Vec::new();
    }
    let until = rule.until.as_ref().map(|until| instant(until, clocks));
    let mut except: Vec<i64> = event
        .except
        .iter()
        .map(|moment| instant(moment, clocks))
        .collect();
    except.sort_unstable();
    let interval = rule.interval.max(1);
    // Without a count nothing depends on the steps before the days that are asked for:
    // an event that began years ago is not stepped through all of them.
    let passed = match rule.count {
        None => steps_before(rule.frequency, interval, first, earliest),
        Some(_) => 0,
    };
    // The days of the week of a weekly event, as days after its week's Monday.
    let mut week_days: Vec<u64> = rule
        .days
        .iter()
        .map(|day| u64::from(day.num_days_from_monday()))
        .collect();
    if week_days.is_empty() {
        week_days.push(u64::from(first.weekday().num_days_from_monday()));
    }
    week_days.sort_unstable();
    week_days.dedup();
    let monday = first.date() - Days::new(u64::from(first.weekday().num_days_from_monday()));

    let mut found = Vec::new();
    let mut counted = 0u32;
    'steps: for step in passed..passed.saturating_add(STEPS as u32) {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        let every = step.checked_mul(interval);
        // What this step brings: one start, or the days of one week.
        let candidates: Vec<Option<NaiveDateTime>> = match (rule.frequency, every) {
            (_, None) => break,
            (Frequency::Daily, Some(days)) => vec![first.checked_add_days(Days::new(u64::from(days)))],
            (Frequency::Weekly, Some(weeks)) => week_days
                .iter()
                .map(|day| {
                    monday
                        .checked_add_days(Days::new(u64::from(weeks) * 7 + day))
                        .map(|date| date.and_time(first.time()))
                })
                .collect(),
            // A month without the day (the 31st, the 29th of February) is left out.
            (Frequency::Monthly, Some(months)) => vec![first
                .date()
                .with_day(1)
                .and_then(|date| date.checked_add_months(Months::new(months)))
                .map(|month| {
                    month
                        .with_day(first.day())
                        .map(|date| date.and_time(first.time()))
                })
                .unwrap_or(Some(NaiveDateTime::MAX))],
            (Frequency::Yearly, Some(years)) => vec![i32::try_from(years)
                .ok()
                .and_then(|years| first.year().checked_add(years))
                .map(|year| {
                    NaiveDate::from_ymd_opt(year, first.month(), first.day())
                        .map(|date| date.and_time(first.time()))
                })
                .unwrap_or(Some(NaiveDateTime::MAX))],
        };
        for candidate in candidates {
            // `None`: the day does not exist in this month or year.
            let Some(start) = candidate else {
                continue;
            };
            if start < first {
                continue;
            }
            if start > last {
                break 'steps;
            }
            let moment = instant(&event.start.at(start), clocks);
            if until.is_some_and(|until| moment > until) {
                break 'steps;
            }
            counted += 1;
            if start >= earliest && except.binary_search(&moment).is_err() {
                found.push(start);
            }
            if rule.count.is_some_and(|count| counted >= count) {
                break 'steps;
            }
        }
    }
    found
}

/// Every time an event of the calendars happens between two days of the user's (both
/// included), in the order of their starts.
pub fn occurrences(
    calendars: &Calendars,
    from: NaiveDate,
    to: NaiveDate,
    clocks: &dyn Clocks,
) -> Vec<Occurrence> {
    let mut found = Vec::new();
    let mut budget = BUDGET;
    // Two days more than asked for, before and after: another place's clock can be a day
    // off.
    let last = (to + Days::new(2)).and_time(NaiveTime::MIN);
    let before = from
        .checked_sub_days(Days::new(2))
        .unwrap_or(from)
        .and_time(NaiveTime::MIN);
    for (index, event) in calendars.events.iter().enumerate() {
        let whole_day = matches!(event.start, Moment::Day(_));
        // An event far outside the days asked for is passed over before anything is
        // worked out for it.
        let written = event.start.written();
        if written > last
            || (event.rule.is_none()
                && written
                    .checked_add_signed(Duration::days(LONGEST))
                    .is_some_and(|ends| ends < before))
        {
            continue;
        }
        // How long it lasts, the same for every repetition: of whole days as written, of
        // times between the two moments, wherever each of them was written. No longer
        // than the longest the calendar knows, whatever its file says.
        let length = event
            .end
            .as_ref()
            .map(|end| {
                if whole_day {
                    end.written() - written
                } else {
                    Duration::try_seconds(instant(end, clocks).saturating_sub(instant(&event.start, clocks)))
                        .unwrap_or_else(Duration::zero)
                }
            })
            .filter(|length| *length > Duration::zero())
            .map(|length| length.min(Duration::days(LONGEST)));
        let earliest = before
            .checked_sub_signed(length.unwrap_or_else(Duration::zero))
            .unwrap_or(before);
        for written in starts(event, earliest, last, clocks, &mut budget) {
            let (start, end) = if whole_day {
                (
                    written,
                    length.and_then(|length| written.checked_add_signed(length)),
                )
            } else {
                let start = instant(&event.start.at(written), clocks);
                let end = length.map(|length| start + length.num_seconds());
                (
                    clocks.utc_to_local(start),
                    end.map(|end| clocks.utc_to_local(end)),
                )
            };
            let occurrence = Occurrence {
                event: index,
                start,
                end,
                whole_day,
            };
            let (first_day, last_day) = occurrence.days();
            if last_day >= from && first_day <= to {
                found.push(occurrence);
            }
        }
    }
    found.sort_by(|a, b| {
        a.start
            .cmp(&b.start)
            .then(b.whole_day.cmp(&a.whole_day))
            .then(a.event.cmp(&b.event))
    });
    found
}

/// The days of a month that have an event.
pub fn marked_days(calendars: &Calendars, year: i32, month: u32, clocks: &dyn Clocks) -> BTreeSet<u32> {
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return BTreeSet::new();
    };
    let last = first
        .checked_add_months(Months::new(1))
        .and_then(|next| next.pred_opt())
        .unwrap_or(first);
    let mut days = BTreeSet::new();
    for occurrence in occurrences(calendars, first, last, clocks) {
        let (from, to) = occurrence.days();
        let mut day = from.max(first);
        while day <= to.min(last) {
            days.insert(day.day());
            let Some(next) = day.succ_opt() else {
                break;
            };
            day = next;
        }
    }
    days
}

/// An event as the calendar lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub title: String,
    /// "10:00 – 10:45 · amity-web", "Tomorrow 11:00", "Wed 25 Nov".
    pub when: String,
    /// Its calendar, for its colour.
    pub calendar: usize,
}

fn clock_time(time: NaiveDateTime) -> String {
    time.format("%H:%M").to_string()
}

/// What the line under an event's title says.
fn when(occurrence: &Occurrence, place: Option<&str>, today: NaiveDate) -> String {
    let (first_day, _) = occurrence.days();
    let time = if occurrence.whole_day {
        None
    } else {
        Some(match occurrence.end {
            // The end is said for an event of today that ends today.
            Some(end) if first_day == today && end.date() == today => {
                format!("{} – {}", clock_time(occurrence.start), clock_time(end))
            }
            _ => clock_time(occurrence.start),
        })
    };
    let day = if first_day <= today {
        None
    } else if Some(first_day) == today.succ_opt() {
        Some("Tomorrow".to_owned())
    } else {
        Some(first_day.format("%a %-d %b").to_string())
    };
    let mut text = match (day, time) {
        (None, None) => "All day".to_owned(),
        (None, Some(time)) => time,
        (Some(day), None) => day,
        (Some(day), Some(time)) => format!("{day} {time}"),
    };
    if let Some(place) = place.filter(|place| !place.is_empty()) {
        text.push_str(" · ");
        text.push_str(place);
    }
    text
}

/// The events the calendar lists: today's, and after them the next ones, [`LISTED`] in
/// all. Of more events today than that, the ones that are over go first.
pub fn listed(calendars: &Calendars, now: NaiveDateTime, clocks: &dyn Clocks) -> Vec<Listed> {
    let today = now.date();
    let ahead = today.checked_add_days(Days::new(AHEAD)).unwrap_or(today);
    let all = occurrences(calendars, today, ahead, clocks);
    let (mut todays, later): (Vec<&Occurrence>, Vec<&Occurrence>) =
        all.iter().partition(|occurrence| occurrence.days().0 <= today);
    while todays.len() > LISTED {
        let over = todays
            .iter()
            .position(|occurrence| !occurrence.whole_day && occurrence.end.unwrap_or(occurrence.start) < now);
        match over {
            Some(index) => {
                todays.remove(index);
            }
            None => break,
        }
    }
    todays
        .into_iter()
        .chain(later)
        .take(LISTED)
        .map(|occurrence| {
            let event = &calendars.events[occurrence.event];
            Listed {
                title: event.title.clone(),
                when: when(occurrence, event.place.as_deref(), today),
                calendar: event.calendar,
            }
        })
        .collect()
}

/// The days of a month in weeks that begin on Monday: six weeks, as the calendar always
/// has, with the places before the first and after the last day empty.
pub fn month_grid(year: i32, month: u32) -> [[Option<u32>; 7]; 6] {
    let mut grid = [[None; 7]; 6];
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return grid;
    };
    let before = first.weekday().num_days_from_monday() as usize;
    let mut day = first;
    while day.month() == month {
        let place = before + day.day0() as usize;
        grid[place / 7][place % 7] = Some(day.day());
        let Some(next) = day.succ_opt() else {
            break;
        };
        day = next;
    }
    grid
}

/// The month before or after a month.
pub fn month_after(year: i32, month: u32, by: i32) -> (i32, u32) {
    let months = i64::from(year) * 12 + i64::from(month) - 1 + i64::from(by);
    // The calendar goes from the year 1 to the year 9999, as dates can be written.
    let months = months.clamp(12, 9999 * 12 + 11);
    ((months.div_euclid(12)) as i32, (months.rem_euclid(12)) as u32 + 1)
}

pub fn month_name(month: u32) -> &'static str {
    const NAMES: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    NAMES[(month.clamp(1, 12) - 1) as usize]
}

// --- reading iCalendar

/// A line of a file: its name, its parameters and its value.
struct Line<'a> {
    name: String,
    parameters: Vec<(String, &'a str)>,
    value: &'a str,
}

/// Splits a content line at the first colon outside quotes.
fn line(text: &str) -> Option<Line<'_>> {
    let mut quoted = false;
    let colon = text
        .char_indices()
        .find_map(|(index, character)| match character {
            '"' => {
                quoted = !quoted;
                None
            }
            ':' if !quoted => Some(index),
            _ => None,
        })?;
    let (head, value) = (&text[..colon], &text[colon + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.trim().to_ascii_uppercase();
    let parameters = parts
        .filter_map(|part| {
            let (key, value) = part.split_once('=')?;
            Some((key.trim().to_ascii_uppercase(), value.trim().trim_matches('"')))
        })
        .collect();
    Some(Line {
        name,
        parameters,
        value,
    })
}

/// A text value without its escapes, on one line, without control characters.
fn text_value(value: &str) -> String {
    let mut text = String::new();
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        let character = if character == '\\' {
            match characters.next() {
                Some('n' | 'N') => ' ',
                Some(other) => other,
                None => break,
            }
        } else {
            character
        };
        if text.chars().count() >= TEXT {
            break;
        }
        text.push(if character.is_control() { ' ' } else { character });
    }
    text.trim().to_owned()
}

fn date(text: &str) -> Option<NaiveDate> {
    if text.len() != 8 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    NaiveDate::from_ymd_opt(
        text[..4].parse().ok()?,
        text[4..6].parse().ok()?,
        text[6..].parse().ok()?,
    )
}

/// A place's name as the system's list of places has it: `Europe/Berlin`. Anything else
/// is not looked up.
pub fn zone_name(name: &str) -> Option<&str> {
    let plain = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+'))
    };
    (name.len() <= 64 && name.split('/').all(plain)).then_some(name)
}

/// A date or a date with a time, with what its line says about where it is meant.
fn moment(value: &str, parameters: &[(String, &str)]) -> Option<Moment> {
    let value = value.trim();
    let Some((day, time)) = value.split_once(['T', 't']) else {
        return date(value).map(Moment::Day);
    };
    let (time, utc) = match time.strip_suffix(['Z', 'z']) {
        Some(time) => (time, true),
        None => (time, false),
    };
    if time.len() != 6 || !time.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let time = NaiveTime::from_hms_opt(
        time[..2].parse().ok()?,
        time[2..4].parse().ok()?,
        // A leap second is the second before it.
        time[4..].parse::<u32>().ok()?.min(59),
    )?;
    let written = date(day)?.and_time(time);
    if utc {
        return Some(Moment::Utc(written));
    }
    let zone = parameters
        .iter()
        .find(|(key, _)| key == "TZID")
        .and_then(|(_, zone)| zone_name(zone));
    Some(match zone {
        Some(zone) => Moment::Zoned(written, zone.to_owned()),
        None => Moment::Floating(written),
    })
}

/// A length of time: `PT45M`, `P1DT2H`, `P2W`.
fn duration(value: &str) -> Option<Duration> {
    let value = value.trim().to_ascii_uppercase();
    let rest = value.strip_prefix('P')?;
    let mut total = Duration::zero();
    let mut number = String::new();
    let mut in_time = false;
    for character in rest.chars() {
        match character {
            'T' => in_time = true,
            '0'..='9' => number.push(character),
            unit => {
                let count: i64 = number.parse().ok()?;
                number.clear();
                let seconds = match (unit, in_time) {
                    ('W', false) => 7 * 86_400,
                    ('D', false) => 86_400,
                    ('H', true) => 3_600,
                    ('M', true) => 60,
                    ('S', true) => 1,
                    _ => return None,
                };
                total = total.checked_add(&Duration::try_seconds(count.checked_mul(seconds)?)?)?;
            }
        }
    }
    number.is_empty().then_some(total)
}

fn weekday(name: &str) -> Option<Weekday> {
    Some(match name {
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

/// A rule of repetition, if it is one that is understood: by day, week, month or year,
/// with an interval, a count, an end, and for weeks the days of the week.
fn rule(value: &str) -> Option<Rule> {
    let mut frequency = None;
    let mut rule = Rule {
        frequency: Frequency::Daily,
        interval: 1,
        count: None,
        until: None,
        days: Vec::new(),
    };
    for part in value.trim().split(';').filter(|part| !part.is_empty()) {
        let (key, value) = part.split_once('=')?;
        match key.trim().to_ascii_uppercase().as_str() {
            "FREQ" => {
                frequency = Some(match value.trim().to_ascii_uppercase().as_str() {
                    "DAILY" => Frequency::Daily,
                    "WEEKLY" => Frequency::Weekly,
                    "MONTHLY" => Frequency::Monthly,
                    "YEARLY" => Frequency::Yearly,
                    _ => return None,
                });
            }
            "INTERVAL" => rule.interval = value.trim().parse().ok().filter(|interval| *interval >= 1)?,
            "COUNT" => rule.count = Some(value.trim().parse().ok()?),
            "UNTIL" => rule.until = Some(moment(value, &[])?),
            "BYDAY" => {
                for day in value.split(',') {
                    // "2TU", the second Tuesday, is not understood.
                    rule.days.push(weekday(day.trim().to_ascii_uppercase().as_str())?);
                }
            }
            // The week begins on Monday here, whatever is said.
            "WKST" => {}
            _ => return None,
        }
    }
    rule.frequency = frequency?;
    // The days of the week belong to a weekly rule only.
    if !rule.days.is_empty() && rule.frequency != Frequency::Weekly {
        return None;
    }
    Some(rule)
}

/// The events of an iCalendar text, for the calendar at `calendar`. At most `limit`.
pub fn events_in(text: &str, calendar: usize, limit: usize) -> Vec<Event> {
    // A line that begins with a space or a tab goes on from the line before.
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        let raw = raw.trim_end_matches('\r');
        match raw.strip_prefix([' ', '\t']) {
            Some(more) if !lines.is_empty() => {
                if let Some(last) = lines.last_mut() {
                    last.push_str(more);
                }
            }
            _ => lines.push(raw.to_owned()),
        }
    }

    let mut parsed: Vec<Parsed> = Vec::new();
    let mut current: Option<Parsed> = None;
    // How deep inside something else of an event (an alarm) the lines are.
    let mut inside = 0usize;
    for text in &lines {
        let Some(line) = line(text) else {
            continue;
        };
        let value = line.value.trim();
        match (line.name.as_str(), &mut current) {
            ("BEGIN", None) => {
                if value.eq_ignore_ascii_case("VEVENT") {
                    current = Some(Parsed::default());
                    inside = 0;
                }
            }
            ("BEGIN", Some(_)) => inside += 1,
            ("END", Some(_)) if inside > 0 => inside -= 1,
            ("END", Some(_)) => {
                if let Some(event) = current.take() {
                    if parsed.len() >= limit {
                        break;
                    }
                    parsed.push(event);
                }
            }
            (_, Some(_)) if inside > 0 => {}
            (name, Some(event)) => match name {
                "UID" => event.uid = Some(value.to_owned()),
                "SUMMARY" => event.title = text_value(line.value),
                "LOCATION" => event.place = Some(text_value(line.value)).filter(|place| !place.is_empty()),
                "DTSTART" => event.start = moment(value, &line.parameters),
                "DTEND" => event.end = moment(value, &line.parameters),
                "DURATION" => event.duration = duration(value),
                "RRULE" => {
                    event.rule = rule(value);
                    event.unknown_rule = event.rule.is_none();
                }
                "EXDATE" => {
                    let room = EXCEPTIONS.saturating_sub(event.except.len());
                    event.except.extend(
                        value
                            .split(',')
                            .filter_map(|one| moment(one, &line.parameters))
                            .take(room),
                    );
                }
                "RECURRENCE-ID" => event.instead_of = moment(value, &line.parameters),
                "STATUS" => event.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
                _ => {}
            },
            _ => {}
        }
    }

    // An event that stands in for one time of a repeating event: that time is left out
    // of the repetition, cancelled or not.
    let mut replaced: HashMap<String, Vec<Moment>> = HashMap::new();
    for event in &parsed {
        if let (Some(uid), Some(instead_of)) = (&event.uid, &event.instead_of) {
            replaced.entry(uid.clone()).or_default().push(instead_of.clone());
        }
    }
    parsed
        .into_iter()
        .filter(|event| !event.cancelled)
        .filter_map(|event| {
            let start = event.start?;
            let end = match (event.end, event.duration) {
                (Some(end), _) => Some(end),
                (None, Some(length)) => start
                    .written()
                    .checked_add_signed(length)
                    .map(|end| start.at(end)),
                (None, None) => None,
            };
            let mut except = event.except;
            if event.instead_of.is_none() {
                if let Some(more) = event.uid.as_ref().and_then(|uid| replaced.get(uid)) {
                    except.extend(more.iter().cloned());
                }
            }
            Some(Event {
                title: if event.title.is_empty() {
                    "Untitled event".to_owned()
                } else {
                    event.title
                },
                place: event.place,
                start,
                end,
                // An event that stands in for one time does not repeat itself.
                rule: event.rule.filter(|_| event.instead_of.is_none()),
                except,
                calendar,
            })
        })
        .collect()
}

/// A file's bytes with its folded lines put together again: a line that begins with a
/// space or a tab goes on from the line before. Done before the bytes are read as text,
/// because a line may be folded in the middle of a character.
fn unfolded(bytes: &[u8]) -> Vec<u8> {
    let mut whole = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let rest = &bytes[index..];
        let fold = if rest.starts_with(b"\r\n ") || rest.starts_with(b"\r\n\t") {
            3
        } else if rest.starts_with(b"\n ") || rest.starts_with(b"\n\t") {
            2
        } else {
            0
        };
        if fold > 0 {
            index += fold;
        } else {
            whole.push(bytes[index]);
            index += 1;
        }
    }
    whole
}

/// A calendar file's text, if the file is a regular one of a size a calendar has.
fn calendar_text(path: &Path) -> Option<String> {
    // Only a regular file is opened: opening something else (a pipe) could wait for ever.
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let details = file.metadata().ok()?;
    if !details.is_file() || details.len() > FILE_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(FILE_BYTES).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&unfolded(&bytes)).into_owned())
}

fn is_calendar_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ics"))
}

/// The entries of a folder in the order of their names, without hidden ones.
fn entries(folder: &Path, limit: usize) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .take(limit)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| !name.starts_with('.'))
        })
        .collect();
    paths.sort();
    paths
}

/// A calendar's name: its file's or its folder's, as far as it can be shown.
fn calendar_name(path: &Path) -> String {
    let name = path
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    text_value(&name.replace('\\', "\\\\"))
}

impl Calendars {
    /// The calendars of a folder: every `.ics` file in it, and every folder of `.ics`
    /// files in it.
    pub fn read(folder: &Path) -> Calendars {
        let mut calendars = Calendars::default();
        let mut files = 0usize;
        for path in entries(folder, FILES) {
            if calendars.names.len() >= CALENDARS {
                break;
            }
            let sources: Vec<PathBuf> = if path.is_dir() {
                entries(&path, FILES)
                    .into_iter()
                    .filter(|file| is_calendar_file(file))
                    .collect()
            } else if is_calendar_file(&path) {
                vec![path.clone()]
            } else {
                continue;
            };
            if sources.is_empty() {
                continue;
            }
            let index = calendars.names.len();
            calendars.names.push(calendar_name(&path));
            let mut kept = 0usize;
            for source in sources {
                let room = EVENTS
                    .saturating_sub(kept)
                    .min(ALL_EVENTS.saturating_sub(calendars.events.len()));
                if files >= FILES || room == 0 {
                    break;
                }
                files += 1;
                if let Some(text) = calendar_text(&source) {
                    let events = events_in(&text, index, room);
                    kept += events.len();
                    calendars.events.extend(events);
                }
            }
        }
        calendars
    }
}

// --- the system's clocks

/// Where the system keeps what it knows of the clocks of places.
const ZONES: &str = "/usr/share/zoneinfo";
/// Overrides the calendars folder (tests).
pub const FOLDER_ENV: &str = "AMITY_CALENDARS_DIR";
/// The most a file of a place's clock holds that is read.
const ZONE_BYTES: u64 = 1024 * 1024;

/// The folder the user's calendars are in: `calendars` in the user's data directory of
/// AmityOS (`~/.local/share/amityos/calendars`).
pub fn folder() -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os(FOLDER_ENV).filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(folder));
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
    Some(data.join("amityos/calendars"))
}

/// The clocks of the system: the user's own, and those of the places the system knows.
#[derive(Default)]
pub struct SystemClocks {
    /// The places looked up so far; `None` for one the system does not know.
    zones: std::cell::RefCell<HashMap<String, Option<tz::TimeZone>>>,
}

impl SystemClocks {
    fn read(name: &str) -> Option<tz::TimeZone> {
        let file = fs::File::open(Path::new(ZONES).join(zone_name(name)?)).ok()?;
        let details = file.metadata().ok()?;
        if !details.is_file() || details.len() > ZONE_BYTES {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(ZONE_BYTES).read_to_end(&mut bytes).ok()?;
        tz::TimeZone::from_tz_data(&bytes).ok()
    }
}

/// The moment of a time written on a clock (seconds since 1970), by what the clock says
/// of a written time: one moment, two when the clocks went back over it, none when they
/// skipped it.
fn on_clock(local: NaiveDateTime, said: impl Fn(&NaiveDateTime) -> chrono::LocalResult<i64>) -> i64 {
    use chrono::LocalResult;
    match said(&local) {
        LocalResult::Single(moment) => moment,
        // The hour that is there twice when the clocks go back: its first time.
        LocalResult::Ambiguous(first, _) => first,
        // The hour the clocks skip is counted on from before the change, which is what
        // the clock shows an hour later: 02:30 is 03:30.
        LocalResult::None => local
            .checked_add_signed(Duration::hours(1))
            .and_then(|later| said(&later).earliest())
            .unwrap_or_else(|| seconds(local)),
    }
}

impl Clocks for SystemClocks {
    fn local_to_utc(&self, local: NaiveDateTime) -> i64 {
        use chrono::{Local, TimeZone};
        on_clock(local, |written| {
            Local.from_local_datetime(written).map(|time| time.timestamp())
        })
    }

    fn utc_to_local(&self, utc: i64) -> NaiveDateTime {
        chrono::DateTime::from_timestamp(utc, 0)
            .map(|time| time.with_timezone(&chrono::Local).naive_local())
            .unwrap_or_default()
    }

    fn offset(&self, zone: &str, utc: i64) -> Option<i32> {
        let mut zones = self.zones.borrow_mut();
        if !zones.contains_key(zone) {
            // No more places are remembered than calendars and clocks can name.
            if zones.len() >= 256 {
                zones.clear();
            }
            zones.insert(zone.to_owned(), SystemClocks::read(zone));
        }
        let place = zones.get(zone)?.as_ref()?;
        place.find_local_time_type(utc).ok().map(|kind| kind.ut_offset())
    }
}

/// The time at a place, as its clock shows it: "15:49". `None` for a place that is not
/// known.
pub fn time_at(zone: &str, utc: i64, clocks: &dyn Clocks) -> Option<String> {
    let offset = clocks.offset(zone, utc)?;
    chrono::DateTime::from_timestamp(utc + i64::from(offset), 0)
        .map(|time| time.naive_utc().format("%H:%M").to_string())
}

/// What is left of a time that counts down, as its clock shows it: "25:00", "0:59:59".
pub fn countdown(left: std::time::Duration) -> String {
    // A second that has begun is still there: 24:59.2 shows as 25:00.
    let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The user is two hours ahead of UTC; New York is five behind in winter and four in
    /// summer, changing on a day in March.
    struct Fixed;

    const AHEAD_OF_UTC: i64 = 2 * 3600;

    impl Clocks for Fixed {
        fn local_to_utc(&self, local: NaiveDateTime) -> i64 {
            seconds(local) - AHEAD_OF_UTC
        }
        fn utc_to_local(&self, utc: i64) -> NaiveDateTime {
            chrono::DateTime::from_timestamp(utc + AHEAD_OF_UTC, 0)
                .unwrap()
                .naive_utc()
        }
        fn offset(&self, zone: &str, utc: i64) -> Option<i32> {
            let change = seconds(at(2026, 3, 8, 7, 0));
            match zone {
                "America/New_York" => Some(if utc < change { -5 * 3600 } else { -4 * 3600 }),
                "Asia/Tokyo" => Some(9 * 3600),
                _ => None,
            }
        }
    }

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn at(year: i32, month: u32, date: u32, hour: u32, minute: u32) -> NaiveDateTime {
        day(year, month, date).and_hms_opt(hour, minute, 0).unwrap()
    }

    fn calendar(text: &str) -> Calendars {
        Calendars {
            names: vec!["work".to_owned()],
            events: events_in(text, 0, EVENTS),
        }
    }

    fn event(lines: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n{}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
            lines.trim()
        )
    }

    fn start_days(calendars: &Calendars, from: NaiveDate, to: NaiveDate) -> Vec<String> {
        occurrences(calendars, from, to, &Fixed)
            .iter()
            .map(|occurrence| occurrence.start.format("%m-%d %H:%M").to_string())
            .collect()
    }

    #[test]
    fn a_month_is_six_weeks_that_begin_on_monday() {
        // November 2026 begins on a Sunday (screenshot 25).
        let grid = month_grid(2026, 11);
        assert_eq!(grid[0], [None, None, None, None, None, None, Some(1)]);
        assert_eq!(grid[1][0], Some(2));
        assert_eq!(grid[3][4], Some(20));
        assert_eq!(grid[5], [Some(30), None, None, None, None, None, None]);
        // February 2027 begins on a Monday and has four weeks.
        let grid = month_grid(2027, 2);
        assert_eq!(grid[0][0], Some(1));
        assert_eq!(grid[3][6], Some(28));
        assert_eq!(grid[4], [None; 7]);
        assert_eq!(month_grid(2026, 13), [[None; 7]; 6]);

        assert_eq!(month_after(2026, 11, 1), (2026, 12));
        assert_eq!(month_after(2026, 12, 1), (2027, 1));
        assert_eq!(month_after(2026, 1, -1), (2025, 12));
        assert_eq!(month_after(9999, 12, 1), (9999, 12));
        assert_eq!(month_after(1, 1, -1), (1, 1));
        assert_eq!(month_name(11), "November");
    }

    #[test]
    fn times_are_on_the_users_clock_wherever_they_were_written() {
        let utc = calendar(&event(
            "SUMMARY:Call\nDTSTART:20261120T080000Z\nDTEND:20261120T084500Z",
        ));
        let found = occurrences(&utc, day(2026, 11, 20), day(2026, 11, 20), &Fixed);
        assert_eq!(found[0].start, at(2026, 11, 20, 10, 0));
        assert_eq!(found[0].end, Some(at(2026, 11, 20, 10, 45)));

        // 09:00 in New York in winter is 14:00 UTC and 16:00 for the user.
        let zoned = calendar(&event(
            "SUMMARY:Standup\nDTSTART;TZID=America/New_York:20260120T090000\nDURATION:PT15M",
        ));
        let found = occurrences(&zoned, day(2026, 1, 20), day(2026, 1, 20), &Fixed);
        assert_eq!(found[0].start, at(2026, 1, 20, 16, 0));
        assert_eq!(found[0].end, Some(at(2026, 1, 20, 16, 15)));

        // A start on one place's clock and an end in UTC: it lasts from the one moment to
        // the other (an hour), not the difference of what is written (six).
        let mixed = calendar(&event(
            "SUMMARY:Review\nDTSTART;TZID=America/New_York:20260120T090000\nDTEND:20260120T150000Z",
        ));
        let found = occurrences(&mixed, day(2026, 1, 20), day(2026, 1, 20), &Fixed);
        assert_eq!(found[0].start, at(2026, 1, 20, 16, 0));
        assert_eq!(found[0].end, Some(at(2026, 1, 20, 17, 0)));

        // A time without a place is on the user's clock; so is one of an unknown place.
        let floating = calendar(&event("SUMMARY:Lunch\nDTSTART:20261120T123000"));
        assert_eq!(
            start_days(&floating, day(2026, 11, 20), day(2026, 11, 20)),
            ["11-20 12:30"]
        );
        let unknown = calendar(&event("SUMMARY:Lunch\nDTSTART;TZID=Mars/Olympus:20261120T123000"));
        assert_eq!(
            start_days(&unknown, day(2026, 11, 20), day(2026, 11, 20)),
            ["11-20 12:30"]
        );

        // Late in Tokyo is the day before for the user: 03:00 on the 21st is 20:00 on the 20th.
        let tokyo = calendar(&event("SUMMARY:Release\nDTSTART;TZID=Asia/Tokyo:20261121T030000"));
        assert_eq!(
            start_days(&tokyo, day(2026, 11, 20), day(2026, 11, 20)),
            ["11-20 20:00"]
        );
        assert!(start_days(&tokyo, day(2026, 11, 21), day(2026, 11, 21)).is_empty());
    }

    #[test]
    fn an_event_that_repeats_keeps_its_time_where_it_was_written() {
        // Weekly at 09:00 in New York: 16:00 for the user in winter, 15:00 after New
        // York's clocks went forward (the user's did not).
        let weekly = calendar(&event(
            "SUMMARY:Standup\nDTSTART;TZID=America/New_York:20260302T090000\nRRULE:FREQ=WEEKLY;COUNT=3",
        ));
        assert_eq!(
            start_days(&weekly, day(2026, 3, 1), day(2026, 3, 31)),
            ["03-02 16:00", "03-09 15:00", "03-16 15:00"]
        );
    }

    #[test]
    fn repetition_by_day_week_month_and_year() {
        let daily = calendar(&event(
            "SUMMARY:Walk\nDTSTART:20261118T070000\nRRULE:FREQ=DAILY;INTERVAL=2;COUNT=4",
        ));
        assert_eq!(
            start_days(&daily, day(2026, 11, 1), day(2026, 11, 30)),
            ["11-18 07:00", "11-20 07:00", "11-22 07:00", "11-24 07:00"]
        );
        // Only the part that is asked for; the count is from the first all the same.
        assert_eq!(
            start_days(&daily, day(2026, 11, 21), day(2026, 11, 23)),
            ["11-22 07:00"]
        );

        // Tuesdays and Thursdays, every second week, from a Tuesday, until an end that is
        // written in UTC: 15:00 UTC on the 19th is 17:00 for the user, an hour before
        // that day's start, which is left out. An end an hour after it keeps it.
        let weekly = |until: &str| {
            calendar(&event(&format!(
                "SUMMARY:Gym\nDTSTART:20261103T180000\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH;UNTIL={until}"
            )))
        };
        assert_eq!(
            start_days(&weekly("20261119T150000Z"), day(2026, 11, 1), day(2026, 12, 31)),
            ["11-03 18:00", "11-05 18:00", "11-17 18:00"]
        );
        assert_eq!(
            start_days(&weekly("20261119T170000Z"), day(2026, 11, 1), day(2026, 12, 31)),
            ["11-03 18:00", "11-05 18:00", "11-17 18:00", "11-19 18:00"]
        );

        // The 31st of every month: only in months that have one.
        let monthly = calendar(&event(
            "SUMMARY:Rent\nDTSTART;VALUE=DATE:20260131\nRRULE:FREQ=MONTHLY",
        ));
        assert_eq!(
            start_days(&monthly, day(2026, 1, 1), day(2026, 6, 30)),
            ["01-31 00:00", "03-31 00:00", "05-31 00:00"]
        );
        // The 29th of February, every year: only in leap years.
        let yearly = calendar(&event(
            "SUMMARY:Leap\nDTSTART;VALUE=DATE:20240229\nRRULE:FREQ=YEARLY",
        ));
        assert_eq!(
            occurrences(&yearly, day(2024, 1, 1), day(2029, 12, 31), &Fixed)
                .iter()
                .map(|occurrence| occurrence.start.year())
                .collect::<Vec<_>>(),
            [2024, 2028]
        );
        // A rule that is not understood: the event is shown where it starts.
        let odd = calendar(&event(
            "SUMMARY:Board\nDTSTART:20261110T100000\nRRULE:FREQ=MONTHLY;BYDAY=2TU",
        ));
        assert_eq!(
            start_days(&odd, day(2026, 11, 1), day(2027, 3, 31)),
            ["11-10 10:00"]
        );
        // One that began long ago and never ends is not stepped through all its years:
        // it is found on the day that is asked for, and so is every second week of one.
        let endless = calendar(&event(
            "SUMMARY:Forever\nDTSTART:19700101T000000\nRRULE:FREQ=DAILY",
        ));
        assert_eq!(
            start_days(&endless, day(2026, 11, 20), day(2026, 11, 20)),
            ["11-20 00:00"]
        );
        let fortnightly = calendar(&event(
            "SUMMARY:Since then\nDTSTART:19700105T090000\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH",
        ));
        let mut budget = BUDGET;
        let found = starts(
            &fortnightly.events[0],
            at(2026, 11, 1, 0, 0),
            at(2026, 12, 1, 0, 0),
            &Fixed,
            &mut budget,
        );
        let days: Vec<String> = found
            .iter()
            .map(|start| start.format("%m-%d %a").to_string())
            .collect();
        // 2 November 2026 is 2965 weeks after the first Monday: an odd week.
        assert_eq!(days, ["11-09 Mon", "11-12 Thu", "11-23 Mon", "11-26 Thu"]);
        assert!(BUDGET - budget < 10, "{} steps", BUDGET - budget);
        // With a count it has to be stepped from its start, a bounded number of times.
        let counted = calendar(&event(
            "SUMMARY:Counted\nDTSTART:19700101T000000\nRRULE:FREQ=DAILY;COUNT=100000",
        ));
        assert!(start_days(&counted, day(2026, 11, 20), day(2026, 11, 20)).is_empty());
        // All events together are given a bounded number of steps.
        let mut budget = 3;
        let few = starts(
            &endless.events[0],
            at(2026, 11, 1, 0, 0),
            at(2026, 12, 1, 0, 0),
            &Fixed,
            &mut budget,
        );
        assert!(few.len() <= 3 && budget == 0);
    }

    #[test]
    fn a_file_cannot_stop_or_stall_the_calendar() {
        // An event that would end after the last date there is, repeated every year:
        // it lasts no longer than the longest the calendar knows.
        let endless = calendar(&event(
            "SUMMARY:Too long\nDTSTART;VALUE=DATE:19000101\nDURATION:P95030000D\nRRULE:FREQ=YEARLY",
        ));
        let found = occurrences(&endless, day(2026, 11, 20), day(2026, 11, 20), &Fixed);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].start, at(2026, 1, 1, 0, 0));
        assert_eq!(found[0].end, Some(at(2027, 1, 2, 0, 0)));
        // The same for an end that is written, and for a time.
        let written = calendar(&event(
            "SUMMARY:Too long\nDTSTART:20261120T100000Z\nDTEND:99991231T235959Z\nRRULE:FREQ=DAILY",
        ));
        let found = occurrences(&written, day(2026, 11, 20), day(2026, 11, 21), &Fixed);
        assert_eq!(found.len(), 2);
        assert!(found
            .iter()
            .all(|one| one.end.unwrap() - one.start == Duration::days(LONGEST)));
        // The far ends of the dates there are.
        let far = calendar(&event(
            "SUMMARY:Far\nDTSTART:99991231T235959\nDURATION:P1D\nRRULE:FREQ=DAILY",
        ));
        assert!(occurrences(&far, day(2026, 11, 20), day(2026, 11, 20), &Fixed).is_empty());
        let _ = occurrences(&far, day(9999, 12, 1), day(9999, 12, 31), &Fixed);
        let _ = marked_days(&far, 9999, 12, &Fixed);
        let early = calendar(&event(
            "SUMMARY:Early\nDTSTART:00010101T000000\nRRULE:FREQ=YEARLY",
        ));
        assert_eq!(
            start_days(&early, day(2026, 1, 1), day(2026, 1, 1)),
            ["01-01 00:00"]
        );
        let _ = marked_days(&early, 1, 1, &Fixed);

        // No more left-out dates are kept than the calendar looks through.
        let dates: Vec<String> = (0..3 * EXCEPTIONS)
            .map(|number| format!("2027{:02}{:02}T100000", number % 12 + 1, number % 28 + 1))
            .collect();
        let many = calendar(&event(&format!(
            "SUMMARY:Standup\nDTSTART:20261120T100000\nRRULE:FREQ=DAILY\nEXDATE:{}\nEXDATE:20261121T100000",
            dates.join(",")
        )));
        assert_eq!(many.events[0].except.len(), EXCEPTIONS);
    }

    #[test]
    fn times_left_out_and_times_replaced() {
        let text = "BEGIN:VCALENDAR\n\
            BEGIN:VEVENT\nUID:a\nSUMMARY:Review\nDTSTART:20261116T100000\nRRULE:FREQ=DAILY;COUNT=5\n\
            EXDATE:20261117T100000\nEND:VEVENT\n\
            BEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20261118T100000\nSUMMARY:Review (moved)\nDTSTART:20261118T150000\nEND:VEVENT\n\
            BEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20261119T100000\nSTATUS:CANCELLED\nSUMMARY:Review\nDTSTART:20261119T100000\nEND:VEVENT\n\
            END:VCALENDAR\n";
        let calendars = calendar(text);
        let found: Vec<(String, String)> =
            occurrences(&calendars, day(2026, 11, 16), day(2026, 11, 22), &Fixed)
                .iter()
                .map(|occurrence| {
                    (
                        occurrence.start.format("%d %H:%M").to_string(),
                        calendars.events[occurrence.event].title.clone(),
                    )
                })
                .collect();
        assert_eq!(
            found,
            [
                ("16 10:00".to_owned(), "Review".to_owned()),
                ("18 15:00".to_owned(), "Review (moved)".to_owned()),
                ("20 10:00".to_owned(), "Review".to_owned()),
            ]
        );
    }

    #[test]
    fn the_list_is_today_and_then_what_comes_next() {
        // The events of screenshot 25, at 23:49 on Friday the 20th.
        let text = "BEGIN:VCALENDAR\n\
            BEGIN:VEVENT\nSUMMARY:Sprint review\nLOCATION:amity-web\nDTSTART:20261120T100000\nDTEND:20261120T104500\nEND:VEVENT\n\
            BEGIN:VEVENT\nSUMMARY:Playtest skyline\nLOCATION:build 0.4\nDTSTART:20261120T153000\nDTEND:20261120T163000\nEND:VEVENT\n\
            BEGIN:VEVENT\nSUMMARY:Design handoff: tidy-mobile\nDTSTART:20261121T110000\nEND:VEVENT\n\
            BEGIN:VEVENT\nSUMMARY:Retro\nDTSTART:20261125T140000\nEND:VEVENT\n\
            END:VCALENDAR\n";
        let calendars = calendar(text);
        let shown = listed(&calendars, at(2026, 11, 20, 23, 49), &Fixed);
        let lines: Vec<(&str, &str)> = shown
            .iter()
            .map(|event| (event.title.as_str(), event.when.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                ("Sprint review", "10:00 – 10:45 · amity-web"),
                ("Playtest skyline", "15:30 – 16:30 · build 0.4"),
                ("Design handoff: tidy-mobile", "Tomorrow 11:00"),
            ]
        );
        // The next day: yesterday's are gone, and a later one is said with its day.
        let shown = listed(&calendars, at(2026, 11, 21, 9, 0), &Fixed);
        let lines: Vec<&str> = shown.iter().map(|event| event.when.as_str()).collect();
        assert_eq!(lines, ["11:00", "Wed 25 Nov 14:00"]);
        // The days of the month that have something.
        assert_eq!(
            marked_days(&calendars, 2026, 11, &Fixed)
                .into_iter()
                .collect::<Vec<_>>(),
            [20, 21, 25]
        );
        assert!(marked_days(&calendars, 2026, 12, &Fixed).is_empty());
    }

    #[test]
    fn whole_days_and_more_events_today_than_fit() {
        let text = "BEGIN:VCALENDAR\n\
            BEGIN:VEVENT\nSUMMARY:Conference\nDTSTART;VALUE=DATE:20261119\nDTEND;VALUE=DATE:20261122\nEND:VEVENT\n\
            BEGIN:VEVENT\nSUMMARY:One\nDTSTART:20261120T080000\nDTEND:20261120T083000\nEND:VEVENT\n\
            BEGIN:VEVENT\nSUMMARY:Two\nDTSTART:20261120T090000\nDTEND:20261120T093000\nEND:VEVENT\n\
            BEGIN:VEVENT\nSUMMARY:Three\nDTSTART:20261120T140000\nDTEND:20261120T150000\nEND:VEVENT\n\
            BEGIN:VEVENT\nSUMMARY:Night shift\nDTSTART:20261120T220000\nDTEND:20261121T020000\nEND:VEVENT\n\
            END:VCALENDAR\n";
        let calendars = calendar(text);
        // At noon the two that are over make room; the whole day stays first.
        let shown = listed(&calendars, at(2026, 11, 20, 12, 0), &Fixed);
        let lines: Vec<(&str, &str)> = shown
            .iter()
            .map(|event| (event.title.as_str(), event.when.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                ("Conference", "All day"),
                ("Three", "14:00 – 15:00"),
                // It ends tomorrow: only its start is said.
                ("Night shift", "22:00"),
            ]
        );
        // The conference is on four days, the night shift on two.
        assert_eq!(
            marked_days(&calendars, 2026, 11, &Fixed)
                .into_iter()
                .collect::<Vec<_>>(),
            [19, 20, 21]
        );
    }

    #[test]
    fn files_are_read_as_they_are_written() {
        // Folded lines, escapes, an alarm inside the event, upper and lower case.
        let text = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:Planning\\, part\r\n  two\\nand more\r\n\
            LOCATION;LANGUAGE=en:Room \\\"4\\\"\r\ndtstart;tzid=\"Asia/Tokyo\":20261120T180000\r\n\
            BEGIN:VALARM\r\nTRIGGER:-PT15M\r\nSUMMARY:not the title\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let events = events_in(text, 3, EVENTS);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].title, "Planning, part two and more");
        assert_eq!(events[0].place.as_deref(), Some("Room \"4\""));
        assert_eq!(
            events[0].start,
            Moment::Zoned(at(2026, 11, 20, 18, 0), "Asia/Tokyo".to_owned())
        );
        assert_eq!(events[0].calendar, 3);

        // What is not an event, or has no start, is left out; a title is never empty or
        // longer than it can be shown.
        assert!(events_in("BEGIN:VEVENT\nSUMMARY:No start\nEND:VEVENT\n", 0, EVENTS).is_empty());
        assert!(events_in("not a calendar at all\n\u{0}\u{1}", 0, EVENTS).is_empty());
        let long = format!(
            "BEGIN:VEVENT\nSUMMARY:{}\nDTSTART:20261120T100000\nEND:VEVENT\n",
            "x".repeat(5000)
        );
        assert_eq!(events_in(&long, 0, EVENTS)[0].title.chars().count(), TEXT);
        let untitled = events_in("BEGIN:VEVENT\nDTSTART:20261120T100000\nEND:VEVENT\n", 0, EVENTS);
        assert_eq!(untitled[0].title, "Untitled event");
        // No more events than asked for.
        let many = "BEGIN:VEVENT\nDTSTART:20261120T100000\nEND:VEVENT\n".repeat(10);
        assert_eq!(events_in(&many, 0, 4).len(), 4);

        // Dates that do not exist, and places that are not names of places.
        assert!(moment("20261340T100000", &[]).is_none());
        assert!(moment("20261120T256000", &[]).is_none());
        assert_eq!(zone_name("Europe/Berlin"), Some("Europe/Berlin"));
        assert_eq!(zone_name("../../etc/passwd"), None);
        assert_eq!(zone_name("/etc/localtime"), None);
        assert_eq!(zone_name(""), None);
        assert_eq!(duration("PT45M"), Some(Duration::minutes(45)));
        assert_eq!(duration("P1DT2H"), Some(Duration::hours(26)));
        assert_eq!(duration("P2W"), Some(Duration::weeks(2)));
        assert_eq!(duration("45M"), None);
        assert_eq!(duration("PT99999999999999999999S"), None);
    }

    #[test]
    fn the_time_at_a_place_and_what_is_left_of_a_countdown() {
        // 23:49 UTC (screenshot 25): 08:49 the next day in Tokyo; in New York 18:49 in
        // winter, and 19:49 after its clocks went forward.
        let utc = seconds(at(2026, 1, 20, 23, 49));
        assert_eq!(time_at("America/New_York", utc, &Fixed).as_deref(), Some("18:49"));
        assert_eq!(time_at("Asia/Tokyo", utc, &Fixed).as_deref(), Some("08:49"));
        assert_eq!(time_at("Mars/Olympus", utc, &Fixed), None);
        let summer = seconds(at(2026, 6, 20, 23, 49));
        assert_eq!(
            time_at("America/New_York", summer, &Fixed).as_deref(),
            Some("19:49")
        );

        let left = |seconds: u64, millis: u64| {
            std::time::Duration::from_secs(seconds) + std::time::Duration::from_millis(millis)
        };
        assert_eq!(countdown(left(25 * 60, 0)), "25:00");
        assert_eq!(countdown(left(24 * 60 + 59, 200)), "25:00");
        assert_eq!(countdown(left(24 * 60 + 59, 0)), "24:59");
        assert_eq!(countdown(left(0, 1)), "00:01");
        assert_eq!(countdown(left(0, 0)), "00:00");
        assert_eq!(countdown(left(3600 + 59, 0)), "1:00:59");
    }

    #[test]
    fn the_hours_a_clock_skips_and_has_twice() {
        use chrono::LocalResult;
        // A clock an hour ahead of UTC that goes forward at 01:00 UTC on 29 March 2026
        // (02:00 becomes 03:00) and back at 01:00 UTC on 25 October (03:00 becomes 02:00).
        let forward = seconds(at(2026, 3, 29, 1, 0));
        let back = seconds(at(2026, 10, 25, 1, 0));
        let said = |written: &NaiveDateTime| {
            let winter = seconds(*written) - 3600;
            let summer = seconds(*written) - 7200;
            let is_winter = winter < forward || winter >= back;
            let is_summer = summer >= forward && summer < back;
            match (is_summer, is_winter) {
                (true, true) => LocalResult::Ambiguous(summer, winter),
                (true, false) => LocalResult::Single(summer),
                (false, true) => LocalResult::Single(winter),
                (false, false) => LocalResult::None,
            }
        };
        assert_eq!(
            on_clock(at(2026, 3, 29, 1, 30), said),
            seconds(at(2026, 3, 29, 0, 30))
        );
        // 02:30 is not on the clock that night: it is counted on from before the change,
        // 01:30 UTC, which the clock shows as 03:30.
        assert_eq!(
            on_clock(at(2026, 3, 29, 2, 30), said),
            seconds(at(2026, 3, 29, 1, 30))
        );
        assert_eq!(
            on_clock(at(2026, 3, 29, 3, 30), said),
            seconds(at(2026, 3, 29, 1, 30))
        );
        // 02:30 is there twice in October: its first time.
        assert_eq!(
            on_clock(at(2026, 10, 25, 2, 30), said),
            seconds(at(2026, 10, 25, 0, 30))
        );
        // A clock that says nothing of any time: the time as written.
        assert_eq!(
            on_clock(at(2026, 6, 1, 12, 0), |_| LocalResult::None),
            seconds(at(2026, 6, 1, 12, 0))
        );

        // A line folded in the middle of a character is whole again before it is read.
        let folded = b"SUMMARY:Caf\xC3\r\n \xA9 visit\n\tor two\r\nDTSTART:20261120T100000\r\n";
        assert_eq!(
            String::from_utf8_lossy(&unfolded(folded)),
            "SUMMARY:Caf\u{e9} visitor two\r\nDTSTART:20261120T100000\r\n"
        );
    }

    #[test]
    fn the_systems_places_are_read_from_its_list() {
        // A place is looked up by a name of the list only: nothing else is opened.
        assert!(SystemClocks::read("../../etc/passwd").is_none());
        assert!(SystemClocks::read("/etc/hostname").is_none());
        assert!(SystemClocks::read("No/Such_Place").is_none());
        let clocks = SystemClocks::default();
        assert_eq!(clocks.offset("No/Such_Place", 0), None);
        // Where the system has its list (the build root may not): Tokyo is nine hours
        // ahead, all year; New York changes its clocks.
        if Path::new(ZONES).join("Asia/Tokyo").is_file() {
            let winter = seconds(at(2026, 1, 15, 12, 0));
            let summer = seconds(at(2026, 7, 15, 12, 0));
            assert_eq!(clocks.offset("Asia/Tokyo", winter), Some(9 * 3600));
            assert_eq!(clocks.offset("America/New_York", winter), Some(-5 * 3600));
            assert_eq!(clocks.offset("America/New_York", summer), Some(-4 * 3600));
            // A date after the last change the file lists is worked out by the file's rule.
            let far = seconds(at(2090, 7, 15, 12, 0));
            assert_eq!(clocks.offset("America/New_York", far), Some(-4 * 3600));
        }
        // The user's own clock there and back.
        let noon = at(2026, 6, 1, 12, 0);
        assert_eq!(clocks.utc_to_local(clocks.local_to_utc(noon)), noon);
    }

    #[test]
    fn calendars_are_files_and_folders_of_files() {
        let folder = std::env::temp_dir().join(format!("amity-calendars-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("team")).unwrap();
        fs::create_dir_all(folder.join("empty")).unwrap();
        fs::write(
            folder.join("home.ics"),
            event("SUMMARY:Dentist\nDTSTART:20261120T090000"),
        )
        .unwrap();
        fs::write(
            folder.join("team/one.ics"),
            event("SUMMARY:Sync\nDTSTART:20261120T100000"),
        )
        .unwrap();
        fs::write(
            folder.join("team/two.ICS"),
            event("SUMMARY:Demo\nDTSTART:20261121T100000"),
        )
        .unwrap();
        fs::write(folder.join("team/notes.txt"), "not a calendar").unwrap();
        fs::write(folder.join("readme.md"), "not a calendar").unwrap();
        fs::write(
            folder.join(".hidden.ics"),
            event("SUMMARY:Hidden\nDTSTART:20261120T090000"),
        )
        .unwrap();

        let calendars = Calendars::read(&folder);
        assert_eq!(calendars.names, ["home", "team"]);
        let titles: Vec<(&str, usize)> = calendars
            .events
            .iter()
            .map(|event| (event.title.as_str(), event.calendar))
            .collect();
        assert_eq!(titles, [("Dentist", 0), ("Sync", 1), ("Demo", 1)]);
        // A folder that is not there is no calendars.
        assert_eq!(Calendars::read(&folder.join("nothing")), Calendars::default());
        let _ = fs::remove_dir_all(&folder);
    }
}
