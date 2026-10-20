// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: MIT
//! Consumer contract: `umst_ucrs::ucrs_keep::LocalClock` (Wave 4 · CELL_UCRS_READY_U4_CLOCK).
//! Local oscillator morphisms reachable via `LocalClock::{new,update_uncertainty,phase_entropy_bits,
//! desync_energy_joules,record_sync,time_since_sync,predicted_error_at}` — **not** wire/p2p hot path.
//!
//! **Morphisms (egoff hot path):** `LocalClock` · phase entropy · desync energy · sync reset.
//!
//! **Lattice home:** `ucrs_keep::LocalClock` (keep — not `shared_types`; web/concrete must not import).
//!
//! **Reroute (G2):** `clock::LocalClock → ucrs_keep::LocalClock` re-export (preserved).
//! `wire::apply_inbound_clock_tick → LocalClock` (preserved · wire antichain — not mutated this wave).
//!
//! | Conjunct | Role in local oscillator |
//! |----------|--------------------------|
//! | **Drift model** | `drift_ppb` · linear phase uncertainty growth |
//! | **Phase entropy** | `phase_entropy_bits` — Shannon H over uncertainty interval |
//! | **Desync energy** | `desync_energy_joules` — Landauer floor D(clock, T) |
//! | **Sync reset** | `record_sync` — zero uncertainty · refresh timestamp |
//!
//! **Consumer fence (honest):**
//!
//! ```text
//! CONSUMER_CLOCK_IMPORTS_ONLY :=
//!   egoff · daemon (feature)  →  ucrs_keep::LocalClock · phase_entropy_bits · desync_energy_joules
//!   web · concrete · bench    ⊄  LocalClock (stamp-only — use shared_types observation stamps)
//!   all consumers             ⊄  apply_inbound_clock_tick (wire.rs — U1_WIRE antichain)
//! ```

use crate::landauer;
use std::time::{Duration, Instant};

/// A local clock with drift model.
#[derive(Debug, Clone)]
pub struct LocalClock {
    /// When this clock was last synced to a reference.
    pub last_sync: Instant,
    /// Estimated drift rate in parts-per-billion (ppb).
    /// Typical quartz: 1-50 ppb. Typical TCXO: 0.1-5 ppb.
    pub drift_ppb: f64,
    /// Accumulated phase uncertainty since last sync (seconds).
    pub phase_uncertainty_sec: f64,
    /// Temperature of the compute environment (Kelvin).
    pub temperature_k: f64,
}

impl LocalClock {
    /// Create a new clock, freshly synced.
    pub fn new(drift_ppb: f64, temperature_k: f64) -> Self {
        Self {
            last_sync: Instant::now(),
            drift_ppb,
            phase_uncertainty_sec: 0.0,
            temperature_k,
        }
    }

    /// Update phase uncertainty based on elapsed time since last sync.
    ///
    /// Uncertainty grows linearly with time: δt · drift_ppb · 1e-9
    pub fn update_uncertainty(&mut self) {
        let elapsed = self.last_sync.elapsed().as_secs_f64();
        self.phase_uncertainty_sec = elapsed * self.drift_ppb * 1e-9;
    }

    /// Phase uncertainty converted to bits of entropy.
    ///
    /// Uses the Shannon entropy of a uniform distribution over the
    /// uncertainty interval: H = log2(uncertainty / resolution).
    /// Resolution = 1 nanosecond (typical NTP precision).
    pub fn phase_entropy_bits(&self) -> f64 {
        let resolution_sec = 1e-9; // 1 ns resolution
        if self.phase_uncertainty_sec <= resolution_sec {
            return 0.0; // already at measurement resolution
        }
        (self.phase_uncertainty_sec / resolution_sec).log2()
    }

    /// Desync energy: minimum thermodynamic cost to know the true phase.
    ///
    /// D(clock, T) = k_B T ln(2) · H(phase)
    pub fn desync_energy_joules(&self) -> f64 {
        landauer::desync_energy(self.phase_entropy_bits(), self.temperature_k)
    }

    /// Record a sync event: reset uncertainty, update timestamp.
    pub fn record_sync(&mut self) {
        self.phase_uncertainty_sec = 0.0;
        self.last_sync = Instant::now();
    }

    /// Time since last sync.
    pub fn time_since_sync(&self) -> Duration {
        self.last_sync.elapsed()
    }

    /// Predicted phase error at a future time (seconds from now).
    pub fn predicted_error_at(&self, seconds_ahead: f64) -> f64 {
        let total_elapsed = self.last_sync.elapsed().as_secs_f64() + seconds_ahead;
        total_elapsed * self.drift_ppb * 1e-9
    }
}

// ---------------------------------------------------------------------------------------------
// Authenticated time: a reading chrony reports under NTS, refused when skewed or unsynchronised.
// ---------------------------------------------------------------------------------------------

