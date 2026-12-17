// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: MIT
//! Consumer contract: `umst_ucrs::shared_types::design_sheaf` (Wave 1 · CELL_UCRS_READY_U2_SHEAF).
//! Cast-spine sheaf morphisms reachable via `DesignSheafOverSpine` · `route_steerability` ·
//! `spine_admissible_under_gluing` — **not** daemon · p2p · agent_tick.
//!
//! **Morphisms (consumer hot path):** `DesignSheafOverSpine::{from_spine,from_spine_with_metric}` ·
//! `route_steerability` · `spine_admissible_under_gluing` · `SheafSection::from_vertebra` ·
//! `SheafGluingWitness::dec_conservation` · `SheafRestriction::hex_coarsen_cell_field`.
//!
//! Design sheaf facets — the spine is the **time-axis** of the admissibility sheaf.
//!
//! | Facet | Role in cast lifecycle |
//! |-------|------------------------|
//! | **Section** | Per-vertebra gate = local section of admissibility |
//! | **Gluing** | DEC conservation (`d∘d=0`) glues local fluxes to global conservation |
//! | **Restriction** | `hex_coarsen_cell_field` coarse-grains across scale |
//! | **Cohomology** | Obstruction-to-gluing / memory / symmetry-break = H¹ (seam only) |

use serde::{Deserialize, Serialize};

use crate::frame_spine::{Spine, Vertebra};

/// SECTION — per-vertebra gate is a section of the admissibility sheaf.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheafSection {
    pub vertebra_label: String,
    pub admissible: bool,
    pub margin: f64,
    pub verdict_label: String,
}

impl SheafSection {
    #[must_use]
    pub fn from_vertebra(v: &Vertebra) -> Self {
        Self {
            vertebra_label: v.t.label.clone(),
            admissible: v.gate.admissible,
            margin: v.gate.h_notension,
            verdict_label: v.gate.verdict_label.clone(),
        }
    }
}

/// Typed refusal emitted when a section margin is non-finite (`NaN` or `±∞`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarginRefusal {
    /// Section margin was `NaN` or infinite; names the offending section.
    NonFinite {
        /// Label of the offending section (`SheafSection::vertebra_label`).
        section: String,
    },
}

impl std::fmt::Display for MarginRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NonFinite { section } => {
                write!(f, "non-finite section margin in section '{section}'")
            }
        }
    }
}

impl std::error::Error for MarginRefusal {}

/// Computed gluing verdict across a slice of sections (never a literal `true` for empty input).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GluingVerdict {
    /// Non-empty section list where every section is admissible with finite non-negative margin.
    Glued,
    /// At least one section failed admissibility or had a negative finite margin.
    NotGlued,
    /// Empty section list — vacuous, not claimed glued.
    Vacuous,
}

/// GLUING — DEC conservation (`d∘d=0`) is the gluing axiom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheafGluingWitness {
    pub conservation_axiom: String,
    sections_glue: bool,
    verdict: GluingVerdict,
}

impl SheafGluingWitness {
    /// Construct a [`SheafGluingWitness`] by computing gluing over `sections`.
    ///
    /// # Errors
    /// Returns [`MarginRefusal::NonFinite`] naming the first section with a non-finite margin.
    pub fn from_sections(sections: &[SheafSection]) -> Result<Self, MarginRefusal> {
        let verdict = sections_glue_checked(sections)?;
        Ok(Self {
            conservation_axiom: "d∘d=0".into(),
            sections_glue: verdict == GluingVerdict::Glued,
            verdict,
        })
    }

    /// Whether the witness's sections glued (`verdict == GluingVerdict::Glued`).
    #[must_use]
    pub const fn sections_glue(&self) -> bool {
        self.sections_glue
    }

    /// Typed gluing verdict computed from the sections.
    #[must_use]
    pub const fn verdict(&self) -> GluingVerdict {
        self.verdict
    }

    /// Deprecated empty-section constructor: computes from `&[]` (`GluingVerdict::Vacuous`),
    /// never returning a literal `true`.
    #[deprecated(note = "use SheafGluingWitness::from_sections")]
    #[must_use]
    pub fn dec_conservation() -> Self {
        let verdict = match sections_glue_checked(&[]) {
            Ok(v) => v,
            Err(_) => GluingVerdict::NotGlued,
        };
        Self {
            conservation_axiom: "d∘d=0".into(),
            sections_glue: verdict == GluingVerdict::Glued,
            verdict,
        }
    }
}

/// RESTRICTION — coarse-graining across scale (`hex_coarsen_cell_field` in manifold).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheafRestriction {
    pub map_name: String,
}

impl SheafRestriction {
    #[must_use]
    pub fn hex_coarsen_cell_field() -> Self {
        Self {
            map_name: "hex_coarsen_cell_field".into(),
        }
    }
}

