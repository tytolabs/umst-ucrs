// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: MIT
//! Immutable observation stamps for durable logs (`UcrsObservedAt`).
//!
//! Wire shape aligns with [`contribution.v1`](https://github.com/tytolabs/umst-concrete-cartridge/schemas/contribution.v1.json)
//! `observed_at` and [`Docs/LOGGING_POLICY.md`](../../Docs/LOGGING_POLICY.md).

use crate::clock::LocalClock;
use crate::credit::CreditLedger;
use crate::AgentConfig;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Fixed-point scale for entropy / credit fields on the public wire.
pub const WIRE_SCALE: i64 = 1_000_000;

/// Tier tag for observation stamps (never omit on durable writes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum StampTier {
    UcrsTier2,
    WallOnly,
    Absent,
    Synthetic,
}

impl StampTier {
    #[must_use]
    pub const fn as_wire_str(self) -> &'static str {
        match self {
            Self::UcrsTier2 => "UcrsTier2",
            Self::WallOnly => "WallOnly",
            Self::Absent => "Absent",
            Self::Synthetic => "Synthetic",
        }
    }
}

/// Canonical UCRS observation stamp (Tier-2 default for open contributors).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UcrsObservedAt {
    pub stamp_tier: StampTier,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ucrs_seq: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase_entropy_bits_q: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase_entropy_bits_scale: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit_head_bits_q: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit_head_bits_scale: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wall_ms: Option<u64>,
}

/// Integer-only `observed_at.v2` wire (matches cartridge `ObservedAtV2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedAtV2Wire {
    pub schema_version: String,
    pub stamp_tier: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ucrs_seq: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase_entropy_bits_q: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase_entropy_bits_scale: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit_head_bits_q: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit_head_bits_scale: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wall_ms: Option<u64>,
}

/// Minimum contributor credit (bits) required for inbox promote / promotion (U2 witness gate).
pub const MIN_PROMOTION_CREDIT_BITS: f64 = 1.0;

/// Decode fixed-point credit head from contribution `observed_at` wire fields.
#[must_use]
pub fn credit_head_bits_from_wire(q: Option<i64>, scale: Option<i64>) -> Option<f64> {
    let q = q?;
    let scale = scale?;
    if scale <= 0 {
        return None;
    }
    Some(q as f64 / scale as f64)
}

/// Credit admits promotion when head ≥ `min_bits` (Byzantine / low-trust quarantine otherwise).
#[must_use]
pub fn credit_admits_promotion(credit_bits: Option<f64>, min_bits: f64) -> bool {
    credit_bits.is_some_and(|c| c.is_finite() && c >= min_bits)
}

impl UcrsObservedAt {
    /// Wire v2 JSON shape (`observed_at.v2` integer fields — cartridge parity).
    #[must_use]
    pub fn to_v2_wire(&self) -> ObservedAtV2Wire {
        ObservedAtV2Wire {
            schema_version: "observed_at.v2".into(),
            stamp_tier: self.stamp_tier.as_wire_str().into(),
            ucrs_seq: self.ucrs_seq,
            phase_entropy_bits_q: self.phase_entropy_bits_q,
            phase_entropy_bits_scale: self.phase_entropy_bits_scale,
            credit_head_bits_q: self.credit_head_bits_q,
            credit_head_bits_scale: self.credit_head_bits_scale,
            wall_ms: self.wall_ms,
        }
    }

    /// Parse v2 wire JSON (shared fixture roundtrip with cartridge `wire_v2.rs`).
    pub fn from_v2_wire(w: &ObservedAtV2Wire) -> Self {
        let stamp_tier = match w.stamp_tier.as_str() {
            "UcrsTier2" => StampTier::UcrsTier2,
            "WallOnly" => StampTier::WallOnly,
            "Absent" => StampTier::Absent,
            _ => StampTier::Synthetic,
        };
        Self {
            stamp_tier,
            ucrs_seq: w.ucrs_seq,
            phase_entropy_bits_q: w.phase_entropy_bits_q,
            phase_entropy_bits_scale: w.phase_entropy_bits_scale,
            credit_head_bits_q: w.credit_head_bits_q,
            credit_head_bits_scale: w.credit_head_bits_scale,
            wall_ms: w.wall_ms,
        }
    }

