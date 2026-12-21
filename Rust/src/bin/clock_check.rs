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
use umst_ucrs::hlc::{receive, tick, Hlc, HlcRefusal, HlcSkewBound, NodeClockPosture};
use umst_ucrs::observation::{StampTier, UcrsObservedAt};
use umst_ucrs::stamp::UtcInstant;
use umst_ucrs::stamped_interval::StampedInterval;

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
    if args.first().map(String::as_str) == Some("--stamped-interval") {
        let Some((s_seq, e_seq)) = pair(&args, "--start-seq", "--end-seq") else {
            eprintln!("usage: --stamped-interval --start-seq N --end-seq N --start-ms N --end-ms N --uncertainty-ms N");
            return ExitCode::from(2);
        };
        let Some((s_ms, e_ms)) = pair(&args, "--start-ms", "--end-ms") else {
            eprintln!("usage: --stamped-interval --start-ms N --end-ms N");
            return ExitCode::from(2);
        };
        let Some(unc_ms) = flag(&args, "--uncertainty-ms").and_then(|s| s.parse::<i128>().ok())
        else {
            eprintln!("usage: --stamped-interval --uncertainty-ms N");
            return ExitCode::from(2);
        };
        let (Ok(s_seq), Ok(e_seq), Ok(s_ms), Ok(e_ms)) = (
            u64::try_from(s_seq),
            u64::try_from(e_seq),
            u64::try_from(s_ms),
            u64::try_from(e_ms),
        ) else {
            return ExitCode::from(1);
        };
        let mk = |seq, ms| UcrsObservedAt {
            stamp_tier: StampTier::UcrsTier2,
            ucrs_seq: Some(seq),
            phase_entropy_bits_q: None,
            phase_entropy_bits_scale: None,
            credit_head_bits_q: None,
            credit_head_bits_scale: None,
            wall_ms: Some(ms),
        };
        let Ok(unc_s) = umst_math::exact::Rational::new(unc_ms, 1_000) else {
            return ExitCode::from(1);
        };
        return match StampedInterval::new(mk(s_seq, s_ms), mk(e_seq, e_ms), unc_s) {
            Ok(iv) => {
                let (lo, hi) = iv.dt_bounds();
                println!(
                    "stamped_interval start={:?} end={:?} dt={} lo={} hi={} enc={:?}",
                    iv.start().ucrs_seq,
                    iv.end().ucrs_seq,
                    iv.dt_s(),
                    lo,
                    hi,
                    iv.enclosure()
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("stamped_interval refused: {e:?}");
                ExitCode::from(1)
            }
        };
    }
    if args.first().map(String::as_str) == Some("--hlc-probe") {
        let Some((local_ms, remote_ms)) = pair(&args, "--local-ms", "--remote-ms") else {
            eprintln!("usage: --hlc-probe --local-ms N --remote-ms N --bound-ms N");
            return ExitCode::from(2);
        };
        let Some(bound_ms) = flag(&args, "--bound-ms").and_then(|s| s.parse::<u64>().ok()) else {
            eprintln!("usage: --hlc-probe --bound-ms N");
            return ExitCode::from(2);
        };
        let last = Hlc::new(local_ms, 0);
        let Ok(t1) = tick(last, local_ms) else {
            return ExitCode::from(1);
        };
        let mut posture = NodeClockPosture::new();
        posture.record_offset("peer", remote_ms, local_ms);
        return match receive(
            t1,
            Hlc::new(remote_ms, 0),
            local_ms,
            HlcSkewBound {
                max_skew_ms: bound_ms,
            },
        ) {
            Ok(merged) => {
                let (yr, mo) = UtcInstant::from_unix_ms(merged.wall_ms).calendar_month_utc();
                println!(
                    "hlc={}:{} offset={:?} count={} empty={} month={yr:04}-{mo:02}",
                    merged.wall_ms,
                    merged.logical,
                    posture.offset_ms("peer"),
                    posture.len(),
                    posture.is_empty()
                );
                ExitCode::SUCCESS
            }
            Err(
                e @ (HlcRefusal::ClockSkewBeyondBound { .. } | HlcRefusal::LogicalOverflow { .. }),
            ) => {
                eprintln!("hlc refused: {e}");
                ExitCode::from(1)
            }
        };
    }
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
