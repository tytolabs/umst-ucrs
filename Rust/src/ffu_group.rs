// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Two-unit frugal clock group (`FFU-3-TWO-UNIT-GROUP`):
//! composes two [`ClockUnit`]s and admits a coordinated group step only when the shared
//! observation saving strictly covers the pair's coordination cost (`saving_j >= coordination_cost_j`).
//! A correlated pair (positive net saving) is admitted; an independent pair (zero or
//! insufficient saving relative to coordination cost) is refused.

use crate::ffu_clock_unit::{ClockStepReceipt, ClockUnit, ClockUnitRefusal};

/// Outcome of an admitted coordinated two-unit group step.
#[derive(Debug, Clone)]
pub struct GroupStepReceipt {
    /// Step receipt of the first clock unit.
    pub first: ClockStepReceipt,
    /// Step receipt of the second clock unit.
    pub second: ClockStepReceipt,
    /// Shared observation energy saved by pairing the two units [J].
    pub shared_saving_j: f64,
    /// Coordination overhead energy paid to couple the two units [J].
    pub coordination_cost_j: f64,
    /// Net thermodynamic gain `shared_saving_j − coordination_cost_j >= 0` [J].
    pub net_saving_j: f64,
}

/// Typed refusal returned by [`ClockUnitGroup::coordinated_step`].
#[derive(Debug, Clone, PartialEq)]
pub enum GroupRefusal {
    /// Coordination cost exceeds the shared observation saving (e.g. independent pair).
    CoordinationExceedsSaving {
        /// Coordination overhead [J].
        coordination_cost_j: f64,
        /// Shared saving [J].
        shared_saving_j: f64,
    },
    /// Non-finite or negative coordination/saving scalar.
    InvalidEnergyScalar,
    /// One of the constituent [`ClockUnit`]s refused its step.
    UnitRefused(ClockUnitRefusal),
}

/// Two [`ClockUnit`]s operating as one coordinated group.
#[derive(Debug)]
pub struct ClockUnitGroup {
    /// First constituent clock unit.
    pub first: ClockUnit,
    /// Second constituent clock unit.
    pub second: ClockUnit,
}

impl ClockUnitGroup {
    /// Construct a two-unit group from two [`ClockUnit`]s.
    #[must_use]
    pub fn new(first: ClockUnit, second: ClockUnit) -> Self {
        Self { first, second }
    }

    /// Execute one coordinated group step if and only if `shared_saving_j >= coordination_cost_j`
    /// and both units select and admit a strictly descending candidate.
    ///
    /// # Errors
    /// Returns [`GroupRefusal::CoordinationExceedsSaving`] when `coordination_cost_j > shared_saving_j`,
    /// [`GroupRefusal::InvalidEnergyScalar`] on negative/non-finite energy scalars, or
    /// [`GroupRefusal::UnitRefused`] if either constituent unit refuses.
    pub fn coordinated_step(
        &mut self,
        peer_label: &str,
        shared_saving_j: f64,
        coordination_cost_j: f64,
        obs_energy_j: f64,
    ) -> Result<GroupStepReceipt, GroupRefusal> {
        if !shared_saving_j.is_finite()
            || shared_saving_j < 0.0
            || !coordination_cost_j.is_finite()
            || coordination_cost_j < 0.0
            || !obs_energy_j.is_finite()
            || obs_energy_j <= 0.0
        {
            return Err(GroupRefusal::InvalidEnergyScalar);
        }
        if coordination_cost_j > shared_saving_j {
            return Err(GroupRefusal::CoordinationExceedsSaving {
                coordination_cost_j,
                shared_saving_j,
            });
        }
        let cands_a = self
            .first
            .propose_candidates(peer_label, obs_energy_j)
            .map_err(GroupRefusal::UnitRefused)?;
        let chosen_a = self
            .first
            .select_by_cand_energy(&cands_a)
            .map_err(GroupRefusal::UnitRefused)?
            .clone();
        let cands_b = self
            .second
            .propose_candidates(peer_label, obs_energy_j)
            .map_err(GroupRefusal::UnitRefused)?;
        let chosen_b = self
            .second
            .select_by_cand_energy(&cands_b)
            .map_err(GroupRefusal::UnitRefused)?
            .clone();

        let first = self
            .first
            .clock_step(&chosen_a)
            .map_err(GroupRefusal::UnitRefused)?;
        let second = self
            .second
            .clock_step(&chosen_b)
            .map_err(GroupRefusal::UnitRefused)?;

        Ok(GroupStepReceipt {
            first,
            second,
            shared_saving_j,
            coordination_cost_j,
            net_saving_j: shared_saving_j - coordination_cost_j,
        })
    }
}
