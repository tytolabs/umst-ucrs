// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Integration tests for `FFU-1-CLOCK-UNIT`.

use umst_ucrs::ffu_clock_unit::{ClockObservationRefusal, ClockUnit, ClockUnitRefusal};
use umst_ucrs::landauer;

#[test]
fn in_budget_fixture_advances_one_stamped_step_and_over_budget_is_refused() {
    let temperature_k = 300.0;
    let budget_j = landauer::landauer_cost(20.0, temperature_k);
    let mut unit = ClockUnit::new(7, 10.0, temperature_k, budget_j, 8.0).expect("valid unit");

    // In-budget paid observation succeeds and allows a strictly descending stamped step.
    let paid_obs_j = landauer::landauer_cost(2.0, temperature_k);
    unit.observe("chrony_nts_v1", Some(paid_obs_j), 1.0)
        .expect("in-budget observation admitted");
    let cands = unit
        .propose_candidates("peer_alpha", 1.0)
        .expect("candidates");
    let chosen = unit
        .select_by_cand_energy(&cands)
        .expect("strict descent candidate")
        .clone();
    let receipt = unit.clock_step(&chosen).expect("in-budget step advances");
    assert!(receipt.after_cand_energy_j < receipt.before_free_energy_j);

    // Over-budget observation exceeding remaining energy budget must be refused.
    let over_budget_j = budget_j * 10.0;
    let err = unit
        .observe("chrony_nts_v1", Some(over_budget_j), 1.0)
        .expect_err("over-budget observation must be refused");
    assert!(matches!(
        err,
        ClockUnitRefusal::Observation(ClockObservationRefusal::ExceedsBudget { .. })
    ));
}
