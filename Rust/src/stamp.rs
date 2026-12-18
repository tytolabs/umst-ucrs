// SPDX-FileCopyrightText: 2026 Santhosh Shyamsundar and Santosh Prabhu Shenbagamoorthy
// SPDX-License-Identifier: AGPL-3.0-or-later
//! One stamp for every durable record: the [`Stamp`] sum, the UTC instant it carries and the typed refusals of both.
//!
//! A stamp states how much it witnesses. `UcrsTier2` is emitted by a [`crate::observation::TemporalWitness`] built
//! from a stated configuration; `WallPlusSeq` is a wall instant joined to a ucrs sequence number (the receipts' stamp);
//! `WallOnly` is a wall instant alone; `GitCommitClaim` is a commit's author-chosen time, which never confirms or
//! refutes order; `Absent` names why a record carries no stamp. Only stamps that carry a sequence number are ordered,
//! and only by that number. An instant is UTC (`Z`); an offset such as `+05:30` is refused when it is read, so two
//! instants always compare as instants and never as strings. A stamp of a kind that requires a sequence number and
//! lacks one does not deserialise.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Milliseconds since the Unix epoch, read and written only as an RFC 3339 instant in UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UtcInstant {
    unix_ms: i64,
}

/// Why a text is not a UTC instant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstantRefusal {
    /// The text carries an offset other than `Z`.
    NotUtc { text: String },
    /// The text is not `YYYY-MM-DDTHH:MM:SS[.fff]Z`.
    Malformed { text: String },
    /// A field is outside its range (month 13, second 61, day 31 of a 30-day month).
    OutOfRange { text: String },
}

impl fmt::Display for InstantRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotUtc { text } => write!(f, "instant `{text}` is not in UTC (Z)"),
            Self::Malformed { text } => {
                write!(f, "instant `{text}` is not YYYY-MM-DDTHH:MM:SS[.fff]Z")
            }
            Self::OutOfRange { text } => write!(f, "instant `{text}` has a field out of range"),
        }
    }
}

impl std::error::Error for InstantRefusal {}

/// Days since 1970-01-01 of a proleptic Gregorian civil date (Hinnant's days_from_civil).
const fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of a day count since 1970-01-01 (Hinnant's civil_from_days).
const fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

const fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

fn digits(s: &str) -> Option<i64> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

impl UtcInstant {
    /// The instant `unix_ms` milliseconds after the Unix epoch.
    #[must_use]
    pub const fn from_unix_ms(unix_ms: i64) -> Self {
        Self { unix_ms }
    }

    /// Milliseconds since the Unix epoch.
    #[must_use]
    pub const fn unix_ms(self) -> i64 {
        self.unix_ms
    }

    /// Calendar `(year, month)` in UTC (`month` in `1..=12`), total for every `UtcInstant`
    /// including instants before the Unix epoch (`unix_ms < 0`).
    #[must_use]
    pub const fn calendar_month_utc(self) -> (i64, u8) {
        let secs = self.unix_ms.div_euclid(1_000);
        let days = secs.div_euclid(86_400);
        let (year, month, _day) = civil_from_days(days);
        (year, month as u8)
    }

    /// Read an RFC 3339 instant in UTC (`2026-10-20T14:13:36Z`, optionally with up to three fraction digits).
    ///
    /// # Errors
    ///
    /// [`InstantRefusal::NotUtc`] for an offset other than `Z`, [`InstantRefusal::Malformed`] for any other shape,
    /// [`InstantRefusal::OutOfRange`] for a field outside its range.
    pub fn parse(text: &str) -> Result<Self, InstantRefusal> {
        let malformed = || InstantRefusal::Malformed {
            text: text.to_string(),
        };
        if text.len() < 20 || !text.is_char_boundary(19) {
            return Err(malformed());
        }
        let (head, tail) = text.split_at(19);
        let b = head.as_bytes();
        if b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
            return Err(malformed());
        }
        let (fraction, zone) = match tail.strip_prefix('.') {
            Some(rest) => {
                let k = rest
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(rest.len());
                (&rest[..k], &rest[k..])
            }
            None => ("", tail),
        };
        match zone {
            "Z" => {}
            z if z.starts_with('+') || z.starts_with('-') || z == "z" => {
                return Err(InstantRefusal::NotUtc {
                    text: text.to_string(),
                })
            }
            _ => return Err(malformed()),
        }
        if fraction.len() > 3 || (tail.starts_with('.') && fraction.is_empty()) {
            return Err(malformed());
        }
        let field = |r: std::ops::Range<usize>| digits(&head[r]).ok_or_else(malformed);
        let (y, mo, d, h, mi, s) = (
            field(0..4)?,
            field(5..7)?,
            field(8..10)?,
            field(11..13)?,
            field(14..16)?,
            field(17..19)?,
        );
        if !(1..=12).contains(&mo)
            || d < 1
            || d > days_in_month(y, mo)
            || h > 23
            || mi > 59
            || s > 59
        {
            return Err(InstantRefusal::OutOfRange {
                text: text.to_string(),
            });
        }
        let ms = if fraction.is_empty() {
            0
        } else {
            digits(fraction).ok_or_else(malformed)? * 10_i64.pow(3 - fraction.len() as u32)
        };
        let secs = days_from_civil(y, mo, d) * 86_400 + h * 3_600 + mi * 60 + s;
        Ok(Self {
            unix_ms: secs * 1_000 + ms,
        })
    }
}