/// Policy bounds on a clock reading. These are choices, counted apart from physics: the skew bound
/// is far above NTS accuracy and far below the day-scale ages that gates decide on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClockPolicy {
    /// Largest accepted absolute offset between the system clock and NTP time, in seconds.
    pub max_skew_secs: f64,
    /// Largest accepted root dispersion (the reading's own uncertainty), in seconds.
    pub max_root_dispersion_secs: f64,
}

/// The default clock policy: 5 s of skew, 1 s of root dispersion.
pub const DEFAULT_CLOCK_POLICY: ClockPolicy = ClockPolicy {
    max_skew_secs: 5.0,
    max_root_dispersion_secs: 1.0,
};

/// One reading of `chronyc -c tracking`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackingReading {
    pub stratum: u8,
    /// Offset of the system clock from NTP time, seconds (sign is not used: skew is |offset|).
    pub system_offset_secs: f64,
    pub root_dispersion_secs: f64,
    /// Leap status is anything but `Not synchronised`.
    pub synchronised: bool,
}

/// How a time source is authenticated (`chronyc -c authdata`, column `Mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMode {
    None,
    SymmetricKey,
    Nts,
}

/// One source of `chronyc -c authdata`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthSource {
    pub name: String,
    pub mode: AuthMode,
}

/// Why a clock reading is refused. A refusal is a value: no consumer receives a time from it.
#[derive(Debug, Clone, PartialEq)]
pub enum ClockRefusal {
    /// The chrony output did not parse; `what` names the part.
    Unparsable {
        what: &'static str,
    },
    /// A number in the reading is not finite.
    NonFinite,
    /// chrony reports no synchronisation.
    NotSynchronised,
    /// No source is authenticated with NTS.
    NoNtsSource,
    SkewAboveBound {
        skew_secs: f64,
        bound_secs: f64,
    },
    DispersionAboveBound {
        dispersion_secs: f64,
        bound_secs: f64,
    },
}

/// `chronyc -c tracking`: refid, name, stratum, reference time, system offset, last offset, rms
/// offset, frequency, residual frequency, skew, root delay, root dispersion, update interval, leap.
pub fn parse_tracking_csv(csv: &str) -> Result<TrackingReading, ClockRefusal> {
    let line = csv
        .lines()
        .find(|l| !l.trim().is_empty())
        .ok_or(ClockRefusal::Unparsable {
            what: "tracking: empty",
        })?;
    let f: Vec<&str> = line.split(',').map(str::trim).collect();
    if f.len() < 14 {
        return Err(ClockRefusal::Unparsable {
            what: "tracking: fewer than 14 fields",
        });
    }
    let stratum = f[2].parse::<u8>().map_err(|_| ClockRefusal::Unparsable {
        what: "tracking: stratum",
    })?;
    let num = |i: usize, what: &'static str| -> Result<f64, ClockRefusal> {
        let v = f[i]
            .parse::<f64>()
            .map_err(|_| ClockRefusal::Unparsable { what })?;
        if v.is_finite() {
            Ok(v)
        } else {
            Err(ClockRefusal::NonFinite)
        }
    };
    Ok(TrackingReading {
        stratum,
        system_offset_secs: num(4, "tracking: system offset")?,
        root_dispersion_secs: num(11, "tracking: root dispersion")?,
        synchronised: !f[13].eq_ignore_ascii_case("Not synchronised"),
    })
}

/// `chronyc -c authdata`: name, mode (`None`, `Key` or `NTS`), then key and cookie columns.
pub fn parse_authdata_csv(csv: &str) -> Result<Vec<AuthSource>, ClockRefusal> {
    let mut out = Vec::new();
    for line in csv.lines().filter(|l| !l.trim().is_empty()) {
        let f: Vec<&str> = line.split(',').map(str::trim).collect();
        if f.len() < 2 {
            return Err(ClockRefusal::Unparsable {
                what: "authdata: fewer than 2 fields",
            });
        }
        let mode = match f[1] {
            m if m.eq_ignore_ascii_case("NTS") => AuthMode::Nts,
            m if m.eq_ignore_ascii_case("Key") => AuthMode::SymmetricKey,
            m if m.eq_ignore_ascii_case("None") => AuthMode::None,
            _ => {
                return Err(ClockRefusal::Unparsable {
                    what: "authdata: mode",
                })
            }
        };
        out.push(AuthSource {
            name: f[0].to_string(),
            mode,
        });
    }
    Ok(out)
}

/// A time whose skew is within the policy bound under an NTS-authenticated, synchronised chrony.
/// It can be made only by [`authenticate_clock`]; a time-dependent decision takes one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AuthenticatedTime {
    unix_secs: i64,
    skew_secs: f64,
}

