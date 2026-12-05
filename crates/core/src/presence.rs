//! Status agen menurut jam: bekerja, ngopi, makan siang, atau tidur.

use crate::model::Agent;

/// Lama agen lembur setelah dibangunkan.
pub const WAKE_MS: u64 = 60 * 60 * 1000;

const COFFEE: [(u32, u32); 2] = [(10 * 60, 10 * 60 + 15), (15 * 60, 15 * 60 + 15)];
const LUNCH: (u32, u32) = (12 * 60, 13 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Working,
    Coffee,
    Lunch,
    Sleeping,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Working => "bekerja",
            Status::Coffee => "ngopi",
            Status::Lunch => "makan siang",
            Status::Sleeping => "tidur",
        }
    }

    pub fn emoji(self) -> &'static str {
        match self {
            Status::Working => "💼",
            Status::Coffee => "☕",
            Status::Lunch => "🍽️",
            Status::Sleeping => "😴",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    /// Menit sejak 00:00 waktu lokal (0..1440).
    pub minute: u32,
    pub now_ms: u64,
}

impl Clock {
    /// `tz_offset_min`: selisih zona waktu lokal dari UTC dalam menit (WIB = 420).
    pub fn from_utc(now_ms: u64, tz_offset_min: i32) -> Clock {
        let total = (now_ms / 60_000) as i64 + tz_offset_min as i64;
        Clock { minute: total.rem_euclid(1440) as u32, now_ms }
    }
}

fn within(m: u32, start: u32, end: u32) -> bool {
    if start <= end {
        m >= start && m < end
    } else {
        m >= start || m < end
    }
}

pub fn status(agent: &Agent, c: Clock) -> Status {
    if agent.is_leader || c.now_ms < agent.woken_until {
        return Status::Working;
    }
    let (start, end) = (agent.start_min as u32, agent.end_min as u32);
    if start == end || !within(c.minute, start, end) {
        return Status::Sleeping;
    }
    if COFFEE.iter().any(|&(a, b)| within(c.minute, a, b)) {
        return Status::Coffee;
    }
    if within(c.minute, LUNCH.0, LUNCH.1) {
        return Status::Lunch;
    }
    Status::Working
}

pub fn format_hm(min: u16) -> String {
    format!("{:02}:{:02}", min / 60 % 24, min % 60)
}

pub fn parse_hm(s: &str) -> Option<u16> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(h: u32, m: u32) -> Clock {
        Clock { minute: h * 60 + m, now_ms: 1_000 }
    }
    fn writer() -> Agent {
        Agent::member("w", "Writer", "r", "p")
    }

    #[test]
    fn default_day() {
        let a = writer();
        assert_eq!(status(&a, at(7, 59)), Status::Sleeping);
        assert_eq!(status(&a, at(8, 0)), Status::Working);
        assert_eq!(status(&a, at(10, 0)), Status::Coffee);
        assert_eq!(status(&a, at(10, 14)), Status::Coffee);
        assert_eq!(status(&a, at(10, 15)), Status::Working);
        assert_eq!(status(&a, at(12, 0)), Status::Lunch);
        assert_eq!(status(&a, at(12, 59)), Status::Lunch);
        assert_eq!(status(&a, at(13, 0)), Status::Working);
        assert_eq!(status(&a, at(15, 5)), Status::Coffee);
        assert_eq!(status(&a, at(16, 59)), Status::Working);
        assert_eq!(status(&a, at(17, 0)), Status::Sleeping);
        assert_eq!(status(&a, at(0, 0)), Status::Sleeping);
    }

    #[test]
    fn leader_never_sleeps_and_wake_overrides() {
        assert_eq!(status(&Agent::leader(), at(3, 0)), Status::Working);
        let mut a = writer();
        a.woken_until = 5_000;
        assert_eq!(status(&a, at(3, 0)), Status::Working);
        assert_eq!(status(&a, Clock { minute: 3 * 60, now_ms: 5_000 }), Status::Sleeping);
    }

    #[test]
    fn custom_and_overnight_hours() {
        let mut a = writer();
        a.start_min = 22 * 60;
        a.end_min = 6 * 60;
        assert_eq!(status(&a, at(23, 0)), Status::Working);
        assert_eq!(status(&a, at(5, 59)), Status::Working);
        assert_eq!(status(&a, at(12, 0)), Status::Sleeping);
        a.start_min = a.end_min;
        assert_eq!(status(&a, at(9, 0)), Status::Sleeping);
    }

    #[test]
    fn clock_applies_timezone() {
        // 01:00 UTC = 08:00 WIB
        let c = Clock::from_utc(60 * 60 * 1000, 420);
        assert_eq!(c.minute, 8 * 60);
        // melewati tengah malam ke hari sebelumnya
        assert_eq!(Clock::from_utc(60 * 60 * 1000, -120).minute, 23 * 60);
    }

    #[test]
    fn time_text_roundtrip() {
        assert_eq!(format_hm(8 * 60 + 5), "08:05");
        assert_eq!(parse_hm("17:30"), Some(17 * 60 + 30));
        assert_eq!(parse_hm(" 9:05 "), Some(9 * 60 + 5));
        assert_eq!(parse_hm("24:00"), None);
        assert_eq!(parse_hm("abc"), None);
    }
}
