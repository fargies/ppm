/*
 ** Copyright (C) 2025 Sylvain Fargier
 **
 ** This software is provided 'as-is', without any express or implied
 ** warranty.  In no event will the authors be held liable for any damages
 ** arising from the use of this software.
 **
 ** Permission is granted to anyone to use this software for any purpose,
 ** including commercial applications, and to alter it and redistribute it
 ** freely, subject to the following restrictions:
 **
 ** 1. The origin of this software must not be misrepresented; you must not
 **    claim that you wrote the original software. If you use this software
 **    in a product, an acknowledgment in the product documentation would be
 **    appreciated but is not required.
 ** 2. Altered source versions must be plainly marked as such, and must not be
 **    misrepresented as being the original software.
 ** 3. This notice may not be removed or altered from any source distribution.
 **
 ** Author: Sylvain Fargier <fargier.sylvain@gmail.com>
 */

use libc::{CLOCK_MONOTONIC, clock_gettime};
use std::{
    fmt::{self, Debug},
    mem::MaybeUninit,
    ops::{Add, AddAssign, Sub, SubAssign},
    time::Duration,
};

const NSEC_PER_SEC: u32 = 1_000_000_000;

/// Monotonic clock based instant
///
/// Rust built-in [std::time::Instant] is based on non-monotonic clock on MacOS,
/// this causes some large time drifts when device goes to sleep, especially
/// when comparing [std::time::Instant] with [std::time::SystemTime].
///
/// This is a drop-in replacement for [std::time::Instant], providing only a
/// safe saturating api.
#[derive(Clone, Copy)]
pub struct MonotonicInstant {
    sec: u64,
    nsec: u32,
}

pub type Instant = MonotonicInstant;

impl PartialEq for MonotonicInstant {
    fn eq(&self, other: &Self) -> bool {
        self.sec == other.sec && self.nsec == other.nsec
    }
}

impl Eq for MonotonicInstant {}

impl PartialOrd for MonotonicInstant {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for MonotonicInstant {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        match self.sec.cmp(&other.sec) {
            std::cmp::Ordering::Equal => self.nsec.cmp(&other.nsec),
            ret => ret,
        }
    }
}

impl MonotonicInstant {
    pub fn now() -> Self {
        let mut tspec = MaybeUninit::uninit();
        let tspec = unsafe {
            assert_eq!(
                clock_gettime(CLOCK_MONOTONIC, tspec.as_mut_ptr()),
                0,
                "failed to invoke clock_gettime"
            );
            tspec.assume_init()
        };
        Self {
            sec: tspec.tv_sec.try_into().unwrap_or(0),
            nsec: tspec.tv_nsec.try_into().unwrap_or(0),
        }
    }

    pub fn saturating_duration_since(&self, earlier: MonotonicInstant) -> Duration {
        if let Some(sec) = self.sec.checked_sub(earlier.sec) {
            match self.nsec.overflowing_sub(earlier.nsec) {
                (_, true) if sec == 0 => Duration::ZERO,
                (nsec, true) => Duration::new(
                    unsafe { sec.unchecked_sub(1) },
                    (NSEC_PER_SEC as i32 + nsec.cast_signed()).cast_unsigned(),
                ),
                (nsec, false) => Duration::new(sec, nsec),
            }
        } else {
            Duration::ZERO
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.saturating_duration_since(Self::now())
    }
}

impl Debug for MonotonicInstant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MonotonicInstant")
            .field("tv_sec", &self.sec)
            .field("tv_nsec", &self.nsec)
            .finish()
    }
}

impl Add<Duration> for MonotonicInstant {
    type Output = MonotonicInstant;

    fn add(self, rhs: Duration) -> Self::Output {
        let mut ret = self;
        ret += rhs;
        ret
    }
}

impl AddAssign<Duration> for MonotonicInstant {
    fn add_assign(&mut self, rhs: Duration) {
        self.nsec = self.nsec.saturating_add(rhs.subsec_nanos());
        if self.nsec >= NSEC_PER_SEC {
            self.nsec = unsafe { self.nsec.unchecked_sub(NSEC_PER_SEC) };
            self.sec = self.sec.saturating_add(rhs.as_secs()).saturating_add(1);
        } else {
            self.sec = self.sec.saturating_add(rhs.as_secs());
        }
    }
}

impl Sub<Duration> for MonotonicInstant {
    type Output = MonotonicInstant;

    fn sub(self, rhs: Duration) -> Self::Output {
        let mut ret = self;
        ret -= rhs;
        ret
    }
}

impl SubAssign<Duration> for MonotonicInstant {
    fn sub_assign(&mut self, rhs: Duration) {
        if let Some(sec) = self.sec.checked_sub(rhs.as_secs()) {
            match self.nsec.overflowing_sub(rhs.subsec_nanos()) {
                (_, true) if sec == 0 => {
                    self.sec = 0;
                    self.nsec = 0;
                }
                (nsec, true) => {
                    self.sec = unsafe { sec.unchecked_sub(1) };
                    self.nsec = (NSEC_PER_SEC as i32 + nsec.cast_signed()).cast_unsigned();
                }
                (nsec, false) => {
                    self.sec = sec;
                    self.nsec = nsec;
                }
            }
        } else {
            self.sec = 0;
            self.nsec = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::*;

    #[test]
    fn platform_sanity_check() {
        let origin: MonotonicInstant = unsafe { std::mem::zeroed() };
        assert_ne!(MonotonicInstant::now(), origin);
    }

    #[test]
    fn duration_since() {
        let now = MonotonicInstant::now();

        let later = now + Duration::from_secs(10);
        assert_eq!(
            later.saturating_duration_since(now),
            Duration::from_secs(10)
        );

        eprintln!(
            "later={later:?} now={now:?} ret={:?}",
            later - Duration::from_secs(10)
        );
        assert_eq!(later - Duration::from_secs(10), now);
        assert_eq!(now.saturating_duration_since(later), Duration::ZERO);

        let later = later - Duration::from_millis(100);
        assert_eq!(
            later.saturating_duration_since(now),
            Duration::from_millis(9900)
        );
    }

    #[test]
    fn operations() {
        let now = MonotonicInstant::now();

        let mut other = now;
        other += Duration::from_secs(10);
        other += Duration::from_millis(500);
        other += Duration::from_millis(500);
        other -= Duration::from_millis(250);
        other -= Duration::from_millis(250);
        assert_eq!(other - Duration::from_millis(10500), now);
        assert_eq!(other.cmp(&now), Ordering::Greater);
        assert!(other > now);
        assert_eq!(now.cmp(&other), Ordering::Less);
        assert!(now <= other);

        assert_eq!(now.cmp(&now), Ordering::Equal);
        assert!(now == now);
    }

    #[test]
    fn overflows() {
        /* test unusual overflows */
        let origin: MonotonicInstant = unsafe { std::mem::zeroed() };

        assert_eq!(origin - Duration::from_secs(1), origin);
        assert_eq!(origin - Duration::from_millis(100), origin);

        let later = origin + Duration::from_secs(1);
        assert_eq!(later - Duration::from_secs(2), origin);
        assert_eq!(
            later - Duration::from_millis(100),
            origin + Duration::from_millis(900)
        );
        assert_eq!(origin.saturating_duration_since(origin), Duration::ZERO);
        assert_eq!(origin.saturating_duration_since(later), Duration::ZERO);

        assert_eq!(
            (origin + Duration::from_secs(5))
                .saturating_duration_since(origin + Duration::from_millis(4250)),
            Duration::from_millis(750)
        );
    }
}
