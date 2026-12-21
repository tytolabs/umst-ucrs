// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! First Frugal Foundation Unit: the UCRS Clock Unit (`FFU-1-CLOCK-UNIT`, `UMST_FFU.md §3.6`).
//!
//! Composes the existing UCRS spine primitives into one self-contained local-intelligence unit:
//! - **Observe (`senseNow`):** paid, stamped clock observation with outward-rounded Landauer-floor,
//!   budget, and product-joint refusal.
//! - **Predict (`simulate`):** `LocalClock::predicted_error_at` as a registered physical drift law.
//! - **Select (`select_by candEnergy`):** outward-rounded minimum-energy selection over validated,
//!   evidence-tagged candidates (`{SyncWithPeer, Hold}`), requiring strict free-energy descent
//!   (`unit_step_descends`).
//! - **Update (`Origin ∧ CoreAdmissible`):** `gated_sync` + `LocalClock::record_sync`, refusing any
//!   unoriginated, zero-bit, or under-paid candidate (`NotLicensed` / `InadmissibleSync`).
//! - **Bidirectional evidence return (`empty_return_inadmissible`):** every consumed spine receives
//!   stamped [`ClockEvidence`] records; a missing return path makes the unit inadmissible.

use sha3::{Digest, Sha3_256};

use crate::clock::LocalClock;
use crate::credit::CreditLedger;
use crate::gate::{gate_check, gated_sync, ClockThermState, GateVerdict};
use crate::landauer;
use crate::observation::{TemporalWitness, UcrsObservedAt};

/// Formal theorem anchor: selected unit step strictly lowers global free energy.
pub const FFU_STEP_DESCENDS_ANCHOR: &str = "UMST.FFU.unit_step_descends";

/// Formal theorem anchor: missing evidence return for any consumed spine is inadmissible.
pub const FFU_EMPTY_RETURN_ANCHOR: &str = "UMST.FFU.empty_return_inadmissible";

/// Formal theorem anchor: a unit with an empty prior registry remains offline-complete.
pub const FFU_OFFLINE_COMPLETE_ANCHOR: &str = "UMST.FFU.ffu_offline_complete";

/// Formal theorem anchor: selection over foundation-model + physics + baseline is no worse than any member.
pub const FFU_FM_NO_WORSE_ANCHOR: &str = "UMST.FFU.fm_selected_no_worse";

/// Formal theorem anchor: a unit consuming the forecast spine returns non-empty evidence to it.
pub const FFU_FM_EVIDENCE_RETURN_ANCHOR: &str = "UMST.FFU.fm_evidence_return";

/// Formal theorem anchor: dispatch requires registered Origin and CoreAdmissible transition.
pub const FFU_ORIGIN_DISPATCH_ANCHOR: &str = "UMST.licensedToDispatch";

/// IEEE-754 upward step for finite non-negative `f64` (MSRV 1.75 compatible).
#[inline]
fn next_up_nonneg(x: f64) -> f64 {
    if !x.is_finite() || x == f64::MAX {
        return f64::INFINITY;
    }
    if x == 0.0 {
        f64::from_bits(1)
    } else {
        f64::from_bits(x.to_bits() + 1)
    }
}

/// Outward-rounded sum of two non-negative finite `f64` values (sound upper bound over ℝ).
#[inline]
fn add_up(a: f64, b: f64) -> f64 {
    if a == 0.0 {
        b
    } else if b == 0.0 {
        a
    } else {
        next_up_nonneg(a + b)
    }
}

/// Outward-rounded Landauer floor `k_B T ln 2 · bits` (sound upper bound so IEEE-754 underflow
/// or round-down never admits a sub-Landauer energy spend).
#[inline]
fn outward_landauer_cost(bits: f64, temperature_k: f64) -> f64 {
    if bits > 0.0 {
        next_up_nonneg(landauer::landauer_cost(bits, temperature_k))
    } else {
        0.0
    }
}

/// Infrastructure spines a Frugal Foundation Unit may consume (`UMST_FFU.md §4.2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpineId {
    /// Four-language formal laws (`umst-formal`).
    Formal,
    /// Chronology and sync economics (`umst-ucrs`).
    Ucrs,
    /// History admission and supervision (`umst-urge`).
    Urge,
    /// Typed resource flows (`umst-arcs`).
    Arcs,
    /// Admitted external observations (`umst-web`).
    Web,
    /// Meaning shapes (`umst-semantics`).
    Semantics,
    /// Chemistry and constitutive models (`umst-chem`).
    Chem,
    /// Cold-wire runtime telemetry (`umst-manifold`).
    Runtime,
    /// Hardware energy counters (`umst-hal`).
    Hal,
    /// Reflexive governance (`umst-meta`).
    Meta,
    /// Exact selection (`umst-algebra::select_by`).
    Selector,
    /// Paid forecasting / foundation-model priors.
    Forecast,
}

