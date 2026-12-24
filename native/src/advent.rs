//! The advent calendar: new things a present can hold for each day of December, up
//! to Christmas Day, up to three a day. A day's finds only start turning up in presents
//! once that day has come, and they get grander as Christmas gets closer: little
//! things in the first week, animals and lit-up pieces in the middle, the showpieces
//! (and the twelve days of Christmas) at the end.
//!
//! Each day has one headline find (the big pieces in `FIXED`) and up to two smaller
//! ones (`EXTRA`, pinned to a date). The menorah doesn't keep a fixed day: it comes on
//! the first night of Hanukkah, whenever that falls, and the other headliners shuffle
//! round it; the smaller finds keep their dates.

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

/// The first present, independent of the December schedule.
pub const TREE: Item = it("tree", "Tree", Find::Thing(Deco::Tree));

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
    it("countdown", "Christmas countdown", Find::Thing(Deco::Countdown)),
    it("rudolph", "Rudolph", Find::Pet(Breed::Rudolph)),
    it("santa", "Santa", Find::Thing(Deco::Santa)),
];

/// The smaller finds, each pinned to its December date: two a day.
pub const EXTRA: [(u8, Item); 50] = [
    (1, it("peppermint", "Peppermint", Find::Thing(Deco::Peppermint))),
    (1, it("wrappedcandy", "Wrapped candy", Find::Thing(Deco::WrappedCandy))),
    (2, it("lollipop", "Lollipop", Find::Thing(Deco::Lollipop))),
    (2, it("gingerstar", "Gingerbread star", Find::Thing(Deco::GingerStar))),
    (3, it("candle", "Candle", Find::Thing(Deco::Candle))),
    (3, it("cocoa", "Hot cocoa", Find::Thing(Deco::Cocoa))),
    (4, it("holly", "Holly", Find::Thing(Deco::Holly))),
    (4, it("bow", "Christmas bow", Find::Thing(Deco::Bow))),
    (5, it("mitten", "Mitten", Find::Thing(Deco::Mitten))),
    (5, it("knithat", "Knit hat", Find::Thing(Deco::KnitHat))),
    (6, it("ornament", "Ornament", Find::Thing(Deco::Ornament))),
    (6, it("starornament", "Star ornament", Find::Thing(Deco::StarOrnament))),
    (7, it("jinglebell", "Jingle bell", Find::Thing(Deco::JingleBell))),
    (7, it("pear", "Pear", Find::Thing(Deco::Pear))),
    (8, it("drum", "Toy drum", Find::Thing(Deco::Drum))),
    (8, it("top", "Spinning top", Find::Thing(Deco::Top))),
    (9, it("skates", "Ice skates", Find::Thing(Deco::Skates))),
    (9, it("snowballs", "Snowballs", Find::Thing(Deco::Snowballs))),
    (10, it("gingertree", "Gingerbread tree", Find::Thing(Deco::GingerTree))),
    (11, it("mistletoe", "Mistletoe", Find::Thing(Deco::Mistletoe))),
    (11, it("stocking", "Stocking", Find::Thing(Deco::Stocking))),
    (12, it("shovel", "Snow shovel", Find::Thing(Deco::Shovel))),
    (12, it("sled", "Sled", Find::Thing(Deco::Sled))),
    (13, it("rockinghorse", "Rocking horse", Find::Thing(Deco::RockingHorse))),
    (14, it("santahat", "Santa hat", Find::Thing(Deco::SantaHat))),
    (15, it("elfhat", "Elf hat", Find::Thing(Deco::ElfHat))),
    (15, it("jackinthebox", "Jack-in-the-box", Find::Thing(Deco::JackInBox))),
    (16, it("sweater", "Ugly sweater", Find::Thing(Deco::Sweater))),
    (17, it("yulelog", "Yule log", Find::Thing(Deco::YuleLog))),
    (18, it("minitree", "Little tree", Find::Thing(Deco::MiniTree))),
    (18, it("nutcracker", "Nutcracker", Find::Thing(Deco::Nutcracker))),
    (19, it("doves", "Two turtle doves", Find::Thing(Deco::Doves))),
    (20, it("rings", "Five golden rings", Find::Thing(Deco::Rings))),
    (21, it("goose", "Goose and golden egg", Find::Thing(Deco::Goose))),
    (22, it("angel", "Angel", Find::Thing(Deco::Angel))),
    (22, it("swan", "Swan", Find::Thing(Deco::Swan))),
    (23, it("partridge", "Partridge in a pear tree", Find::Thing(Deco::Partridge))),
    (23, it("piper", "Piper", Find::Thing(Deco::Piper))),
    (24, it("cookieplate", "Cookies for Santa", Find::Thing(Deco::CookiePlate))),
    (24, it("drummer", "Drummer", Find::Thing(Deco::Drummer))),
    (10, it("gumdrops", "Gumdrops", Find::Thing(Deco::Gumdrops))),
    (13, it("snowfort", "Snow fort", Find::Thing(Deco::SnowFort))),
    (14, it("train", "Toy train", Find::Thing(Deco::Train))),
    (16, it("kettle", "Kettle", Find::Thing(Deco::Kettle))),
    (17, it("fox", "Fox", Find::Thing(Deco::Fox))),
    (19, it("grinch", "Grinch", Find::Thing(Deco::Grinch))),
    (20, it("musicbox", "Music box", Find::Thing(Deco::MusicBox))),
    (21, it("giftsack", "Santa's sack", Find::Thing(Deco::GiftSack))),
    (25, it("presents", "Presents", Find::Thing(Deco::Presents))),
    (25, it("fireplace", "Fireplace", Find::Thing(Deco::Fireplace))),
];

