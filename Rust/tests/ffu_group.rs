// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Integration tests for `FFU-3-TWO-UNIT-GROUP`.

use umst_ucrs::ffu_clock_unit::ClockUnit;
use umst_ucrs::ffu_group::{ClockUnitGroup, GroupRefusal};
use umst_ucrs::landauer;

#[test]
fn correlated_pair_is_admitted_and_independent_pair_is_refused() {
    let temp_k = 300.0;
    let budget = landauer::landauer_cost(20.0, temp_k);
    let unit_a = ClockUnit::new(1, 10.0, temp_k, budget, 8.0).expect("unit a");
    let unit_b = ClockUnit::new(2, 10.0, temp_k, budget, 8.0).expect("unit b");
    let mut group = ClockUnitGroup::new(unit_a, unit_b);

    // Correlated pair: shared saving (5 bits) >= coordination cost (2 bits) => admitted.
    let saving_corr = landauer::landauer_cost(5.0, temp_k);
    let coord_cost = landauer::landauer_cost(2.0, temp_k);
    let receipt = group
        .coordinated_step("peer_corr", saving_corr, coord_cost, 1.0)
        .expect("correlated pair admitted");
    assert!(receipt.net_saving_j > 0.0);
    assert!(receipt.first.after_cand_energy_j < receipt.first.before_free_energy_j);
    assert!(receipt.second.after_cand_energy_j < receipt.second.before_free_energy_j);

    // Independent pair: shared saving (0 bits) < coordination cost (2 bits) => refused.
    let err = group
        .coordinated_step("peer_indep", 0.0, coord_cost, 1.0)
        .expect_err("independent pair must be refused");
    assert!(matches!(
        err,
        GroupRefusal::CoordinationExceedsSaving { .. }
    ));
}