/// COHOMOLOGY — obstruction seam (H¹ of this sheaf); memory-sheaf NOT built here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheafCohomologySeam {
    pub degree: u8,
    pub role: String,
    pub built: bool,
}

impl SheafCohomologySeam {
    #[must_use]
    pub fn memory_h1_seam() -> Self {
        Self {
            degree: 1,
            role: "obstruction-to-gluing / symmetry-break memory".into(),
            built: false,
        }
    }
}

/// Continuous material evolution between vertebrae — FRONTIER, not built.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialEvolutionFrontier {
    pub models: Vec<String>,
    pub built: bool,
}

impl MaterialEvolutionFrontier {
    #[must_use]
    pub fn cartridge_frontier() -> Self {
        Self {
            models: vec![
                "hydration α(t)".into(),
                "creep".into(),
                "drying shrinkage".into(),
                "thermal".into(),
                "as-cast→service camber".into(),
            ],
            built: false,
        }
    }
}

/// Spine as time-axis: collect sections + gluing witness.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignSheafOverSpine<M> {
    pub time_axis: String,
    pub sections: Vec<SheafSection>,
    pub gluing: SheafGluingWitness,
    pub restriction: SheafRestriction,
    pub cohomology_seam: SheafCohomologySeam,
    pub material_frontier: MaterialEvolutionFrontier,
    /// Optional steerability routing from consumer-supplied metric (cast lifecycle).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steerability: Option<SteerabilityDecision<M>>,
}

/// Steerability branch selected from consumer metrics + spine phase gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SteerabilityBranch {
    Hold,
    ExploreOffset,
    WidenSweep,
    RejectInadmissible,
}

pub trait DecisionPolicy<M> {
    fn route_decision(&self, metric: &M) -> SteerabilityBranch;
}

/// Routed steerability decision for agent / UCRS spine export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SteerabilityDecision<M> {
    pub branch: SteerabilityBranch,
    pub metric: M,
}

/// Route steerability from generic metric shape and consumer policy (minimal decision tree machinery).
pub fn route_steerability<M: Clone>(
    metric: &M,
    policy: &impl DecisionPolicy<M>,
) -> SteerabilityDecision<M> {
    SteerabilityDecision {
        branch: policy.route_decision(metric),
        metric: metric.clone(),
    }
}

impl<M: Clone> DesignSheafOverSpine<M> {
    pub const TIME_AXIS_LABEL: &'static str = "spine_is_time_axis_of_design_sheaf";

    #[must_use]
    pub fn from_spine(spine: &Spine) -> Self {
        let sections: Vec<SheafSection> = spine
            .vertebrae
            .iter()
            .map(SheafSection::from_vertebra)
            .collect();
        let gluing = match SheafGluingWitness::from_sections(&sections) {
            Ok(w) => w,
            Err(_) => SheafGluingWitness {
                conservation_axiom: "d∘d=0".into(),
                sections_glue: false,
                verdict: GluingVerdict::NotGlued,
            },
        };
        Self {
            time_axis: Self::TIME_AXIS_LABEL.into(),
            gluing,
            sections,
            restriction: SheafRestriction::hex_coarsen_cell_field(),
            cohomology_seam: SheafCohomologySeam::memory_h1_seam(),
            material_frontier: MaterialEvolutionFrontier::cartridge_frontier(),
            steerability: None,
        }
    }

    #[must_use]
    pub fn from_spine_with_metric(
        spine: &Spine,
        metric: Option<M>,
        policy: &impl DecisionPolicy<M>,
    ) -> Self {
        let sections: Vec<_> = spine
            .vertebrae
            .iter()
            .map(SheafSection::from_vertebra)
            .collect();
        let gluing = match SheafGluingWitness::from_sections(&sections) {
            Ok(w) => w,
            Err(_) => SheafGluingWitness {
                conservation_axiom: "d∘d=0".into(),
                sections_glue: false,
                verdict: GluingVerdict::NotGlued,
            },
        };
        let steerability = metric.map(|m| route_steerability(&m, policy));
        Self {
            time_axis: Self::TIME_AXIS_LABEL.into(),
            sections,
            gluing,
            restriction: SheafRestriction::hex_coarsen_cell_field(),
            cohomology_seam: SheafCohomologySeam::memory_h1_seam(),
            material_frontier: MaterialEvolutionFrontier::cartridge_frontier(),
            steerability,
        }
    }
}