    /// Wall-clock-only fallback when UCRS agent loop is unavailable.
    #[must_use]
    pub fn wall_only() -> Self {
        Self {
            stamp_tier: StampTier::WallOnly,
            ucrs_seq: None,
            phase_entropy_bits_q: None,
            phase_entropy_bits_scale: None,
            credit_head_bits_q: None,
            credit_head_bits_scale: None,
            wall_ms: Some(wall_epoch_ms()),
        }
    }

    /// Deterministic test / fixture stamp (isolated from production merge).
    #[must_use]
    pub fn synthetic(seq: u64, phase_entropy_bits: f64) -> Self {
        let q = (phase_entropy_bits * (WIRE_SCALE as f64)).round() as i64;
        Self {
            stamp_tier: StampTier::Synthetic,
            ucrs_seq: Some(seq),
            phase_entropy_bits_q: Some(q),
            phase_entropy_bits_scale: Some(WIRE_SCALE),
            credit_head_bits_q: Some(0),
            credit_head_bits_scale: Some(WIRE_SCALE),
            wall_ms: Some(wall_epoch_ms()),
        }
    }
}

/// Witness that binds a durable event to thermodynamic time.
#[derive(Debug)]
pub struct TemporalWitness {
    clock: LocalClock,
    ledger: CreditLedger,
    seq: u64,
    /// The instant of the last typed stamp, so a typed stamp never goes back in time.
    last_instant: Option<crate::stamp::UtcInstant>,
}

impl TemporalWitness {
    /// Fresh witness with default drift / temperature.
    #[must_use]
    pub fn new(peer_id: u64) -> Self {
        Self {
            clock: LocalClock::new(10.0, 300.0),
            ledger: CreditLedger::new(peer_id, 300.0),
            seq: 0,
            last_instant: None,
        }
    }

    /// Construct witness from agent configuration (total function on `AgentConfig`).
    #[must_use]
    pub fn from_agent(config: &AgentConfig) -> Self {
        Self {
            clock: LocalClock::new(config.drift_ppb, config.temperature_k),
            ledger: CreditLedger::new(config.peer_id, config.temperature_k),
            seq: 0,
            last_instant: None,
        }
    }

    /// The witness of a stated configuration ([`crate::stamp::TemporalConfig`]): no drift or temperature is defaulted,
    /// and the ledger's temperature is the lower end of the Policy interval (the end a lower bound uses).
    ///
    /// # Errors
    ///
    /// The configuration's typed refusal ([`crate::stamp::StampRefusal::Drift`] or `Temperature`).
    pub fn from_config(
        config: crate::stamp::TemporalConfig,
    ) -> Result<Self, crate::stamp::StampRefusal> {
        let c = config.checked()?;
        Ok(Self {
            clock: LocalClock::new(c.drift_ppb, c.temperature_lo_k),
            ledger: CreditLedger::new(c.peer_id, c.temperature_lo_k),
            seq: 0,
            last_instant: None,
        })
    }

    /// A typed stamp at the wall clock: [`Self::stamp_typed_at`] over the instant [`crate::stamp::wall_now`] reads, the
    /// one place the system clock is read.
    ///
    /// # Errors
    ///
    /// [`crate::stamp::StampRefusal::ClockUnreadable`] or the refusal of [`Self::stamp_typed_at`].
    pub fn stamp_typed(&mut self) -> Result<crate::stamp::Stamp, crate::stamp::StampRefusal> {
        self.stamp_typed_at(crate::stamp::wall_now()?)
    }

