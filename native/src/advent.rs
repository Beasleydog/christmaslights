//! The advent calendar: one new thing a present can hold for each day of December,
//! up to Christmas Day. A day's find only starts turning up in presents once that day
//! has come, and they get grander as Christmas gets closer: little things in the
//! first week, animals and lit-up pieces in the middle, the showpieces at the end.
//!
//! The menorah doesn't keep a fixed day: it comes on the first night of Hanukkah,
//! whenever that falls, and the rest of the calendar shuffles round it.

use crate::critter::Breed;
use crate::decor::Deco;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Find {
    /// something that sits (or gets about) in the yard
    Thing(Deco),
    /// an animal on the big four-legged rig
    Pet(Breed),
    /// a snowman in a random outfit: not on the calendar, just a nice surprise
    Snowman,
}

pub struct Item {
    /// what's saved in the collection
    pub key: &'static str,
    pub name: &'static str,
    pub find: Find,
}

const fn it(key: &'static str, name: &'static str, find: Find) -> Item {
    Item { key, name, find }
}

/// What's in a present that holds a snowman. Never in the collection.
pub const SNOWMAN: Item = it("snowman", "Snowman", Find::Snowman);

pub const MENORAH: Item = it("menorah", "Menorah", Find::Thing(Deco::Menorah));

/// Everything but the menorah, in calendar order: it fills the days the menorah
/// doesn't take, so Santa always lands on Christmas Day.
pub const FIXED: [Item; 24] = [
    it("candycane", "Candy cane", Find::Thing(Deco::CandyCane)),
    it("gingerbread", "Gingerbread man", Find::Thing(Deco::Gingerbread)),
    it("lantern", "Lantern", Find::Thing(Deco::Lantern)),
    it("wreath", "Wreath", Find::Thing(Deco::Wreath)),
    it("bunny", "Snow bunny", Find::Thing(Deco::Bunny)),
    it("garland", "String of lights", Find::Thing(Deco::Garland)),
    it("cardinal", "Cardinal", Find::Thing(Deco::Cardinal)),
    it("teddy", "Teddy bear", Find::Thing(Deco::Teddy)),
    it("penguin", "Penguin", Find::Thing(Deco::Penguin)),
    it("gingerhouse", "Gingerbread house", Find::Thing(Deco::GingerHouse)),
    it("owl", "Snowy owl", Find::Thing(Deco::Owl)),
    it("lamppost", "Lamppost", Find::Thing(Deco::Lamppost)),
    it("igloo", "Igloo", Find::Thing(Deco::Igloo)),
    it("reindeer", "Reindeer", Find::Pet(Breed::Reindeer)),
    it("elf", "Elf", Find::Thing(Deco::Elf)),
    it("conepup", "Cone pup", Find::Pet(Breed::ConePup)),
    it("moose", "Moose", Find::Pet(Breed::Moose)),
    it("snowglobe", "Snow globe", Find::Thing(Deco::SnowGlobe)),
    it("blackdog", "Black dog", Find::Pet(Breed::BlackDog)),
    it("remnote", "RemNote", Find::Thing(Deco::RemNote)),
    it("yeti", "Yeti", Find::Thing(Deco::Yeti)),
    it("tree", "Christmas tree", Find::Thing(Deco::Tree)),
    it("rudolph", "Rudolph", Find::Pet(Breed::Rudolph)),
    it("santa", "Santa", Find::Thing(Deco::Santa)),
];

/// This year's calendar: day 1 first, 25 items.
pub fn calendar(year: i32) -> Vec<&'static Item> {
    let m = menorah_day(year);
    let mut v: Vec<&Item> = FIXED.iter().collect();
    v.insert(m - 1, &MENORAH);
    v
}

/// Which December day the menorah comes on: the first night of Hanukkah (Nov starts
/// count as the 1st, and it never pushes Santa off Christmas Day).
pub fn menorah_day(year: i32) -> usize {
    let (m, d) = hanukkah_eve(year);
    if m == 11 {
        1
    } else {
        (d as usize).clamp(1, 24)
    }
}

/// How special the present holding day `day`'s find (1-based) looks: 0 plain .. 3 golden.
pub fn tier(day: usize) -> u8 {
    match day {
        0..=6 => 0,
        7..=13 => 1,
        14..=19 => 2,
        _ => 3,
    }
}

/// Every find, whatever day it falls on this year.
pub fn all() -> impl Iterator<Item = &'static Item> {
    FIXED.iter().chain(std::iter::once(&MENORAH))
}

pub fn by_key(key: &str) -> Option<&'static Item> {
    all().chain(std::iter::once(&SNOWMAN)).find(|i| i.key == key)
}

/// A December day to pretend it is (dev builds' admin panel), 0 for the real date.
static PRETEND: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Pretend it's December `day` of this season (0 goes back to the real date).
pub fn pretend(day: u8) {
    PRETEND.store(day.min(31), std::sync::atomic::Ordering::Relaxed);
}

