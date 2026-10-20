// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later
//! A time-dependent decision takes an authenticated time, and a skewed or unauthenticated clock
//! yields none: with the clock ten days off, the age gate and key rotation have nothing to decide on.

use umst_ucrs::clock::{
    authenticate_clock, parse_authdata_csv, parse_tracking_csv, run_time_gates, AuthMode,
    ClockPolicy, ClockRefusal, StampRefusal, TimeGateRequest, DEFAULT_CLOCK_POLICY,
};

const NOW: i64 = 1_792_000_000;

fn tracking(offset: f64, dispersion: f64, leap: &str) -> String {
    format!("A9FE0101,ntp.example.test,2,1792000000.0,{offset},-0.000019,0.000053,-1.583,0.002,0.081,0.001070,{dispersion},64.8,{leap}")
}

const NTS_SOURCES: &str = "ntp.example.test,NTS,1,15,256,100,0,0,8,100\n";

#[test]
fn a_synchronised_nts_clock_within_the_bound_gives_a_time_the_gates_can_use() {
    let t = parse_tracking_csv(&tracking(0.000044, 0.010063, "Normal")).unwrap();
    let s = parse_authdata_csv(NTS_SOURCES).unwrap();
    let at = authenticate_clock(NOW, &t, &s, &DEFAULT_CLOCK_POLICY).expect("authenticated");
    assert_eq!(at.unix_secs(), NOW);
    assert_eq!(at.fresh_within(NOW - 3600, 86_400), Ok(3600));
    assert_eq!(
        at.fresh_within(NOW - 200_000, 86_400),
        Err(StampRefusal::TooOld {
            age_secs: 200_000,
            max_age_secs: 86_400
        })
    );
    assert_eq!(
        at.fresh_within(NOW + 60, 86_400),
        Err(StampRefusal::InFuture { ahead_secs: 60 })
    );
    assert_eq!(at.rotation_due(NOW - 90 * 86_400, 30 * 86_400), Ok(true));
    assert_eq!(at.rotation_due(NOW - 86_400, 30 * 86_400), Ok(false));
    assert_eq!(
        at.rotation_due(NOW + 5, 30 * 86_400),
        Err(StampRefusal::InFuture { ahead_secs: 5 })
    );
}

#[test]
fn a_clock_ten_days_ahead_is_refused_so_the_age_gate_and_rotation_have_no_time() {
    let ten_days = 10.0 * 86_400.0;
    let s = parse_authdata_csv(NTS_SOURCES).unwrap();
    for off in [ten_days, -ten_days] {
        let t = parse_tracking_csv(&tracking(off, 0.01, "Normal")).unwrap();
        assert_eq!(
            authenticate_clock(NOW + 864_000, &t, &s, &DEFAULT_CLOCK_POLICY),
            Err(ClockRefusal::SkewAboveBound {
                skew_secs: ten_days,
                bound_secs: DEFAULT_CLOCK_POLICY.max_skew_secs
            })
        );
    }
}

#[test]
fn the_skew_bound_is_a_policy_the_caller_can_tighten() {
    let t = parse_tracking_csv(&tracking(0.5, 0.01, "Normal")).unwrap();
    let s = parse_authdata_csv(NTS_SOURCES).unwrap();
    assert!(authenticate_clock(NOW, &t, &s, &DEFAULT_CLOCK_POLICY).is_ok());
    let strict = ClockPolicy {
        max_skew_secs: 0.1,
        max_root_dispersion_secs: 1.0,
    };
    assert!(matches!(
        authenticate_clock(NOW, &t, &s, &strict),
        Err(ClockRefusal::SkewAboveBound { .. })
    ));
}

#[test]
fn an_unsynchronised_or_unauthenticated_or_uncertain_clock_is_refused() {
    let s_nts = parse_authdata_csv(NTS_SOURCES).unwrap();
    let ok = parse_tracking_csv(&tracking(0.0, 0.01, "Normal")).unwrap();
    let unsynced = parse_tracking_csv(&tracking(0.0, 0.01, "Not synchronised")).unwrap();
    assert_eq!(
        authenticate_clock(NOW, &unsynced, &s_nts, &DEFAULT_CLOCK_POLICY),
        Err(ClockRefusal::NotSynchronised)
    );
    let plain = parse_authdata_csv(
        "ntp.example.test,None,0,0,0,0,0,0,0,0\npeer.example.test,Key,3,1,20,10,0,0,0,0\n",
    )
    .unwrap();
    assert_eq!(plain[1].mode, AuthMode::SymmetricKey);
    assert_eq!(
        authenticate_clock(NOW, &ok, &plain, &DEFAULT_CLOCK_POLICY),
        Err(ClockRefusal::NoNtsSource)
    );
    assert_eq!(
        authenticate_clock(NOW, &ok, &[], &DEFAULT_CLOCK_POLICY),
        Err(ClockRefusal::NoNtsSource)
    );
    let vague = parse_tracking_csv(&tracking(0.0, 3.0, "Normal")).unwrap();
    assert!(matches!(
        authenticate_clock(NOW, &vague, &s_nts, &DEFAULT_CLOCK_POLICY),
        Err(ClockRefusal::DispersionAboveBound { .. })
    ));
}