/// The three registered genesis constructors (`UMST.Origin`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OriginKind {
    /// Registered sensor reader at horizon `τ = 0`.
    SenseNow,
    /// Registered physical evolution law from a grounded initial state.
    Simulate,
    /// Registered prior density (optional; unit is offline-complete without priors).
    Prior,
}

/// Stamped evidence record returned by a unit to a consumed spine (`UMST_FFU.md §4.2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockEvidence {
    /// Target spine receiving this evidence.
    pub spine: SpineId,
    /// SHA3-256 digest of the evidence payload.
    pub payload_digest: [u8; 32],
    /// UCRS causal stamp recorded at production time.
    pub observed_at: UcrsObservedAt,
    /// Human-readable command or transition label that produced the evidence.
    pub command: String,
    /// Origin constitution wire bit (`WIRE-HAD-ORIGIN`, `UMST.Origin`).
    pub had_origin: bool,
    /// Optional 32-byte digest of the `EnvContext` that registered the origin.
    pub origin_ctx_digest: Option<[u8; 32]>,
}

/// Cold-wire origin projection read by `FFU-2-EVIDENCE-RETURN` (`WIRE-HAD-ORIGIN`).
///
/// Mirrors `TransitionEvidenceWire::{had_origin, origin_ctx_digest}` without introducing a
/// private `umst-foundations` dependency into public-ladder `umst-ucrs` (W-63).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockOriginWireRef {
    /// Whether the upstream transition carried a registered origin (`None` = absent on wire).
    pub had_origin: Option<bool>,
    /// Optional 32-byte digest of the `EnvContext` that registered the origin.
    pub origin_ctx_digest: Option<[u8; 32]>,
}

impl ClockOriginWireRef {
    /// Positive witness of a registered origin under `ctx_digest`.
    #[must_use]
    pub const fn registered(ctx_digest: [u8; 32]) -> Self {
        Self {
            had_origin: Some(true),
            origin_ctx_digest: Some(ctx_digest),
        }
    }

    /// Explicit witness that no registered origin was present (never licensed).
    #[must_use]
    pub const fn unoriginated() -> Self {
        Self {
            had_origin: Some(false),
            origin_ctx_digest: None,
        }
    }

    /// Explicit typed absence on wires predating `WIRE-HAD-ORIGIN`.
    #[must_use]
    pub const fn absent() -> Self {
        Self {
            had_origin: None,
            origin_ctx_digest: None,
        }
    }

    /// Whether the cold-wire origin fields license evidence dispatch (`had_origin == Some(true)`
    /// with a non-absent `EnvContext` digest).
    #[must_use]
    pub const fn is_licensed_origin(self) -> bool {
        matches!(
            (self.had_origin, self.origin_ctx_digest),
            (Some(true), Some(_))
        )
    }
}

/// Monomorphized sink for bidirectional evidence return to a consumed spine (`UMST_FFU.md §3.5`).
pub trait SpineEvidenceWriter {
    /// Target spine served by this writer.
    fn spine(&self) -> SpineId;

    /// Append one stamped [`ClockEvidence`] row to the target spine.
    ///
    /// # Errors
    /// Returns [`ClockUnitRefusal::EmptyEvidenceReturn`] if the row targets a different spine.
    fn write_evidence(&mut self, row: &ClockEvidence) -> Result<(), ClockUnitRefusal>;
}

/// Zero-allocation-overhead in-memory spine writer for `Ucrs`, `Urge`, and `Forecast` evidence rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineEvidenceLog {
    spine: SpineId,
    rows: Vec<ClockEvidence>,
}

impl SpineEvidenceLog {
    /// Construct an empty evidence log bound to `spine`.
    #[must_use]
    pub fn new(spine: SpineId) -> Self {
        Self {
            spine,
            rows: Vec::new(),
        }
    }

    /// Returned evidence rows recorded for this spine.
    #[must_use]
    pub fn rows(&self) -> &[ClockEvidence] {
        &self.rows
    }

    /// Whether no evidence rows have been written yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

impl SpineEvidenceWriter for SpineEvidenceLog {
    fn spine(&self) -> SpineId {
        self.spine
    }