impl fmt::Display for UtcInstant {
    /// Seconds precision when the instant is a whole second, milliseconds otherwise; always `Z`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let secs = self.unix_ms.div_euclid(1_000);
        let ms = self.unix_ms.rem_euclid(1_000);
        let (y, mo, d) = civil_from_days(secs.div_euclid(86_400));
        let sod = secs.rem_euclid(86_400);
        write!(
            f,
            "{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}",
            sod / 3_600,
            sod % 3_600 / 60,
            sod % 60
        )?;
        if ms != 0 {
            write!(f, ".{ms:03}")?;
        }
        f.write_str("Z")
    }
}

impl Serialize for UtcInstant {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for UtcInstant {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}

/// The stamp of a durable record, tagged on the wire by `stamp_tier`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "stamp_tier")]
pub enum Stamp {
    /// Emitted by a temporal witness: sequence, instant, the clock's phase entropy and the credit head (fixed point at
    /// `scale`); the credit head is `None` while the witness's ledger holds no peer.
    UcrsTier2 {
        ucrs_seq: u64,
        observed_at_wall: UtcInstant,
        phase_entropy_bits_q: i64,
        credit_head_bits_q: Option<i64>,
        scale: i64,
    },
    /// A wall instant joined to a ucrs sequence number (the stamp of receipts and ledger rows).
    WallPlusSeq {
        ucrs_seq: u64,
        observed_at_wall: UtcInstant,
    },
    /// A wall instant alone; it orders nothing.
    WallOnly { observed_at_wall: UtcInstant },
    /// A commit's author-chosen time: a claim that never confirms or refutes order.
    GitCommitClaim {
        commit: String,
        observed_at_wall: UtcInstant,
    },
    /// No stamp, with the reason (a pre-rule record without a commit, a source that records none).
    Absent { why: String },
}

impl Stamp {
    /// The ucrs sequence number, for the stamps that carry one.
    #[must_use]
    pub const fn ucrs_seq(&self) -> Option<u64> {
        match self {
            Self::UcrsTier2 { ucrs_seq, .. } | Self::WallPlusSeq { ucrs_seq, .. } => {
                Some(*ucrs_seq)
            }
            Self::WallOnly { .. } | Self::GitCommitClaim { .. } | Self::Absent { .. } => None,
        }
    }

    /// The instant the stamp states, when it states one.
    #[must_use]
    pub const fn instant(&self) -> Option<UtcInstant> {
        match self {
            Self::UcrsTier2 {
                observed_at_wall, ..
            }
            | Self::WallPlusSeq {
                observed_at_wall, ..
            }
            | Self::WallOnly { observed_at_wall }
            | Self::GitCommitClaim {
                observed_at_wall, ..
            } => Some(*observed_at_wall),
            Self::Absent { .. } => None,
        }
    }

