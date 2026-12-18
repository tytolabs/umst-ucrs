// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Thin caller-driven CLI for `UCRS-TOPOLOGY-SWEEP-IN-RUST`.

use std::process::ExitCode;

use umst_ucrs::topology_sweep::{
    run_topology_sweep, TopologySweepConfig, TopologySweepRefusal, TopologySweepResult,
};

fn parse_usize(s: &str, name: &str) -> Result<usize, String> {
    s.parse::<usize>()
        .map_err(|e| format!("bad {name} '{s}': {e}"))
}

fn parse_f64(s: &str, name: &str) -> Result<f64, String> {
    s.parse::<f64>()
        .map_err(|e| format!("bad {name} '{s}': {e}"))
}

fn parse_u64(s: &str, name: &str) -> Result<u64, String> {
    s.parse::<u64>()
        .map_err(|e| format!("bad {name} '{s}': {e}"))
}

fn run(args: &[String]) -> Result<String, String> {
    if args.len() < 5 {
        return Err(
            "usage: topology_sweep <nodes> <rounds> <temperature_k> <bits_per_sync> <seed>"
                .to_owned(),
        );
    }
    let cfg = TopologySweepConfig {
        node_count: parse_usize(&args[0], "nodes")?,
        rounds: parse_usize(&args[1], "rounds")?,
        temperature_k: parse_f64(&args[2], "temperature_k")?,
        bits_per_sync: parse_f64(&args[3], "bits_per_sync")?,
        seed: parse_u64(&args[4], "seed")?,
    };
    let res: TopologySweepResult =
        run_topology_sweep(&cfg).map_err(|e: TopologySweepRefusal| format!("{e:?}"))?;
    Ok(format!(
        "greedy_j={:.3e} random_j={:.3e} saving={:.4}",
        res.greedy_total_cost_j, res.random_total_cost_j, res.relative_saving
    ))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Err(msg) => {
            eprintln!("topology_sweep refusal: {msg}");
            ExitCode::FAILURE
        }
    }
}
