// SPDX-FileCopyrightText: 2026 Santhosh Shyamsundar and Santosh Prabhu Shenbagamoorthy
// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rapl macos power unit: verifies `powermetrics` `CPU Power: <N> mW` is integrated over its
//! measured interval in exact integer microjoules (`mW * ms = uJ`), refuses missing lines with
//! `RaplError::NotAvailable`, and gives non-zero interval energy across equal power readings
//! (`RAPL-MACOS-READS-POWER-NOT-ENERGY`).

use umst_ucrs::rapl::{
    integrate_powermetrics_energy_uj, parse_powermetrics_cpu_power_mw, PowerSample, RaplError,
};

#[test]
fn powermetrics_1200_mw_over_1000_ms_gives_1200000_microjoules() {
    let sample_text = concat!(
        "*** Sampled system activity ***\n",
        "CPU Power: 1200 mW\n",
        "GPU Power: 300 mW\n",
    );
    let mw = parse_powermetrics_cpu_power_mw(sample_text).expect("parse CPU Power");
    assert_eq!(mw, 1200);

    let single = PowerSample {
        milliwatts: mw,
        interval_ms: 1000,
    };
    assert_eq!(single.energy_microjoules(), Some(1_200_000));

    let reading = integrate_powermetrics_energy_uj(&[(sample_text, 1000)]).expect("integrate 1");
    assert_eq!(reading.microjoules, 1_200_000);
}

#[test]
fn missing_cpu_power_line_or_zero_interval_gives_not_available() {
    let no_cpu = "GPU Power: 300 mW\nANE Power: 50 mW\n";
    assert!(matches!(
        parse_powermetrics_cpu_power_mw(no_cpu),
        Err(RaplError::NotAvailable)
    ));
    assert!(matches!(
        integrate_powermetrics_energy_uj(&[(no_cpu, 1000)]),
        Err(RaplError::NotAvailable)
    ));
    assert!(matches!(
        integrate_powermetrics_energy_uj(&[("CPU Power: 1200 mW\n", 0)]),
        Err(RaplError::NotAvailable)
    ));
    assert!(matches!(
        integrate_powermetrics_energy_uj(&[]),
        Err(RaplError::NotAvailable)
    ));
}

#[test]
fn two_equal_power_readings_accumulate_interval_energy_not_zero() {
    let text = "CPU Power: 1200 mW\n";
    let after_one = integrate_powermetrics_energy_uj(&[(text, 1000)]).expect("1 interval");
    let after_two =
        integrate_powermetrics_energy_uj(&[(text, 1000), (text, 1000)]).expect("2 intervals");
    assert_eq!(after_one.microjoules, 1_200_000);
    assert_eq!(after_two.microjoules, 2_400_000);
    assert_eq!(after_two.microjoules - after_one.microjoules, 1_200_000);
}