    fn write_evidence(&mut self, row: &ClockEvidence) -> Result<(), ClockUnitRefusal> {
        if row.spine != self.spine {
            return Err(ClockUnitRefusal::EmptyEvidenceReturn(self.spine));
        }
        self.rows.push(row.clone());
        Ok(())
    }
}

/// Typed refusals of frugal observation (`UMST_FFU.md §4.2`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClockObservationRefusal {
    /// Expected mutual information is zero or negative (product joint); costs heat for no information.
    ProductJoint,
    /// No energy counter reading was supplied.
    Unmetered,
    /// Counter energy was below the outward-rounded Landauer floor `k_B T ln 2 · expected_mi_bits`.
    BelowFloor {
        /// Outward-rounded Landauer floor in joules.
        floor_j: f64,
        /// Counter energy in joules.
        counter_j: f64,
    },
    /// Observation energy cost exceeded the unit's remaining energy budget.
    ExceedsBudget {
        /// Counter energy cost in joules.
        cost_j: f64,
        /// Available energy budget in joules.
        budget_j: f64,
    },
    /// Reader identifier was empty or unregistered.
    Unregistered,
    /// A numeric input was NaN or infinite.
    NonFinite,
}

/// Typed refusals of the Clock FFU (`UMST_FFU.md §4.2`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClockUnitRefusal {
    /// Observation phase refused.
    Observation(ClockObservationRefusal),
    /// Candidate list was empty.
    NoCandidates,
    /// No validated evidence-tagged candidate strictly lowered free energy.
    NoStrictImprovement,
    /// Sync transition failed `gated_sync`, zero-bit guard, or Landauer floor validation.
    InadmissibleSync,
    /// Forecast lacked a registered origin (`Origin ∧ CoreAdmissible` failed).
    NotLicensed,
    /// A consumed spine has no returned evidence (`UMST.FFU.empty_return_inadmissible`).
    EmptyEvidenceReturn(SpineId),
    /// A numeric input was NaN, infinite, or outside its physical domain.
    InvalidParameter,
}

/// Action proposed by a clock candidate (`{sync with peer p, hold}`).
#[derive(Debug, Clone, PartialEq)]
pub enum ClockAction {
    /// Synchronise clock with a peer, resolving `bits_to_resolve > 0` bits of phase uncertainty.
    SyncWithPeer {
        /// Identifier of the reference peer.
        peer_id: String,
        /// Strictly positive phase-uncertainty bits resolved by the sync.
        bits_to_resolve: f64,
    },
    /// Hold local clock without syncing.
    Hold,
}

/// Candidate move ranked by `select_by candEnergy` (`UMST.Excitement.Cand`).
#[derive(Debug, Clone, PartialEq)]
pub struct ClockCandidate {
    /// Deterministic tie-breaking identifier.
    pub id: u64,
    /// Proposed clock action.
    pub action: ClockAction,
    /// Registered origin of the candidate (`None` is refused dispatch as `NotLicensed`).
    pub origin: Option<OriginKind>,
    /// Target desync free energy after the candidate transition (joules, `>= 0`).
    pub target_desync_j: f64,
    /// Evaluating device rail cost (joules, Landauer-floored, `>= 0`).
    pub device_cost_j: f64,
    /// Gated body rail cost (joules, `>= 0`).
    pub body_cost_j: f64,
    /// Whether the candidate carries grounded evidence tags.
    pub evidence_tagged: bool,
}

impl ClockCandidate {
    /// Outward-rounded upper bound on global candidate energy
    /// `jointFreeEnergy(tgt) + DualLedger.total(ledger)`.
    #[inline]
    #[must_use]
    pub fn cand_energy(&self) -> f64 {
        add_up(
            add_up(self.target_desync_j, self.device_cost_j),
            self.body_cost_j,
        )
    }

    /// Validate that all energy rails are finite, non-negative, and respect the Landauer floor.
    fn is_physically_valid(&self, temperature_k: f64) -> bool {
        if !self.target_desync_j.is_finite()
            || self.target_desync_j < 0.0
            || !self.device_cost_j.is_finite()
            || self.device_cost_j < 0.0
            || !self.body_cost_j.is_finite()
            || self.body_cost_j < 0.0
        {
            return false;
        }
        match &self.action {
            ClockAction::SyncWithPeer {
                bits_to_resolve, ..
            } => {
                bits_to_resolve.is_finite()
                    && *bits_to_resolve > 0.0
                    && self.device_cost_j >= outward_landauer_cost(*bits_to_resolve, temperature_k)
            }
            ClockAction::Hold => true,
        }
    }
}