/// Admit the system clock reading `local_unix_secs` or refuse it.
pub fn authenticate_clock(
    local_unix_secs: i64,
    tracking: &TrackingReading,
    sources: &[AuthSource],
    policy: &ClockPolicy,
) -> Result<AuthenticatedTime, ClockRefusal> {
    if !tracking.system_offset_secs.is_finite() || !tracking.root_dispersion_secs.is_finite() {
        return Err(ClockRefusal::NonFinite);
    }
    if !tracking.synchronised {
        return Err(ClockRefusal::NotSynchronised);
    }
    if !sources.iter().any(|s| s.mode == AuthMode::Nts) {
        return Err(ClockRefusal::NoNtsSource);
    }
    let skew = tracking.system_offset_secs.abs();
    if skew > policy.max_skew_secs {
        return Err(ClockRefusal::SkewAboveBound {
            skew_secs: skew,
            bound_secs: policy.max_skew_secs,
        });
    }
    if tracking.root_dispersion_secs > policy.max_root_dispersion_secs {
        return Err(ClockRefusal::DispersionAboveBound {
            dispersion_secs: tracking.root_dispersion_secs,
            bound_secs: policy.max_root_dispersion_secs,
        });
    }
    Ok(AuthenticatedTime {
        unix_secs: local_unix_secs,
        skew_secs: skew,
    })
}

/// Why no reading exists at all: chrony could not be run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClockAbsent {
    ChronyUnavailable { detail: String },
}

/// The failure of [`check_clock`]: nothing to read, or a reading refused.
#[derive(Debug, Clone, PartialEq)]
pub enum ClockCheckError {
    Absent(ClockAbsent),
    Refused(ClockRefusal),
}

/// Run `chronyc -c tracking` and `chronyc -c authdata` (the effect at the edge) and return their output.
pub fn read_chrony(chronyc: &std::path::Path) -> Result<(String, String), ClockAbsent> {
    let run = |sub: &str| -> Result<String, ClockAbsent> {
        let out = std::process::Command::new(chronyc)
            .args(["-c", sub])
            .output()
            .map_err(|e| ClockAbsent::ChronyUnavailable {
                detail: e.to_string(),
            })?;
        if !out.status.success() {
            return Err(ClockAbsent::ChronyUnavailable {
                detail: String::from_utf8_lossy(&out.stderr).trim().to_string(),
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    };
    Ok((run("tracking")?, run("authdata")?))
}

/// Read chrony and admit the system clock `local_unix_secs` or refuse it.
pub fn check_clock(
    chronyc: &std::path::Path,
    local_unix_secs: i64,
    policy: &ClockPolicy,
) -> Result<AuthenticatedTime, ClockCheckError> {
    let (tracking, authdata) = read_chrony(chronyc).map_err(ClockCheckError::Absent)?;
    let t = parse_tracking_csv(&tracking).map_err(ClockCheckError::Refused)?;
    let s = parse_authdata_csv(&authdata).map_err(ClockCheckError::Refused)?;
    authenticate_clock(local_unix_secs, &t, &s, policy).map_err(ClockCheckError::Refused)
}

/// Which time-dependent gates to run on an admitted time: (observed, max age) and (issued, rotate after).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TimeGateRequest {
    pub age: Option<(i64, i64)>,
    pub rotation: Option<(i64, i64)>,
}

/// The outcome of the requested gates on an admitted time.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeGateReport {
    pub unix_secs: i64,
    pub skew_secs: f64,
    pub age: Option<Result<i64, StampRefusal>>,
    pub rotation: Option<Result<bool, StampRefusal>>,
}

impl TimeGateReport {
    /// Whether any requested gate refused.
    #[must_use]
    pub fn refused(&self) -> bool {
        matches!(self.age, Some(Err(_))) || matches!(self.rotation, Some(Err(_)))
    }

    /// The report as one JSON object.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut s = format!(
            "{{\"authenticated\":true,\"unix_secs\":{},\"skew_secs\":{}",
            self.unix_secs, self.skew_secs
        );
        match &self.age {
            Some(Ok(a)) => s.push_str(&format!(",\"age_gate\":\"fresh\",\"age_secs\":{a}")),
            Some(Err(e)) => s.push_str(&format!(
                ",\"age_gate\":\"refused\",\"age_refusal\":\"{e:?}\""
            )),
            None => {}
        }
        match &self.rotation {
            Some(Ok(due)) => s.push_str(&format!(",\"rotation_due\":{due}")),
            Some(Err(e)) => s.push_str(&format!(
                ",\"rotation\":\"refused\",\"rotation_refusal\":\"{e:?}\""
            )),
            None => {}
        }
        s.push('}');
        s
    }
}