#[test]
fn chrony_output_that_does_not_parse_is_a_typed_refusal_not_a_zero() {
    assert!(matches!(
        parse_tracking_csv(""),
        Err(ClockRefusal::Unparsable { .. })
    ));
    assert!(matches!(
        parse_tracking_csv("a,b,c"),
        Err(ClockRefusal::Unparsable { .. })
    ));
    assert!(matches!(
        parse_tracking_csv(&tracking(f64::NAN, 0.0, "Normal")),
        Err(ClockRefusal::NonFinite)
    ));
    assert!(matches!(
        parse_tracking_csv("A,B,x,1,2,3,4,5,6,7,8,9,10,Normal"),
        Err(ClockRefusal::Unparsable { .. })
    ));
    assert!(matches!(
        parse_tracking_csv("A,B,2,1,abc,3,4,5,6,7,8,0.01,10,Normal"),
        Err(ClockRefusal::Unparsable { .. })
    ));
    assert!(matches!(
        parse_authdata_csv("host,Mystery,1"),
        Err(ClockRefusal::Unparsable { .. })
    ));
    assert!(matches!(
        parse_authdata_csv("host"),
        Err(ClockRefusal::Unparsable { .. })
    ));
}

#[test]
fn the_requested_gates_run_on_the_admitted_time_and_report_as_json() {
    let t = parse_tracking_csv(&tracking(0.0, 0.01, "Normal")).unwrap();
    let s = parse_authdata_csv(NTS_SOURCES).unwrap();
    let at = authenticate_clock(NOW, &t, &s, &DEFAULT_CLOCK_POLICY).unwrap();
    let none = run_time_gates(&at, &TimeGateRequest::default());
    assert!(!none.refused() && none.age.is_none() && none.rotation.is_none());
    let ok = run_time_gates(
        &at,
        &TimeGateRequest {
            age: Some((NOW - 60, 3600)),
            rotation: Some((NOW - 100, 50)),
        },
    );
    assert!(!ok.refused());
    let json = ok.to_json();
    assert!(
        json.contains("\"age_gate\":\"fresh\"") && json.contains("\"rotation_due\":true"),
        "{json}"
    );
    let stale = run_time_gates(
        &at,
        &TimeGateRequest {
            age: Some((NOW - 7200, 3600)),
            rotation: None,
        },
    );
    assert!(stale.refused());
    assert!(stale.to_json().contains("\"age_gate\":\"refused\""));
    let future = run_time_gates(
        &at,
        &TimeGateRequest {
            age: None,
            rotation: Some((NOW + 10, 50)),
        },
    );
    assert!(future.refused());
}

#[cfg(unix)]
#[test]
fn the_clock_check_binary_exits_by_verdict() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("umst_ucrs_clock_check_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, offset: &str| {
        let p = dir.join(name);
        let body = format!(
            "#!/bin/sh\ncase \"$2\" in\n  tracking) echo '{}' ;;\n  authdata) echo 'ntp.example.test,NTS,1,15,256,100,0,0,8,100' ;;\n  *) exit 2 ;;\nesac\n",
            tracking(offset.parse().unwrap(), 0.01, "Normal")
        );
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    };
    let run_with = |chronyc: &std::path::Path, extra: &[String]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_umst-ucrs-clock-check"))
            .arg("--chronyc")
            .arg(chronyc)
            .args(extra)
            .output()
            .unwrap()
    };
    let run = |chronyc: &std::path::Path| run_with(chronyc, &[]);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let args = |observed: i64| -> Vec<String> {
        [
            "--observed".to_string(),
            observed.to_string(),
            "--max-age-secs".to_string(),
            "3600".to_string(),
        ]
        .to_vec()
    };
    let good = write("good", "0.0001");
    assert_eq!(run_with(&good, &args(now - 60)).status.code(), Some(0));
    assert_eq!(
        run_with(&good, &args(now - 7200)).status.code(),
        Some(1),
        "a stale stamp fails the gate"
    );
    assert_eq!(run(&good).status.code(), Some(0));
    assert_eq!(run(&write("skewed", "864000.0")).status.code(), Some(1));
    assert_eq!(run(&dir.join("absent")).status.code(), Some(3));
}
