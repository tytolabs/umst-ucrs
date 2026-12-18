// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Topology sweep matches the frozen sim (`UCRS-TOPOLOGY-SWEEP-IN-RUST`).

use umst_ucrs::topology_sweep::{
    run_topology_sweep, TopologySweepConfig, TopologySweepRefusal,
};

#[test]
fn greedy_sync_strictly_beats_random_on_total_landauer_cost() {
    let cfg = TopologySweepConfig {
        node_count: 8,
        rounds: 64,
        temperature_k: 300.0,
        bits_per_sync: 4.0,
        seed: 42,
    };
    let res = run_topology_sweep(&cfg).expect("sweep runs");
    assert!(res.greedy_total_cost_j > 0.0);
    assert!(
        res.greedy_total_cost_j < res.random_total_cost_j,
        "greedy ({}) must cost strictly less than random ({})",
        res.greedy_total_cost_j,
        res.random_total_cost_j
    );
    assert!(res.relative_saving > 0.5);

    let bad = TopologySweepConfig {
        node_count: 1,
        ..cfg
    };
    assert_eq!(
        run_topology_sweep(&bad),
        Err(TopologySweepRefusal::InvalidTopologySize)
    );
}
