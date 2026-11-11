use chrono::{DateTime, FixedOffset, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paise(i64);
impl Paise {
    pub fn new(value: i64) -> Option<Self> {
        (value >= 0).then_some(Self(value))
    }
    pub fn value(self) -> i64 {
        self.0
    }
    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BasisPoints(u16);
impl BasisPoints {
    pub fn new(value: u16) -> Option<Self> {
        (value <= 10_000).then_some(Self(value))
    }
    pub fn value(self) -> u16 {
        self.0
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecisionStatus {
    Proposed,
    Confirmed,
}

#[derive(Debug, Clone, Copy)]
pub struct Interval {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}
impl Interval {
    pub fn new(start: DateTime<Utc>, end: DateTime<Utc>) -> Option<Self> {
        (start < end).then_some(Self { start, end })
    }
    pub fn overlaps(self, other: Self) -> bool {
        self.start < other.end && other.start < self.end
    }
}
pub fn india_time(instant: DateTime<Utc>) -> DateTime<FixedOffset> {
    instant.with_timezone(&FixedOffset::east_opt(19_800).expect("valid IST offset"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn p0_domain_money_bounds() {
        assert!(Paise::new(-1).is_none());
        assert!(BasisPoints::new(10_001).is_none());
        assert!(
            Paise::new(i64::MAX)
                .unwrap()
                .checked_add(Paise::new(1).unwrap())
                .is_none()
        );
    }
    #[test]
    fn p0_domain_half_open_interval() {
        let a = DateTime::from_timestamp(0, 0).unwrap();
        let b = DateTime::from_timestamp(10, 0).unwrap();
        let c = DateTime::from_timestamp(20, 0).unwrap();
        assert!(
            !Interval::new(a, b)
                .unwrap()
                .overlaps(Interval::new(b, c).unwrap())
        );
        assert!(Interval::new(a, a).is_none());
        assert_eq!(india_time(a).offset().local_minus_utc(), 19_800);
    }
}