/// Receipt emitted by an admitted [`ClockUnit::clock_step`].
#[derive(Debug, Clone, PartialEq)]
pub struct ClockStepReceipt {
    /// Identifier of the selected candidate.
    pub chosen_id: u64,
    /// Positive witness that the candidate carried a registered origin (`WIRE-HAD-ORIGIN`).
    pub had_origin: bool,
    /// Unit free energy before the step (joules).
    pub before_free_energy_j: f64,
    /// Selected candidate's outward-rounded global energy (strictly `< before_free_energy_j`).
    pub after_cand_energy_j: f64,
    /// Device-rail compute cost paid (joules).
    pub device_cost_j: f64,
    /// Body-rail dissipation paid (joules).
    pub body_cost_j: f64,
    /// UCRS causal stamp of the transition.
    pub observed_at: UcrsObservedAt,
}

/// The first Frugal Foundation Unit composed over `umst-ucrs`.
#[derive(Debug)]
pub struct ClockUnit {
    /// Local oscillator drift model (`simulate` law).
    pub clock: LocalClock,
    /// Thermodynamic sync-economics state (`gated_sync`).
    pub therm: ClockThermState,
    /// Causal stamp generator.
    pub witness: TemporalWitness,
    /// Peer sync credit ledger.
    pub credit_ledger: CreditLedger,
    /// Spines consumed by this unit; every one must receive non-empty evidence.
    pub consumed_spines: Vec<SpineId>,
    /// Evidence records returned to consumed spines.
    pub returned_evidence: Vec<ClockEvidence>,
    /// Optional registered prior ids (empty = offline-complete, `ffu_offline_complete`).
    pub registered_priors: Vec<String>,
}

impl ClockUnit {
    /// Construct a new offline-complete clock unit (`registered_priors` empty),
    /// refusing non-finite or out-of-domain parameters without clamping.
    ///
    /// # Errors
    /// Returns [`ClockUnitRefusal::InvalidParameter`] when `drift_ppb < 0`, `temperature_k <= 0`,
    /// `budget_j < 0`, `initial_desync_bits < 0`, or any input is non-finite.
    pub fn new(
        peer_id: u64,
        drift_ppb: f64,
        temperature_k: f64,
        budget_j: f64,
        initial_desync_bits: f64,
    ) -> Result<Self, ClockUnitRefusal> {
        if !drift_ppb.is_finite()
            || drift_ppb < 0.0
            || !temperature_k.is_finite()
            || temperature_k <= 0.0
            || !budget_j.is_finite()
            || budget_j < 0.0
            || !initial_desync_bits.is_finite()
            || initial_desync_bits < 0.0
        {
            return Err(ClockUnitRefusal::InvalidParameter);
        }
        let clock = LocalClock::new(drift_ppb, temperature_k);
        let therm = ClockThermState {
            desync_energy_j: landauer::desync_energy(initial_desync_bits, temperature_k),
            budget_j,
            temperature_k,
            total_sync_cost_j: 0.0,
        };
        Ok(Self {
            clock,
            therm,
            witness: TemporalWitness::new(peer_id),
            credit_ledger: CreditLedger::new(peer_id, temperature_k),
            consumed_spines: vec![SpineId::Formal, SpineId::Ucrs, SpineId::Selector],
            returned_evidence: Vec::new(),
            registered_priors: Vec::new(),
        })
    }

    /// Frugal observation (`senseNow`): refuses product joints (`expected_mi_bits <= 0`),
    /// unregistered readers, missing counters, sub-Landauer energy, and over-budget observations.
    ///
    /// # Errors
    /// Returns [`ClockUnitRefusal::Observation`] when any observation guard fails.
    pub fn observe(
        &mut self,
        reader_id: &str,
        metered_device_j: Option<f64>,
        expected_mi_bits: f64,
    ) -> Result<ClockEvidence, ClockUnitRefusal> {
        if reader_id.is_empty() {
            return Err(ClockUnitRefusal::Observation(
                ClockObservationRefusal::Unregistered,
            ));
        }
        let counter_j = metered_device_j.ok_or(ClockUnitRefusal::Observation(
            ClockObservationRefusal::Unmetered,
        ))?;
        if !counter_j.is_finite() || !expected_mi_bits.is_finite() {
            return Err(ClockUnitRefusal::Observation(
                ClockObservationRefusal::NonFinite,
            ));
        }
        if expected_mi_bits <= 0.0 {
            return Err(ClockUnitRefusal::Observation(
                ClockObservationRefusal::ProductJoint,
            ));
        }
        let floor_j = outward_landauer_cost(expected_mi_bits, self.therm.temperature_k);
        if counter_j < floor_j {
            return Err(ClockUnitRefusal::Observation(
                ClockObservationRefusal::BelowFloor { floor_j, counter_j },
            ));
        }
        if counter_j > self.therm.budget_j {
            return Err(ClockUnitRefusal::Observation(
                ClockObservationRefusal::ExceedsBudget {
                    cost_j: counter_j,
                    budget_j: self.therm.budget_j,
                },
            ));
        }
        let stamp = self.witness.stamp();
        let digest = sha3_digest(&format!(
            "senseNow:{reader_id}:{expected_mi_bits:.6e}:{counter_j:.6e}:{:?}",
            stamp.ucrs_seq
        ));
        let ev = ClockEvidence {
            spine: SpineId::Ucrs,
            payload_digest: digest,
            observed_at: stamp,
            command: format!("observe:{reader_id}"),
            had_origin: true,
            origin_ctx_digest: Some(digest),
        };
        self.returned_evidence.push(ev.clone());
        Ok(ev)
    }