    /// Whether `self` precedes `other`: decided only when both carry a sequence number, and then by that number
    /// alone; `None` otherwise (a wall instant, a commit claim or an absence orders nothing).
    #[must_use]
    pub fn precedes(&self, other: &Self) -> Option<bool> {
        Some(self.ucrs_seq()? < other.ucrs_seq()?)
    }
}

/// Why a temporal witness cannot be built or cannot stamp.
#[derive(Debug, Clone, PartialEq)]
pub enum StampRefusal {
    /// The configured drift is not a finite non-negative number of parts per billion.
    Drift { drift_ppb: f64 },
    /// The configured temperature interval is not `0 < lo <= hi` with both ends finite (kelvin).
    Temperature { lo_k: f64, hi_k: f64 },
    /// The system clock reads before the Unix epoch or beyond the instant range.
    ClockUnreadable { reason: String },
    /// The wall clock went back from the witness's last stamp; stamps never decrease.
    ClockWentBack { last: UtcInstant, now: UtcInstant },
    /// The sequence number would overflow.
    SequenceExhausted,
    /// A clock reading is not finite.
    NonFinite { quantity: &'static str },
}

impl fmt::Display for StampRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Drift { drift_ppb } => {
                write!(f, "drift {drift_ppb} ppb is not finite and non-negative")
            }
            Self::Temperature { lo_k, hi_k } => write!(
                f,
                "temperature interval [{lo_k}, {hi_k}] K is not 0 < lo <= hi"
            ),
            Self::ClockUnreadable { reason } => {
                write!(f, "the system clock does not read: {reason}")
            }
            Self::ClockWentBack { last, now } => {
                write!(f, "the wall clock went back from {last} to {now}")
            }
            Self::SequenceExhausted => f.write_str("the ucrs sequence is exhausted"),
            Self::NonFinite { quantity } => write!(f, "{quantity} is not finite"),
        }
    }
}

impl std::error::Error for StampRefusal {}

/// The stated configuration of a temporal witness: no field takes a default. The temperature is a Policy interval in
/// kelvin; a lower bound computed from it (a Landauer floor) uses its lower end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TemporalConfig {
    pub peer_id: crate::credit::PeerId,
    /// Local oscillator drift (parts per billion), given.
    pub drift_ppb: f64,
    /// Lower end of the Policy temperature interval (kelvin).
    pub temperature_lo_k: f64,
    /// Upper end of the Policy temperature interval (kelvin).
    pub temperature_hi_k: f64,
}

impl TemporalConfig {
    /// The configuration, checked: drift finite and non-negative, `0 < lo <= hi` with both ends finite.
    ///
    /// # Errors
    ///
    /// [`StampRefusal::Drift`] or [`StampRefusal::Temperature`] naming the offending values.
    pub fn checked(self) -> Result<Self, StampRefusal> {
        if !(self.drift_ppb.is_finite() && self.drift_ppb >= 0.0) {
            return Err(StampRefusal::Drift {
                drift_ppb: self.drift_ppb,
            });
        }
        let (lo, hi) = (self.temperature_lo_k, self.temperature_hi_k);
        if !(lo.is_finite() && hi.is_finite() && lo > 0.0 && lo <= hi) {
            return Err(StampRefusal::Temperature { lo_k: lo, hi_k: hi });
        }
        Ok(self)
    }
}

/// The current wall instant.
///
/// # Errors
///
/// [`StampRefusal::ClockUnreadable`] when the system clock reads before the Unix epoch or beyond `i64` milliseconds.
pub fn wall_now() -> Result<UtcInstant, StampRefusal> {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| StampRefusal::ClockUnreadable {
            reason: e.to_string(),
        })?;
    i64::try_from(since.as_millis())
        .map(UtcInstant::from_unix_ms)
        .map_err(|e| StampRefusal::ClockUnreadable {
            reason: e.to_string(),
        })
}