/// The December day being pretended: the admin panel's, else `HL_ADVENT_DAY=n`, else 0.
pub fn pretend_day() -> u8 {
    match PRETEND.load(std::sync::atomic::Ordering::Relaxed) {
        0 => std::env::var("HL_ADVENT_DAY").ok().and_then(|v| v.trim().parse::<u8>().ok()).map_or(0, |d| d.min(31)),
        d => d,
    }
}

/// Today on the local calendar: (year, month, day), or the day being pretended.
pub fn today() -> (i32, u16, u16) {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let (y, m, d) = (t.wYear as i32, t.wMonth, t.wDay);
    match pretend_day() {
        0 => (y, m, d),
        p => (if m < 7 { y - 1 } else { y }, 12, p as u16),
    }
}

/// How many days of the calendar have come (1..=25). In December it's the date; from
/// Christmas on, and outside the season, everything is open. Before December only
/// the first day's find turns up.
pub fn open_days() -> usize {
    let (_, month, day) = today();
    match month {
        12 => (day as usize).clamp(1, 25),
        11 => 1,
        _ => 25,
    }
}

/// The calendar year the current season belongs to (January counts as last December's).
pub fn season_year() -> i32 {
    let (y, m, _) = today();
    if m < 7 {
        y - 1
    } else {
        y
    }
}

/// How many menorah candles are lit today (not counting the shamash): one more each
/// night of Hanukkah, all eight the rest of the time.
pub fn candles() -> u8 {
    if let Some(v) = std::env::var("HL_CANDLES").ok().and_then(|v| v.trim().parse::<u8>().ok()) {
        return v.clamp(1, 8);
    }
    let (y, m, d) = today();
    let today = days_from_civil(y, m as u32, d as u32);
    for year in [y - 1, y] {
        let (hm, hd) = hanukkah_eve(year);
        let eve = days_from_civil(year, hm, hd);
        let night = today - eve + 1;
        if (1..=8).contains(&night) {
            return night as u8;
        }
    }
    8
}

// ---- the Hebrew calendar, just enough to find Hanukkah ---------------------------------

/// Gregorian (month, day) of the evening the first Hanukkah candle is lit in `year`:
/// the eve of 25 Kislev.
pub fn hanukkah_eve(year: i32) -> (u32, u32) {
    let hy = (year + 3761) as i64;
    // Tishri 1 of that Hebrew year, then 30 days of Tishri, all of Heshvan, 24 of Kislev
    let len = elapsed(hy + 1) - elapsed(hy);
    let heshvan = if len % 10 == 5 { 30 } else { 29 };
    let kislev25 = elapsed(hy) + HEBREW_EPOCH + 30 + heshvan + 25;
    let (_, m, d) = civil_from_fixed(kislev25 - 1);
    (m, d)
}

/// Fixed day (R.D. 1 = 1 January, year 1) the Hebrew calendar counts from, less one.
const HEBREW_EPOCH: i64 = -1373429;

fn leap(y: i64) -> bool {
    (7 * y + 1).rem_euclid(19) < 7
}

/// Days from the Hebrew epoch to the eve of Tishri 1 of year `y`, with the
/// postponement rules.
fn elapsed(y: i64) -> i64 {
    let months = 235 * ((y - 1) / 19) + 12 * ((y - 1) % 19) + (7 * ((y - 1) % 19) + 1) / 19;
    let parts = 204 + 793 * (months % 1080);
    let hours = 5 + 12 * months + 793 * (months / 1080) + parts / 1080;
    let day = 1 + 29 * months + hours / 24;
    let p = 1080 * (hours % 24) + parts % 1080;
    let mut alt = day;
    if p >= 19440 || (day % 7 == 2 && p >= 9924 && !leap(y)) || (day % 7 == 1 && p >= 16789 && leap(y - 1)) {
        alt += 1;
    }
    if matches!(alt % 7, 0 | 3 | 5) {
        alt += 1;
    }
    alt
}

fn civil_from_fixed(f: i64) -> (i32, u32, u32) {
    civil_from_days(f - 719163)
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = (yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as i32;
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hanukkah_lands_on_the_right_evenings() {
        // first candle, from published calendars
        let known = [(2023, (12, 7)), (2024, (12, 25)), (2025, (12, 14)), (2026, (12, 4)), (2027, (12, 24)), (2028, (12, 12)), (2029, (12, 1)), (2030, (12, 20)), (2032, (11, 27))];
        for (y, md) in known {
            assert_eq!(hanukkah_eve(y), md, "Hanukkah {y}");
        }
        assert_eq!(days_from_civil(1, 1, 1) + 719163, 1);
    }

    #[test]
    fn the_calendar_always_ends_with_santa() {
        for y in 2020..2060 {
            let c = calendar(y);
            assert_eq!(c.len(), 25);
            assert_eq!(c[24].key, "santa");
            assert_eq!(c.iter().filter(|i| i.key == "menorah").count(), 1);
        }
        assert_eq!(calendar(2026)[3].key, "menorah");
    }
}