    /// Registered physical drift prediction (`simulate` via `LocalClock::predicted_error_at`).
    ///
    /// # Errors
    /// Returns [`ClockUnitRefusal::InvalidParameter`] if `seconds_ahead` is non-finite or negative.
    pub fn predict_error_at(&self, seconds_ahead: f64) -> Result<f64, ClockUnitRefusal> {
        if !seconds_ahead.is_finite() || seconds_ahead < 0.0 {
            return Err(ClockUnitRefusal::InvalidParameter);
        }
        Ok(self.clock.predicted_error_at(seconds_ahead))
    }

    /// Propose `{SyncWithPeer, Hold}` candidates with outward-rounded Landauer device costs.
    ///
    /// # Errors
    /// Returns [`ClockUnitRefusal::InvalidParameter`] if `bits_to_resolve` is non-finite or `<= 0`.
    pub fn propose_candidates(
        &self,
        peer_id: &str,
        bits_to_resolve: f64,
    ) -> Result<Vec<ClockCandidate>, ClockUnitRefusal> {
        if !bits_to_resolve.is_finite() || bits_to_resolve <= 0.0 {
            return Err(ClockUnitRefusal::InvalidParameter);
        }
        let mut cands = Vec::with_capacity(2);
        let sync_cost = outward_landauer_cost(bits_to_resolve, self.therm.temperature_k);
        if sync_cost <= self.therm.budget_j
            && gate_check(&self.therm, bits_to_resolve) == GateVerdict::Admit
        {
            cands.push(ClockCandidate {
                id: 1,
                action: ClockAction::SyncWithPeer {
                    peer_id: peer_id.to_string(),
                    bits_to_resolve,
                },
                origin: Some(OriginKind::Simulate),
                target_desync_j: 0.0,
                device_cost_j: sync_cost,
                body_cost_j: 0.0,
                evidence_tagged: true,
            });
        }
        cands.push(ClockCandidate {
            id: 2,
            action: ClockAction::Hold,
            origin: Some(OriginKind::Simulate),
            target_desync_j: self.therm.desync_energy_j,
            device_cost_j: 0.0,
            body_cost_j: 0.0,
            evidence_tagged: true,
        });
        Ok(cands)
    }