/// Checked sheaf gluing: refuses any non-finite (`NaN` or `±∞`) margin with
/// [`MarginRefusal::NonFinite`] naming the section, returns [`GluingVerdict::Vacuous`] on an
/// empty section slice, and distinguishes [`GluingVerdict::Glued`] from [`GluingVerdict::NotGlued`].
pub fn sections_glue_checked(sections: &[SheafSection]) -> Result<GluingVerdict, MarginRefusal> {
    for s in sections {
        if !s.margin.is_finite() {
            return Err(MarginRefusal::NonFinite {
                section: s.vertebra_label.clone(),
            });
        }
    }
    if sections.is_empty() {
        return Ok(GluingVerdict::Vacuous);
    }
    if sections.iter().all(|s| s.admissible && s.margin >= 0.0) {
        Ok(GluingVerdict::Glued)
    } else {
        Ok(GluingVerdict::NotGlued)
    }
}

/// Sections glue iff every section is admissible and its margin is a finite non-negative number;
/// use [`sections_glue_checked`] to distinguish non-finite margin refusals from negative margins.
#[must_use]
pub fn sections_glue(sections: &[SheafSection]) -> bool {
    matches!(sections_glue_checked(sections), Ok(GluingVerdict::Glued))
}

/// Sealed gluing (`DIA-C3-SEALED-GLUING`): sections glue only when every section is admissible,
/// has finite non-negative margin, AND passes the caller's `seal_check` (never a literal `true`).
#[must_use]
pub fn sections_glue_sealed<F>(sections: &[SheafSection], seal_check: F) -> bool
where
    F: Fn(&SheafSection) -> bool,
{
    matches!(sections_glue_checked(sections), Ok(GluingVerdict::Glued))
        && sections.iter().all(seal_check)
}

/// Construct a [`SheafGluingWitness`] whose `sections_glue` verdict is computed through
/// [`sections_glue_sealed`].
#[must_use]
pub fn sealed_gluing_witness<F>(sections: &[SheafSection], seal_check: F) -> SheafGluingWitness
where
    F: Fn(&SheafSection) -> bool,
{
    let glued = sections_glue_sealed(sections, seal_check);
    let verdict = if sections.is_empty() {
        GluingVerdict::Vacuous
    } else if glued {
        GluingVerdict::Glued
    } else {
        GluingVerdict::NotGlued
    };
    SheafGluingWitness {
        conservation_axiom: "d∘d=0".into(),
        sections_glue: glued,
        verdict,
    }
}

/// A spine is admissible iff each vertebra's section margins glue under conservation; no label
/// exempts a vertebra.
#[must_use]
pub fn spine_admissible_under_gluing(spine: &Spine) -> bool {
    let sections: Vec<SheafSection> = spine
        .vertebrae
        .iter()
        .map(SheafSection::from_vertebra)
        .collect();
    sections_glue(&sections)
}

#[cfg(test)]
mod steerability_tests {
    use super::*;

    #[derive(Clone)]
    struct DummyMetric {
        val: f64,
    }
    struct DummyPolicy;
    impl DecisionPolicy<DummyMetric> for DummyPolicy {
        fn route_decision(&self, metric: &DummyMetric) -> SteerabilityBranch {
            if metric.val > 0.5 {
                SteerabilityBranch::ExploreOffset
            } else {
                SteerabilityBranch::Hold
            }
        }
    }

    #[test]
    fn test_generic_routing() {
        let m = DummyMetric { val: 0.8 };
        let d = route_steerability(&m, &DummyPolicy);
        assert_eq!(d.branch, SteerabilityBranch::ExploreOffset);
    }
}

#[cfg(test)]
mod gluing_tests {
    use super::*;
    use crate::frame_spine::{
        Frame, MaterialState, Spine, SpineTime, Vertebra, VertebraGateVerdict,
    };
    use crate::observation::{StampTier, UcrsObservedAt};

    fn stub_vertebra(admissible: bool, margin: f64) -> Vertebra {
        Vertebra {
            t: SpineTime::service(),
            rho_ref: vec![1.0],
            material: MaterialState::cured_service(),
            load: [0.0, 0.0, 0.0],
            gate: VertebraGateVerdict {
                admissible,
                h_notension: margin,
                verdict_label: "test".into(),
            },
            stamp: UcrsObservedAt {
                stamp_tier: StampTier::UcrsTier2,
                ucrs_seq: Some(1),
                phase_entropy_bits_q: None,
                phase_entropy_bits_scale: None,
                credit_head_bits_q: None,
                credit_head_bits_scale: None,
                wall_ms: None,
            },
        }
    }

    #[test]
    fn spine_admissible_under_gluing_honest() {
        let spine = Spine {
            frame: Frame::default_negative_y(),
            vertebrae: vec![stub_vertebra(true, 0.5)],
        };
        assert!(spine_admissible_under_gluing(&spine));
        let bad = Spine {
            vertebrae: vec![stub_vertebra(false, 0.5)],
            ..spine
        };
        assert!(!spine_admissible_under_gluing(&bad));
    }
}
