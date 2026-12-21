// SPDX-FileCopyrightText: 2026 Santhosh Shyamsundar and Santosh Prabhu Shenbagamoorthy
// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stamp mandatory: verifies `Stamp` deserialization rejects `WallPlusSeq` without `ucrs_seq`,
//! `UtcInstant::parse` enforces UTC (`Z`) and valid ranges, `GitCommitClaim` / `WallOnly` / `Absent`
//! never order records, and `TemporalWitness::from_config` emits monotonically increasing `UcrsTier2`
//! stamps (`UCRS-STAMPS-MANDATORY-ON-EVERY-RECORD`).

use umst_ucrs::observation::TemporalWitness;
use umst_ucrs::stamp::{InstantRefusal, Stamp, StampRefusal, TemporalConfig, UtcInstant};

#[test]
fn wall_plus_seq_without_sequence_refuses_to_deserialize() {
    let missing_seq = r#"{"stamp_tier":"WallPlusSeq","observed_at_wall":"2026-10-20T08:00:00Z"}"#;
    assert!(
        serde_json::from_str::<Stamp>(missing_seq).is_err(),
        "WallPlusSeq without ucrs_seq must not deserialize"
    );

    let valid =
        r#"{"stamp_tier":"WallPlusSeq","ucrs_seq":42,"observed_at_wall":"2026-10-20T08:00:00Z"}"#;
    let parsed: Stamp = serde_json::from_str(valid).expect("valid WallPlusSeq");
    assert_eq!(parsed.ucrs_seq(), Some(42));
}

#[test]
fn utc_instant_refuses_non_utc_offsets_and_invalid_dates() {
    let ok = UtcInstant::parse("2026-10-20T08:38:10Z").expect("valid UTC");
    let later = UtcInstant::parse("2026-10-20T08:38:11Z").expect("later UTC");
    assert!(ok < later);

    assert!(matches!(
        UtcInstant::parse("2026-10-20T14:08:10+05:30"),
        Err(InstantRefusal::NotUtc { .. })
    ));
    assert!(matches!(
        UtcInstant::parse("not-an-instant"),
        Err(InstantRefusal::Malformed { .. })
    ));
    assert!(matches!(
        UtcInstant::parse("2026-13-40T99:99:99Z"),
        Err(InstantRefusal::OutOfRange { .. })
    ));
}

#[test]
fn git_commit_claim_and_wall_only_never_confirm_or_refute_order() {
    let t1 = UtcInstant::parse("2026-10-20T08:00:00Z").expect("t1");
    let t2 = UtcInstant::parse("2026-10-20T09:00:00Z").expect("t2");
    let commit_a = Stamp::GitCommitClaim {
        commit: "aaaaaaa".to_string(),
        observed_at_wall: t1,
    };
    let commit_b = Stamp::GitCommitClaim {
        commit: "bbbbbbb".to_string(),
        observed_at_wall: t2,
    };
    let wall = Stamp::WallOnly {
        observed_at_wall: t1,
    };
    let absent = Stamp::Absent {
        why: "pre-rule".to_string(),
    };
    assert_eq!(commit_a.precedes(&commit_b), None);
    assert_eq!(wall.precedes(&commit_b), None);
    assert_eq!(absent.precedes(&commit_a), None);

    let seq_1 = Stamp::WallPlusSeq {
        ucrs_seq: 10,
        observed_at_wall: t2,
    };
    let seq_2 = Stamp::WallPlusSeq {
        ucrs_seq: 11,
        observed_at_wall: t1,
    };
    assert_eq!(seq_1.precedes(&seq_2), Some(true));
    assert_eq!(seq_2.precedes(&seq_1), Some(false));
}

#[test]
fn temporal_witness_from_config_emits_monotonic_stamps_and_refuses_bad_config() {
    let bad_temp = TemporalConfig {
        peer_id: 7,
        drift_ppb: 10_i32.into(),
        temperature_lo_k: 310_i32.into(),
        temperature_hi_k: 290_i32.into(),
    };
    assert!(matches!(
        bad_temp.checked(),
        Err(StampRefusal::Temperature { .. })
    ));

    let good = TemporalConfig {
        peer_id: 7,
        drift_ppb: 10_i32.into(),
        temperature_lo_k: 290_i32.into(),
        temperature_hi_k: 310_i32.into(),
    };
    let mut witness = TemporalWitness::from_config(good).expect("valid temporal witness");
    let s1 = witness.stamp_typed().expect("first stamp");
    let s2 = witness.stamp_typed().expect("second stamp");
    assert_eq!(s1.precedes(&s2), Some(true));
    assert!(s1.ucrs_seq().is_some());
    assert!(s2.ucrs_seq().is_some());
}