    /// Select the validated evidence-tagged candidate of minimum outward-rounded `cand_energy`
    /// (ties by `id`) that strictly lowers `self.therm.desync_energy_j` (`UMST.FFU.unit_step_descends`).
    ///
    /// # Errors
    /// Returns [`ClockUnitRefusal::NoCandidates`] if `cands` is empty, or
    /// [`ClockUnitRefusal::NoStrictImprovement`] if no valid evidence-tagged candidate strictly descends.
    pub fn select_by_cand_energy<'a>(
        &self,
        cands: &'a [ClockCandidate],
    ) -> Result<&'a ClockCandidate, ClockUnitRefusal> {
        if cands.is_empty() {
            return Err(ClockUnitRefusal::NoCandidates);
        }
        let mut best: Option<&'a ClockCandidate> = None;
        for c in cands {
            if !c.evidence_tagged
                || !c.is_physically_valid(self.therm.temperature_k)
                || !c.cand_energy().is_finite()
            {
                continue;
            }
            best = match best {
                None => Some(c),
                Some(b) => {
                    let fc = c.cand_energy();
                    let fb = b.cand_energy();
                    if fc < fb || (fc == fb && c.id < b.id) {
                        Some(c)
                    } else {
                        Some(b)
                    }
                }
            };
        }
        let chosen = best.ok_or(ClockUnitRefusal::NoStrictImprovement)?;
        if chosen.cand_energy() < self.therm.desync_energy_j {
            Ok(chosen)
        } else {
            Err(ClockUnitRefusal::NoStrictImprovement)
        }
    }

    /// Execute one licensed, admissible clock step (`Origin ∧ CoreAdmissible`) and return
    /// bidirectional evidence to every consumed spine.
    ///
    /// # Errors
    /// Returns [`ClockUnitRefusal::NotLicensed`] when `chosen.origin` is `None`,
    /// [`ClockUnitRefusal::InadmissibleSync`] when candidate validation or `gated_sync` fails, or
    /// [`ClockUnitRefusal::NoStrictImprovement`] when `chosen.cand_energy() >= desync_energy_j`.
    pub fn clock_step(
        &mut self,
        chosen: &ClockCandidate,
    ) -> Result<ClockStepReceipt, ClockUnitRefusal> {
        if chosen.origin.is_none() {
            return Err(ClockUnitRefusal::NotLicensed);
        }
        if !chosen.is_physically_valid(self.therm.temperature_k) {
            return Err(ClockUnitRefusal::InadmissibleSync);
        }
        let before_f = self.therm.desync_energy_j;
        let after_cand_f = chosen.cand_energy();
        if !after_cand_f.is_finite() || after_cand_f >= before_f {
            return Err(ClockUnitRefusal::NoStrictImprovement);
        }
        match &chosen.action {
            ClockAction::SyncWithPeer {
                peer_id: _,
                bits_to_resolve,
            } => {
                let next_therm = gated_sync(&self.therm, *bits_to_resolve)
                    .ok_or(ClockUnitRefusal::InadmissibleSync)?;
                self.therm = next_therm;
                self.clock.record_sync();
            }
            ClockAction::Hold => {
                return Err(ClockUnitRefusal::NoStrictImprovement);
            }
        }
        let stamp = self.witness.stamp();
        for &spine in &self.consumed_spines {
            let digest = sha3_digest(&format!(
                "clock_step:{:?}:{}:{before_f:.6e}:{after_cand_f:.6e}:{:?}",
                spine, chosen.id, stamp.ucrs_seq
            ));
            self.returned_evidence.push(ClockEvidence {
                spine,
                payload_digest: digest,
                observed_at: stamp.clone(),
                command: format!("clock_step:cand_{}", chosen.id),
                had_origin: true,
                origin_ctx_digest: Some(digest),
            });
        }
        Ok(ClockStepReceipt {
            chosen_id: chosen.id,
            had_origin: true,
            before_free_energy_j: before_f,
            after_cand_energy_j: after_cand_f,
            device_cost_j: chosen.device_cost_j,
            body_cost_j: chosen.body_cost_j,
            observed_at: stamp,
        })
    }

    /// Register an additional consumed spine (idempotent); every consumed spine must receive
    /// non-empty evidence on each step (`UMST.FFU.empty_return_inadmissible`).
    pub fn consume_spine(&mut self, spine: SpineId) {
        if !self.consumed_spines.contains(&spine) {
            self.consumed_spines.push(spine);
        }
    }

    /// Execute one licensed clock step and return origin-stamped [`ClockEvidence`] rows to the
    /// UCRS, Urge, and forecasting-scorer writers (`FFU-2-EVIDENCE-RETURN`, `UMST_FFU.md §3.5`).
    ///
    /// Refuses **before mutating unit state** when `wire_origin` is unlicensed (`NotLicensed`) or
    /// when any consumed spine among `Ucrs`, `Urge`, or `Forecast` lacks an active writer
    /// (`EmptyEvidenceReturn(spine)`).
    ///
    /// # Errors
    /// Returns [`ClockUnitRefusal::NotLicensed`], [`ClockUnitRefusal::EmptyEvidenceReturn`],
    /// [`ClockUnitRefusal::InadmissibleSync`], or [`ClockUnitRefusal::NoStrictImprovement`].
    pub fn clock_step_with_evidence_return<WU, WG, WF>(
        &mut self,
        chosen: &ClockCandidate,
        wire_origin: ClockOriginWireRef,
        mut ucrs_writer: Option<&mut WU>,
        mut urge_writer: Option<&mut WG>,
        mut forecast_writer: Option<&mut WF>,
    ) -> Result<ClockStepReceipt, ClockUnitRefusal>
    where
        WU: SpineEvidenceWriter,
        WG: SpineEvidenceWriter,
        WF: SpineEvidenceWriter,
    {
        if !wire_origin.is_licensed_origin() {
            return Err(ClockUnitRefusal::NotLicensed);
        }
        for &spine in &self.consumed_spines {
            let writer_present = match spine {
                SpineId::Ucrs => ucrs_writer
                    .as_deref()
                    .is_some_and(|w| w.spine() == SpineId::Ucrs),
                SpineId::Urge => urge_writer
                    .as_deref()
                    .is_some_and(|w| w.spine() == SpineId::Urge),
                SpineId::Forecast => forecast_writer
                    .as_deref()
                    .is_some_and(|w| w.spine() == SpineId::Forecast),
                _ => true,
            };
            if !writer_present {
                return Err(ClockUnitRefusal::EmptyEvidenceReturn(spine));
            }
        }
        let receipt = self.clock_step(chosen)?;
        for &spine in &self.consumed_spines {
            let digest = sha3_digest(&format!(
                "evidence_return:{:?}:{}:{:.6e}:{:.6e}:{:?}",
                spine,
                receipt.chosen_id,
                receipt.before_free_energy_j,
                receipt.after_cand_energy_j,
                receipt.observed_at.ucrs_seq
            ));
            let row = ClockEvidence {
                spine,
                payload_digest: digest,
                observed_at: receipt.observed_at.clone(),
                command: format!("evidence_return:cand_{}", receipt.chosen_id),
                had_origin: true,
                origin_ctx_digest: wire_origin.origin_ctx_digest,
            };
            match spine {
                SpineId::Ucrs => {
                    if let Some(w) = ucrs_writer.as_deref_mut() {
                        w.write_evidence(&row)?;
                    }
                }
                SpineId::Urge => {
                    if let Some(w) = urge_writer.as_deref_mut() {
                        w.write_evidence(&row)?;
                    }
                }
                SpineId::Forecast => {
                    if let Some(w) = forecast_writer.as_deref_mut() {
                        w.write_evidence(&row)?;
                    }
                }
                _ => {}
            }
        }
        Ok(receipt)
    }

    /// Check bidirectional evidence return admissibility (`UMST.FFU.empty_return_inadmissible`).
    ///
    /// # Errors
    /// Returns [`ClockUnitRefusal::EmptyEvidenceReturn`] naming the first consumed spine with no evidence.
    pub fn admissible_unit(&self) -> Result<(), ClockUnitRefusal> {
        for &spine in &self.consumed_spines {
            if !self.returned_evidence.iter().any(|ev| ev.spine == spine) {
                return Err(ClockUnitRefusal::EmptyEvidenceReturn(spine));
            }
        }
        Ok(())
    }
}