/// Run the requested age gate and key rotation on an admitted time.
#[must_use]
pub fn run_time_gates(at: &AuthenticatedTime, req: &TimeGateRequest) -> TimeGateReport {
    TimeGateReport {
        unix_secs: at.unix_secs(),
        skew_secs: at.skew_secs(),
        age: req
            .age
            .map(|(observed, max_age)| at.fresh_within(observed, max_age)),
        rotation: req
            .rotation
            .map(|(issued, after)| at.rotation_due(issued, after)),
    }
}

/// A stable name for a refusal, for machine output.
#[must_use]
pub fn refusal_kind(r: &ClockRefusal) -> &'static str {
    match r {
        ClockRefusal::Unparsable { .. } => "unparsable",
        ClockRefusal::NonFinite => "non_finite",
        ClockRefusal::NotSynchronised => "not_synchronised",
        ClockRefusal::NoNtsSource => "no_nts_source",
        ClockRefusal::SkewAboveBound { .. } => "skew_above_bound",
        ClockRefusal::DispersionAboveBound { .. } => "dispersion_above_bound",
    }
}

/// A stamp refused against an authenticated time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StampRefusal {
    /// The stamp lies after now: it was made by a clock ahead of this one.
    InFuture {
        ahead_secs: i64,
    },
    TooOld {
        age_secs: i64,
        max_age_secs: i64,
    },
}

impl AuthenticatedTime {
    #[must_use]
    pub const fn unix_secs(&self) -> i64 {
        self.unix_secs
    }

    /// The skew that was admitted, seconds.
    #[must_use]
    pub const fn skew_secs(&self) -> f64 {
        self.skew_secs
    }

    /// Age gate: a stamp is accepted when it is not in the future and not older than `max_age_secs`.
    pub fn fresh_within(
        &self,
        observed_unix_secs: i64,
        max_age_secs: i64,
    ) -> Result<i64, StampRefusal> {
        let age = self.unix_secs.saturating_sub(observed_unix_secs);
        if age < 0 {
            return Err(StampRefusal::InFuture { ahead_secs: -age });
        }
        if age > max_age_secs {
            return Err(StampRefusal::TooOld {
                age_secs: age,
                max_age_secs,
            });
        }
        Ok(age)
    }

    /// Key rotation: whether a key issued at `issued_unix_secs` is due after `rotate_after_secs`.
    pub fn rotation_due(
        &self,
        issued_unix_secs: i64,
        rotate_after_secs: i64,
    ) -> Result<bool, StampRefusal> {
        let age = self.unix_secs.saturating_sub(issued_unix_secs);
        if age < 0 {
            return Err(StampRefusal::InFuture { ahead_secs: -age });
        }
        Ok(age >= rotate_after_secs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_clock_zero_entropy() {
        let clock = LocalClock::new(10.0, 300.0);
        assert_eq!(clock.phase_entropy_bits(), 0.0);
        assert_eq!(clock.desync_energy_joules(), 0.0);
    }

    #[test]
    fn drift_accumulates_entropy() {
        let mut clock = LocalClock::new(10.0, 300.0);
        // Simulate 1 second of drift at 10 ppb = 10 ns uncertainty
        clock.phase_uncertainty_sec = 10e-9; // 10 ns
        let bits = clock.phase_entropy_bits();
        // log2(10ns / 1ns) = log2(10) ≈ 3.32 bits
        assert!((bits - 3.32).abs() < 0.1, "Expected ~3.32 bits, got {bits}");
    }

    #[test]
    fn desync_energy_scales_with_temperature() {
        let mut clock_300 = LocalClock::new(10.0, 300.0);
        let mut clock_600 = LocalClock::new(10.0, 600.0);
        clock_300.phase_uncertainty_sec = 100e-9;
        clock_600.phase_uncertainty_sec = 100e-9;

        let e300 = clock_300.desync_energy_joules();
        let e600 = clock_600.desync_energy_joules();

        assert!(
            (e600 / e300 - 2.0).abs() < 0.01,
            "Desync energy should scale linearly with T"
        );
    }

    #[test]
    fn sync_resets_uncertainty() {
        let mut clock = LocalClock::new(10.0, 300.0);
        clock.phase_uncertainty_sec = 100e-9;
        assert!(clock.phase_entropy_bits() > 0.0);

        clock.record_sync();
        assert_eq!(clock.phase_uncertainty_sec, 0.0);
        assert_eq!(clock.phase_entropy_bits(), 0.0);
    }

    #[test]
    fn predicted_error_scales_with_drift() {
        let clock = LocalClock::new(20.0, 300.0);
        let near = clock.predicted_error_at(1.0);
        let far = clock.predicted_error_at(100.0);
        assert!(far > near, "predicted phase error must grow with horizon");
        assert!(near >= 0.0);
    }
}
