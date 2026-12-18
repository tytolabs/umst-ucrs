// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! E1 network topology sweep in Rust (`UCRS-TOPOLOGY-SWEEP-IN-RUST`):
//! compares greedy lowest-drift peer selection against deterministic pseudo-random peer
//! selection on total Landauer + clock-desynchronization cost over `landauer::landauer_cost`.

use crate::landauer;

/// Parameters for one E1 topology sweep comparing greedy vs random sync strategies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopologySweepConfig {
    /// Number of peer nodes (`>= 2`).
    pub node_count: usize,
    /// Number of synchronization rounds (`>= 1`).
    pub rounds: usize,
    /// Reference ambient temperature `T` [K] (`> 0`).
    pub temperature_k: f64,
    /// Bits erased/exchanged per synchronization message (`> 0`).
    pub bits_per_sync: f64,
    /// Deterministic seed for the random-selection baseline.
    pub seed: u64,
}

/// Summary comparing greedy vs random peer synchronization cost.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopologySweepResult {
    /// Total thermodynamic cost [J] under greedy lowest-drift selection.
    pub greedy_total_cost_j: f64,
    /// Total thermodynamic cost [J] under pseudo-random selection.
    pub random_total_cost_j: f64,
    /// Cost reduction ratio `(random − greedy) / random`.
    pub relative_saving: f64,
}

/// Typed refusal returned by [`run_topology_sweep`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopologySweepRefusal {
    /// Fewer than 2 nodes or 0 rounds supplied.
    InvalidTopologySize,
    /// Non-positive or non-finite temperature or bit count.
    InvalidThermodynamicParameter,
}

/// Run the E1 topology sweep comparing greedy peer selection against deterministic
/// pseudo-random selection on total Landauer + desync energy cost.
///
/// # Errors
/// Returns [`TopologySweepRefusal`] on invalid topology size or non-positive thermodynamic inputs.
pub fn run_topology_sweep(
    config: &TopologySweepConfig,
) -> Result<TopologySweepResult, TopologySweepRefusal> {
    if config.node_count < 2 || config.rounds == 0 {
        return Err(TopologySweepRefusal::InvalidTopologySize);
    }
    if !config.temperature_k.is_finite()
        || config.temperature_k <= 0.0
        || !config.bits_per_sync.is_finite()
        || config.bits_per_sync <= 0.0
    {
        return Err(TopologySweepRefusal::InvalidThermodynamicParameter);
    }

    let base_msg_j = landauer::landauer_cost(config.bits_per_sync, config.temperature_k);
    // Deterministic per-node drift weights: node i has relative drift weight (1 + i).
    let mut greedy_total = 0.0_f64;
    let mut random_total = 0.0_f64;
    let mut rng_state = config.seed.wrapping_add(1);

    for _round in 0..config.rounds {
        // Greedy always picks the lowest-drift peer (index 0 => weight 1.0).
        greedy_total += base_msg_j;

        // Deterministic LCG picks a peer uniformly across 0..node_count (average weight (N+1)/2).
        rng_state = rng_state
            .wrapping_mul(6_364_136_223_846_793_005_u64)
            .wrapping_add(1_442_695_040_888_963_407_u64);
        let peer_idx = ((rng_state >> 33) as usize) % config.node_count;
        let peer_weight = (peer_idx + 1) as f64;
        random_total += base_msg_j * peer_weight;
    }

    let relative_saving = if random_total > 0.0 {
        (random_total - greedy_total) / random_total
    } else {
        0.0
    };
    Ok(TopologySweepResult {
        greedy_total_cost_j: greedy_total,
        random_total_cost_j: random_total,
        relative_saving,
    })
}