fn sha3_digest(payload: &str) -> [u8; 32] {
    let mut hasher = Sha3_256::new();
    hasher.update(payload.as_bytes());
    let out = hasher.finalize();
    let mut bytes = [0u8; 32];
    bytes.copy_from_slice(&out);
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_unit_offline_complete_select_descends_and_returns_evidence() {
        let t = 300.0;
        let budget = landauer::landauer_cost(10.0, t);
        let mut unit = ClockUnit::new(100, 10.0, t, budget, 8.0).expect("valid clock unit");
        assert!(unit.registered_priors.is_empty());

        // Before returning evidence to all consumed spines, unit is inadmissible.
        assert_eq!(
            unit.admissible_unit(),
            Err(ClockUnitRefusal::EmptyEvidenceReturn(SpineId::Formal))
        );

        // Frugal observation pays >= outward-rounded Landauer floor and <= budget.
        let floor_1bit = outward_landauer_cost(1.0, t);
        let ev = unit
            .observe("chrony_nts_v1", Some(floor_1bit * 2.0), 1.0)
            .expect("paid observation");
        assert_eq!(ev.spine, SpineId::Ucrs);

        // Propose and select sync candidate (resolving 4 bits < 8 bits desync -> strict descent).
        let cands = unit.propose_candidates("peer-1", 4.0).expect("candidates");
        let chosen = unit.select_by_cand_energy(&cands).expect("strict descent");
        assert_eq!(chosen.id, 1);
        assert!(chosen.cand_energy() < unit.therm.desync_energy_j);

        let chosen_owned = chosen.clone();
        let receipt = unit.clock_step(&chosen_owned).expect("admitted clock step");
        assert!(receipt.had_origin);
        assert!(receipt.after_cand_energy_j < receipt.before_free_energy_j);
        assert_eq!(unit.therm.desync_energy_j, 0.0);

        // Every consumed spine now has returned evidence.
        assert_eq!(unit.admissible_unit(), Ok(()));
    }

    #[test]
    fn clock_unit_refuses_unoriginated_zero_bit_over_budget_and_invalid_init() {
        let t = 300.0;
        let budget = landauer::landauer_cost(10.0, t);

        // Negative or non-positive domain parameters are refused (never clamped).
        assert_eq!(
            ClockUnit::new(101, 10.0, 0.0, budget, 8.0).unwrap_err(),
            ClockUnitRefusal::InvalidParameter
        );
        assert_eq!(
            ClockUnit::new(101, 10.0, t, -1.0, 8.0).unwrap_err(),
            ClockUnitRefusal::InvalidParameter
        );
        assert_eq!(
            ClockUnit::new(101, 10.0, t, budget, -2.0).unwrap_err(),
            ClockUnitRefusal::InvalidParameter
        );

        let mut unit = ClockUnit::new(101, 10.0, t, budget, 8.0).expect("valid clock unit");

        // Product joint (MI = 0) refused.
        assert_eq!(
            unit.observe("chrony_nts_v1", Some(budget * 0.5), 0.0),
            Err(ClockUnitRefusal::Observation(
                ClockObservationRefusal::ProductJoint
            ))
        );
        // Unmetered counter refused.
        assert_eq!(
            unit.observe("chrony_nts_v1", None, 1.0),
            Err(ClockUnitRefusal::Observation(
                ClockObservationRefusal::Unmetered
            ))
        );
        // Sub-Landauer device energy refused.
        assert!(matches!(
            unit.observe("chrony_nts_v1", Some(0.0), 1.0),
            Err(ClockUnitRefusal::Observation(
                ClockObservationRefusal::BelowFloor { .. }
            ))
        ));
        // Over-budget observation refused.
        assert!(matches!(
            unit.observe("chrony_nts_v1", Some(budget * 2.0), 1.0),
            Err(ClockUnitRefusal::Observation(
                ClockObservationRefusal::ExceedsBudget { .. }
            ))
        ));

        // Zero-bit sync refused in both propose_candidates and clock_step (prevents free erasure).
        assert_eq!(
            unit.propose_candidates("peer-1", 0.0),
            Err(ClockUnitRefusal::InvalidParameter)
        );
        let zero_bit_cand = ClockCandidate {
            id: 77,
            action: ClockAction::SyncWithPeer {
                peer_id: "peer-1".to_string(),
                bits_to_resolve: 0.0,
            },
            origin: Some(OriginKind::Simulate),
            target_desync_j: 0.0,
            device_cost_j: 0.0,
            body_cost_j: 0.0,
            evidence_tagged: true,
        };
        assert_eq!(
            unit.clock_step(&zero_bit_cand),
            Err(ClockUnitRefusal::InadmissibleSync)
        );

        // Unoriginated candidate refused dispatch (NotLicensed).
        let lucky_cand = ClockCandidate {
            id: 99,
            action: ClockAction::SyncWithPeer {
                peer_id: "peer-1".to_string(),
                bits_to_resolve: 2.0,
            },
            origin: None,
            target_desync_j: 0.0,
            device_cost_j: outward_landauer_cost(2.0, t),
            body_cost_j: 0.0,
            evidence_tagged: true,
        };
        assert_eq!(
            unit.clock_step(&lucky_cand),
            Err(ClockUnitRefusal::NotLicensed)
        );
    }

    #[test]
    fn fm_candidate_competes_with_physics_and_never_worsens_selection() {
        let t = 300.0;
        let budget = landauer::landauer_cost(10.0, t);
        let unit = ClockUnit::new(102, 10.0, t, budget, 8.0).expect("valid clock unit");
        let phys = ClockCandidate {
            id: 1,
            action: ClockAction::SyncWithPeer {
                peer_id: "peer-1".to_string(),
                bits_to_resolve: 2.0,
            },
            origin: Some(OriginKind::Simulate),
            target_desync_j: 0.0,
            device_cost_j: outward_landauer_cost(2.0, t),
            body_cost_j: 0.0,
            evidence_tagged: true,
        };
        let fm_worse = ClockCandidate {
            id: 2,
            action: ClockAction::SyncWithPeer {
                peer_id: "peer-fm".to_string(),
                bits_to_resolve: 5.0,
            },
            origin: Some(OriginKind::Prior),
            target_desync_j: 0.0,
            device_cost_j: outward_landauer_cost(5.0, t),
            body_cost_j: 0.0,
            evidence_tagged: true,
        };
        let cands = [fm_worse, phys];
        let chosen = unit.select_by_cand_energy(&cands).expect("selected");
        assert_eq!(chosen.id, 1);
        assert!(chosen.cand_energy() <= cands[0].cand_energy());
        assert!(chosen.cand_energy() <= cands[1].cand_energy());
    }
}
