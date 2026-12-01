//! three-digit fixed point numbers, as gropdf_zig writes every position:
//! exact to a thousandth, never negative (a subtraction below zero gives
//! zero)

use std::fmt;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FixPoint {
    pub integer: u64,
    pub fraction: u64,
}

impl fmt::Display for FixPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{:03}", self.integer, self.fraction)
    }
}

impl FixPoint {
    /// n / d, truncated to three decimals
    #[must_use]
    pub fn from(n: u64, d: u64) -> Self {
        let mut r = FixPoint { integer: n / d, fraction: 0 };
        let mut rest = n % d;
        for _ in 0..3 {
            let scaled = 10 * rest;
            rest = scaled % d;
            r.fraction = r.fraction * 10 + scaled / d;
        }
        r
    }

    /// n - self, zero if that would be negative
    #[must_use]
    pub fn subtract_from(self, n: u64) -> Self {
        if self.integer > n || (self.integer == n && self.fraction > 0) {
            return FixPoint::default();
        }
        let mut r = FixPoint { integer: n - self.integer, fraction: 0 };
        if self.fraction > 0 {
            r.fraction = 1000 - self.fraction;
            r.integer -= 1;
        }
        r
    }

    /// self - o, zero if that would be negative
    #[must_use]
    pub fn sub(self, o: Self) -> Self {
        if o.integer > self.integer {
            return FixPoint::default();
        }
        let mut r = FixPoint { integer: self.integer - o.integer, fraction: 0 };
        if o.fraction > self.fraction {
            if r.integer == 0 {
                return FixPoint::default();
            }
            r.fraction = 1000 + self.fraction - o.fraction;
            r.integer -= 1;
        } else {
            r.fraction = self.fraction - o.fraction;
        }
        r
    }

    #[must_use]
    pub fn add(self, o: Self) -> Self {
        let mut r = FixPoint { integer: self.integer + o.integer, fraction: self.fraction + o.fraction };
        if r.fraction >= 1000 {
            r.integer += 1;
            r.fraction -= 1000;
        }
        r
    }

    /// in thousandths
    #[must_use]
    pub fn milli(self) -> i64 {
        self.integer as i64 * 1000 + self.fraction as i64
    }

    #[must_use]
    pub fn as_f64(self) -> f64 {
        self.integer as f64 + self.fraction as f64 / 1000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fp(i: u64, f: u64) -> FixPoint {
        FixPoint { integer: i, fraction: f }
    }

    #[test]
    fn construction() {
        assert_eq!(FixPoint::from(15, 2), fp(7, 500));
        assert_eq!(FixPoint::from(10, 3), fp(3, 333));
        assert_eq!(FixPoint::from(1, 1000), fp(0, 1));
        assert_eq!(FixPoint::from(8800, 1000).to_string(), "8.800");
    }

    #[test]
    fn arithmetic_clamps_at_zero() {
        assert_eq!(fp(1, 500).add(fp(0, 500)), fp(2, 0));
        assert_eq!(fp(1, 500).sub(fp(0, 700)), fp(0, 800));
        assert_eq!(fp(1, 0).sub(fp(2, 0)), fp(0, 0));
        assert_eq!(fp(1, 0).sub(fp(1, 500)), fp(0, 0));
        assert_eq!(fp(4, 999).subtract_from(5), fp(0, 1));
        assert_eq!(fp(3, 500).subtract_from(3), fp(0, 0));
    }
}
