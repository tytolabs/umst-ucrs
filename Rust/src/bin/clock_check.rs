// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later
//! `umst-ucrs-clock-check`: admit the system clock only under NTS-authenticated chrony within the
//! skew bound, and run the age gate and key rotation on the admitted time.
//!
//! Exit 0 admitted, 1 refused, 3 chrony absent, 2 usage or an unreadable system clock.

use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use umst_ucrs::clock::{
    check_clock, refusal_kind, run_time_gates, ClockCheckError, TimeGateRequest,
    DEFAULT_CLOCK_POLICY,
};
use umst_ucrs::design_sheaf::{
    sealed_gluing_witness, sections_glue_checked, sections_glue_sealed, GluingVerdict,
    MarginRefusal, SheafGluingWitness, SheafSection,
};

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn pair(args: &[String], a: &str, b: &str) -> Option<(i64, i64)> {
    Some((flag(args, a)?.parse().ok()?, flag(args, b)?.parse().ok()?))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--sealed-gluing-probe") {
        let s = SheafSection {
            vertebra_label: "probe".to_owned(),
            admissible: true,
            margin: f64::from(1u8),
            verdict_label: "ADMITTED".to_owned(),
        };
        let glued = sections_glue_sealed(&[s.clone()], |_| true);
        let checked = sections_glue_checked(&[s.clone()]);
        let computed = SheafGluingWitness::from_sections(&[s.clone()]);
        let witness = sealed_gluing_witness(&[s], |_| true);
        let verdict_ok = matches!(checked, Ok(GluingVerdict::Glued))
            && matches!(computed, Ok(ref w) if w.verdict() == GluingVerdict::Glued)
            && !matches!(checked, Err(MarginRefusal::NonFinite { .. }));
        println!(
            "glued={glued} witness={} verdict_ok={verdict_ok}",
            witness.sections_glue()
        );
        return ExitCode::SUCCESS;
    }
    let chronyc = flag(&args, "--chronyc").unwrap_or("chronyc");
    let Ok(since) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        eprintln!("umst-ucrs-clock-check: the system clock is before 1970");
        return ExitCode::from(2);
    };
    let now = i64::try_from(since.as_secs()).unwrap_or(i64::MAX);
    match check_clock(std::path::Path::new(chronyc), now, &DEFAULT_CLOCK_POLICY) {
        Ok(at) => {
            let req = TimeGateRequest {
                age: pair(&args, "--observed", "--max-age-secs"),
                rotation: pair(&args, "--issued", "--rotate-after-secs"),
            };
            let report = run_time_gates(&at, &req);
            println!("{}", report.to_json());
            ExitCode::from(u8::from(report.refused()))
        }
        Err(ClockCheckError::Refused(r)) => {
            println!(
                "{{\"authenticated\":false,\"refused\":\"{}\"}}",
                refusal_kind(&r)
            );
            ExitCode::from(1)
        }
        Err(ClockCheckError::Absent(a)) => {
            println!(
                "{{\"absent\":\"chrony_unavailable\",\"detail\":\"{}\"}}",
                format!("{a:?}").escape_default()
            );
            ExitCode::from(3)
        }
    }
}