/// How many finds a day can open, at most.
pub const PER_DAY: usize = 3;

/// This year's calendar, a day at a time: 25 days, each its headliner first, then
/// its smaller finds.
pub fn days(year: i32) -> Vec<Vec<&'static Item>> {
    let m = menorah_day(year);
    let mut heads: Vec<&Item> = FIXED.iter().collect();
    heads.insert(m - 1, &MENORAH);
    heads
        .into_iter()
        .enumerate()
        .map(|(i, head)| {
            let mut day = vec![head];
            day.extend(EXTRA.iter().filter(|(d, _)| *d as usize == i + 1).map(|(_, it)| it));
            day
        })
        .collect()
}

/// This year's calendar as one list, day 1's finds first.
pub fn calendar(year: i32) -> Vec<&'static Item> {
    days(year).concat()
}

/// Which day (1-based) `key` opens on this year, 1 if it's not on the calendar.
pub fn day_of(year: i32, key: &str) -> usize {
    days(year).iter().position(|d| d.iter().any(|i| i.key == key)).map_or(1, |d| d + 1)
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
    FIXED.iter().chain([&TREE, &MENORAH]).chain(EXTRA.iter().map(|(_, it)| it))
}

/// Bits of food pulled off bigger things: kept in the box like anything else, but in
/// no present and not part of the collection.
pub const PIECES: [Item; 7] = [
    it("marshmallow", "Marshmallow", Find::Thing(Deco::Marshmallow)),
    it("cookie", "Cookie", Find::Thing(Deco::Cookie)),
    it("gumdrop", "Gumdrop", Find::Thing(Deco::Gumdrop)),
    it("sweet", "Sweet", Find::Thing(Deco::Sweet)),
    it("berry", "Berry", Find::Thing(Deco::Berry)),
    it("carrot", "Carrot", Find::Thing(Deco::Carrot)),
    it("milk", "Glass of milk", Find::Thing(Deco::Milk)),
];

/// The find that's this thing, bits of food included.
pub fn thing(d: Deco) -> Option<&'static Item> {
    all().chain(PIECES.iter()).find(|i| i.find == Find::Thing(d))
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

/// What the Christmas clock has left to count.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Left {
    Days(u32),
    /// Christmas Eve: hours to midnight, 24 down to 1
    Hours(u32),
    Christmas,
}

/// Whole calendar days until Christmas Eve, then the hours left of it. `HL_ADVENT_HOUR=n`
/// pretends it's hour `n` (0..=23), as `HL_ADVENT_DAY` does the day.
pub fn countdown() -> Left {
    let (year, month, day) = today();
    let hour = std::env::var("HL_ADVENT_HOUR").ok().and_then(|v| v.trim().parse::<u32>().ok());
    let hour = hour.unwrap_or_else(|| unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }.wHour as u32);
    left(year, month as u32, day as u32, hour)
}

/// Part hours round up, so the last hour reads 1 right up to midnight.
fn left(year: i32, month: u32, day: u32, hour: u32) -> Left {
    match remaining(year, month, day) {
        0 => Left::Christmas,
        1 => Left::Hours(24 - hour.min(23)),
        n => Left::Days(n),
    }
}

fn remaining(year: i32, month: u32, day: u32) -> u32 {
    let target = year + i32::from(month == 12 && day > 25);
    (days_from_civil(target, 12, 25) - days_from_civil(year, month, day)) as u32
}

#[test]
fn countdown_rolls_over_at_local_midnight() {
    assert_eq!(remaining(2026, 12, 12), 13);
    assert_eq!(remaining(2026, 12, 24), 1);
    assert_eq!(remaining(2026, 12, 25), 0);
    assert_eq!(remaining(2026, 12, 26), 364);
    assert_eq!(remaining(2027, 12, 26), 365);
}

#[test]
fn countdown_turns_to_hours_on_christmas_eve() {
    assert_eq!(left(2026, 12, 23, 23), Left::Days(2));
    assert_eq!(left(2026, 12, 24, 0), Left::Hours(24));
    assert_eq!(left(2026, 12, 24, 12), Left::Hours(12));
    assert_eq!(left(2026, 12, 24, 23), Left::Hours(1));
    assert_eq!(left(2026, 12, 25, 0), Left::Christmas);
    assert_eq!(left(2026, 12, 26, 0), Left::Days(364));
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
            let d = days(y);
            assert_eq!(d.len(), 25);
            assert_eq!(d[24][0].key, "santa");
            assert!(d.iter().all(|day| day.len() == PER_DAY));
            assert_eq!(calendar(y).len(), 75);
            assert!(!calendar(y).iter().any(|it| it.key == TREE.key));
            assert_eq!(by_key("tree").unwrap().find, Find::Thing(Deco::Tree));
            assert_eq!(calendar(y).iter().filter(|i| i.key == "menorah").count(), 1);
        }
        assert_eq!(days(2026)[3][0].key, "menorah");
        assert_eq!(days(2026)[22][0].key, "countdown");
    }

    #[test]
    fn every_find_has_its_own_key_and_thing() {
        let all: Vec<_> = all().collect();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a.key, b.key);
                assert_ne!(a.find, b.find, "{} and {}", a.key, b.key);
            }
        }
        assert!(EXTRA.iter().all(|(d, _)| (1..=25).contains(d)));
    }
}
