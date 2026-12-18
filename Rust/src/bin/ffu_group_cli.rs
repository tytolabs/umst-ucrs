// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Caller-driven CLI for `FFU-3-TWO-UNIT-GROUP`.

use std::process::ExitCode;

use umst_ucrs::ffu_clock_unit::ClockUnit;
use umst_ucrs::ffu_group::{ClockUnitGroup, GroupRefusal, GroupStepReceipt};
use umst_ucrs::landauer;

fn parse_f64(s: &str, name: &str) -> Result<f64, String> {
    s.parse::<f64>()
        .map_err(|e| format!("bad {name} '{s}': {e}"))
}

fn run(args: &[String]) -> Result<String, String> {
    if args.len() < 3 {
        return Err("usage: ffu_group_cli <temperature_k> <saving_bits> <coord_bits>".to_owned());
    }
    let temp_k = parse_f64(&args[0], "temperature_k")?;
    let saving_bits = parse_f64(&args[1], "saving_bits")?;
    let coord_bits = parse_f64(&args[2], "coord_bits")?;
    let budget = landauer::landauer_cost(f64::from(20_u32), temp_k);
    let unit_a = ClockUnit::new(1, f64::from(10_u32), temp_k, budget, f64::from(8_u32))
        .map_err(|e| format!("{e:?}"))?;
    let unit_b = ClockUnit::new(2, f64::from(10_u32), temp_k, budget, f64::from(8_u32))
        .map_err(|e| format!("{e:?}"))?;
    let mut group = ClockUnitGroup::new(unit_a, unit_b);
    let saving_j = landauer::landauer_cost(saving_bits, temp_k);
    let coord_j = landauer::landauer_cost(coord_bits, temp_k);
    let receipt: GroupStepReceipt = group
        .coordinated_step("peer_group", saving_j, coord_j, 1.0)
        .map_err(|e: GroupRefusal| format!("{e:?}"))?;
    Ok(format!(
        "group_step net_saving_j={:.3e} first_ok={} second_ok={}",
        receipt.net_saving_j,
        receipt.first.after_cand_energy_j <= receipt.first.before_free_energy_j,
        receipt.second.after_cand_energy_j <= receipt.second.before_free_energy_j,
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
            eprintln!("ffu_group_cli refusal: {msg}");
            ExitCode::FAILURE
        }
    }
}