    /// A typed stamp ([`crate::stamp::Stamp::UcrsTier2`]) at the clock reading `now`: the next sequence number, the wall instant, the clock's phase
    /// entropy and the ledger's credit head (`None` while it holds no peer). Sequence numbers strictly increase and
    /// instants never decrease.
    ///
    /// # Errors
    ///
    /// [`crate::stamp::StampRefusal::ClockWentBack`] for a reading earlier than the last stamp (an equal reading is
    /// admitted), `SequenceExhausted` or `NonFinite`; a refused stamp leaves the witness unchanged.
    pub fn stamp_typed_at(
        &mut self,
        now: crate::stamp::UtcInstant,
    ) -> Result<crate::stamp::Stamp, crate::stamp::StampRefusal> {
        use crate::stamp::{Stamp, StampRefusal};
        if let Some(last) = self.last_instant {
            if now < last {
                return Err(StampRefusal::ClockWentBack { last, now });
            }
        }
        let seq = self
            .seq
            .checked_add(1)
            .ok_or(StampRefusal::SequenceExhausted)?;
        let mut clock = self.clock.clone();
        clock.update_uncertainty();
        let phase = clock.phase_entropy_bits();
        if !phase.is_finite() {
            return Err(StampRefusal::NonFinite {
                quantity: "phase entropy",
            });
        }
        let credit_head = self
            .ledger
            .peers
            .values()
            .map(|p| p.credit_bits)
            .reduce(f64::max);
        if credit_head.is_some_and(|c| !c.is_finite()) {
            return Err(StampRefusal::NonFinite {
                quantity: "credit head",
            });
        }
        let scale = WIRE_SCALE as f64;
        self.clock = clock;
        self.seq = seq;
        self.last_instant = Some(now);
        Ok(Stamp::UcrsTier2 {
            ucrs_seq: seq,
            observed_at_wall: now,
            phase_entropy_bits_q: (phase * scale).round() as i64,
            credit_head_bits_q: credit_head.map(|c| (c * scale).round() as i64),
            scale: WIRE_SCALE,
        })
    }

    /// Advance local clock uncertainty and emit a Tier-2 stamp.
    pub fn stamp(&mut self) -> UcrsObservedAt {
        self.clock.update_uncertainty();
        self.seq = self.seq.saturating_add(1);
        let phase = self.clock.phase_entropy_bits();
        let phase_q = (phase * (WIRE_SCALE as f64)).round() as i64;
        let credit_head = self
            .ledger
            .peers
            .values()
            .map(|p| p.credit_bits)
            .fold(0.0_f64, f64::max);
        let credit_q = (credit_head * (WIRE_SCALE as f64)).round() as i64;
        UcrsObservedAt {
            stamp_tier: StampTier::UcrsTier2,
            ucrs_seq: Some(self.seq),
            phase_entropy_bits_q: Some(phase_q),
            phase_entropy_bits_scale: Some(WIRE_SCALE),
            credit_head_bits_q: Some(credit_q),
            credit_head_bits_scale: Some(WIRE_SCALE),
            wall_ms: Some(wall_epoch_ms()),
        }
    }
}

#[must_use]
pub fn wall_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn stamp_monotonic_seq() {
        let mut w = TemporalWitness::new(1);
        let a = w.stamp();
        let b = w.stamp();
        let a_seq = a
            .ucrs_seq
            .expect("TemporalWitness first stamp must emit ucrs_seq (FP §6 Track T.1)");
        let b_seq = b
            .ucrs_seq
            .expect("TemporalWitness second stamp must emit ucrs_seq (FP §6 Track T.1)");
        assert!(b_seq > a_seq);
    }

    #[test]
    fn stamp_phase_nonzero_when_drift_forced() {
        let mut w = TemporalWitness::new(1);
        w.clock.phase_uncertainty_sec = 1e-6;
        w.clock.last_sync = std::time::Instant::now() - Duration::from_secs(100);
        let s = w.stamp();
        assert!(s.phase_entropy_bits_q.unwrap_or(0) > 0);
    }

    #[test]
    fn from_agent_stamps_tier2() {
        let config = AgentConfig::default();
        let mut w = TemporalWitness::from_agent(&config);
        let s = w.stamp();
        assert_eq!(s.stamp_tier, StampTier::UcrsTier2);
        assert_eq!(s.ucrs_seq, Some(1));
    }

    #[test]
    fn stamp_tier_wire_str_roundtrip() {
        assert_eq!(StampTier::WallOnly.as_wire_str(), "WallOnly");
        assert_eq!(StampTier::UcrsTier2.as_wire_str(), "UcrsTier2");
    }
}
