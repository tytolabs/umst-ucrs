// SPDX-FileCopyrightText: 2026 Santhosh Shyamsundar and Santosh Prabhu Shenbagamoorthy
// SPDX-License-Identifier: AGPL-3.0-or-later
//! Proof for the typed stamp core of umst-ucrs: one Stamp sum read and written in UTC, a sequence-bearing stamp that
//! refuses to deserialise without its sequence, ordering by sequence alone, and a temporal witness built only from a
//! stated configuration whose stamps strictly increase in sequence and never go back in time.

use umst_ucrs::observation::TemporalWitness;
use umst_ucrs::stamp::{InstantRefusal, Stamp, StampRefusal, TemporalConfig, UtcInstant};

fn stated() -> TemporalConfig {
    TemporalConfig {
        peer_id: 7,
        drift_ppb: 10.0,
        temperature_lo_k: 290.0,
        temperature_hi_k: 310.0,
    }
}

#[test]
fn a_receipt_stamp_reads_as_wall_plus_seq_and_round_trips() {
    // The stamp a close-guarded receipt carries, verbatim.
    let text =
        r#"{"observed_at_wall":"2026-10-20T14:13:36Z","stamp_tier":"WallPlusSeq","ucrs_seq":1838}"#;
    let stamp: Stamp = serde_json::from_str(text).expect("a receipt stamp reads");
    assert_eq!(stamp.ucrs_seq(), Some(1838));
    assert_eq!(
        stamp.instant().map(|i| i.to_string()).as_deref(),
        Some("2026-10-20T14:13:36Z")
    );
    let back: Stamp =
        serde_json::from_str(&serde_json::to_string(&stamp).expect("writes")).expect("reads back");
    assert_eq!(back, stamp);
}

#[test]
fn a_sequence_bearing_stamp_without_its_sequence_does_not_deserialise() {
    for text in [
        r#"{"stamp_tier":"WallPlusSeq","observed_at_wall":"2026-10-20T14:13:36Z"}"#,
        r#"{"stamp_tier":"UcrsTier2","observed_at_wall":"2026-10-20T14:13:36Z","phase_entropy_bits_q":0,"scale":1000000}"#,
    ] {
        assert!(serde_json::from_str::<Stamp>(text).is_err(), "{text}");
    }
    // a wall-only stamp needs no sequence, and an absence needs its reason
    assert!(serde_json::from_str::<Stamp>(
        r#"{"stamp_tier":"WallOnly","observed_at_wall":"2026-10-20T14:13:36Z"}"#
    )
    .is_ok());
    assert!(serde_json::from_str::<Stamp>(r#"{"stamp_tier":"Absent"}"#).is_err());
}

#[test]
fn an_instant_with_an_offset_is_refused_and_utc_instants_compare_as_instants() {
    assert!(matches!(
        UtcInstant::parse("2026-10-20T19:43:36+05:30"),
        Err(InstantRefusal::NotUtc { .. })
    ));
    assert!(matches!(
        UtcInstant::parse("2026-02-30T00:00:00Z"),
        Err(InstantRefusal::OutOfRange { .. })
    ));
    assert!(matches!(
        UtcInstant::parse("2026-10-20 14:13:36Z"),
        Err(InstantRefusal::Malformed { .. })
    ));
    let text = r#"{"stamp_tier":"WallOnly","observed_at_wall":"2026-10-20T19:43:36+05:30"}"#;
    assert!(
        serde_json::from_str::<Stamp>(text).is_err(),
        "an offset stamp is refused when read"
    );
    // Two instants a millisecond apart across midnight compare by time, and render back in UTC.
    let a = UtcInstant::parse("2026-10-19T23:59:59.999Z").expect("a");
    let b = UtcInstant::parse("2026-10-20T00:00:00Z").expect("b");
    assert!(a < b);
    assert_eq!(b.unix_ms() - a.unix_ms(), 1);
    assert_eq!(a.to_string(), "2026-10-19T23:59:59.999Z");
    assert_eq!(
        UtcInstant::parse("1970-01-01T00:00:00Z")
            .expect("epoch")
            .unix_ms(),
        0
    );
    assert_eq!(
        UtcInstant::parse("2024-02-29T12:00:00Z")
            .expect("leap day")
            .to_string(),
        "2024-02-29T12:00:00Z"
    );
}

#[test]
fn only_sequence_bearing_stamps_are_ordered() {
    let at = UtcInstant::parse("2026-10-20T14:00:00Z").expect("at");
    let earlier = Stamp::WallPlusSeq {
        ucrs_seq: 5,
        observed_at_wall: at,
    };
    let later = Stamp::WallPlusSeq {
        ucrs_seq: 6,
        observed_at_wall: UtcInstant::parse("2026-10-20T13:00:00Z").expect("t"),
    };
    // the sequence orders, even against the instants
    assert_eq!(earlier.precedes(&later), Some(true));
    assert_eq!(later.precedes(&earlier), Some(false));
    let claim = Stamp::GitCommitClaim {
        commit: "5ae5f0ad".into(),
        observed_at_wall: at,
    };
    let wall = Stamp::WallOnly {
        observed_at_wall: at,
    };
    let absent = Stamp::Absent {
        why: "pre-rule row without a commit".into(),
    };
    for other in [&earlier, &claim, &wall, &absent] {
        assert_eq!(claim.precedes(other), None);
        assert_eq!(wall.precedes(other), None);
        assert_eq!(absent.precedes(other), None);
    }
}

#[test]
fn a_witness_is_built_only_from_a_checked_configuration() {
    let bad = [
        TemporalConfig {
            drift_ppb: f64::NAN,
            ..stated()
        },
        TemporalConfig {
            drift_ppb: -1.0,
            ..stated()
        },
        TemporalConfig {
            temperature_lo_k: 0.0,
            ..stated()
        },
        TemporalConfig {
            temperature_lo_k: 320.0,
            ..stated()
        },
        TemporalConfig {
            temperature_hi_k: f64::INFINITY,
            ..stated()
        },
    ];
    for c in bad {
        assert!(
            matches!(
                TemporalWitness::from_config(c),
                Err(StampRefusal::Drift { .. } | StampRefusal::Temperature { .. })
            ),
            "{c:?}"
        );
    }
    assert!(TemporalWitness::from_config(stated()).is_ok());
}

#[test]
fn typed_stamps_strictly_increase_in_sequence_and_never_go_back_in_time() {
    let mut w = TemporalWitness::from_config(stated()).expect("stated configuration");
    let mut last: Option<Stamp> = None;
    for _ in 0..500 {
        let s = w.stamp_typed().expect("stamps");
        assert!(
            matches!(
                s,
                Stamp::UcrsTier2 {
                    credit_head_bits_q: None,
                    ..
                }
            ),
            "an empty ledger has no credit head: {s:?}"
        );
        if let Some(prev) = &last {
            assert_eq!(prev.precedes(&s), Some(true));
            assert_eq!(s.ucrs_seq(), prev.ucrs_seq().map(|q| q + 1));
            assert!(s.instant() >= prev.instant());
        }
        last = Some(s);
    }
    assert_eq!(last.and_then(|s| s.ucrs_seq()), Some(500));
}
