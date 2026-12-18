// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! HLC sidecar laws tests.

use umst_ucrs::hlc::{receive, tick, Hlc, HlcRefusal, HlcSkewBound, NodeClockPosture};

#[test]
fn tick_is_strictly_increasing_and_receive_dominates_both_within_skew_bound() {
    let bound = HlcSkewBound { max_skew_ms: 500 };
    let mut cur = Hlc::new(1_000, 0);

    // Local wall readings including regressions, ties, and jumps.
    let walls = [1_000_i64, 999, 1_000, 1_050, 1_020, 1_050, 2_000];
    let mut max_wall_seen = cur.wall_ms;
    for &w in &walls {
        max_wall_seen = max_wall_seen.max(w);
        let next = tick(cur, w).expect("tick succeeds");
        assert!(next > cur, "tick must be strictly increasing");
        assert!(next.wall_ms <= max_wall_seen + i64::try_from(bound.max_skew_ms).expect("i64"));
        cur = next;
    }

    // Receive from remotes within skew bound dominates both local and remote.
    let remotes = [
        (Hlc::new(1_900, 7), 2_000_i64),
        (Hlc::new(2_000, 9), 2_000_i64),
        (Hlc::new(2_400, 3), 2_000_i64),
        (Hlc::new(2_400, 5), 2_100_i64),
    ];
    for &(remote, local_w) in &remotes {
        max_wall_seen = max_wall_seen.max(local_w).max(remote.wall_ms);
        let merged = receive(cur, remote, local_w, bound).expect("within skew bound");
        assert!(merged > cur, "receive must dominate last local HLC");
        assert!(merged > remote, "receive must dominate remote HLC");
        assert!(
            merged.wall_ms <= max_wall_seen,
            "receive wall_ms stays within largest wall reading seen"
        );
        cur = merged;
    }
}

#[test]
fn skewed_remote_is_refused_and_posture_records_measured_offset() {
    let bound = HlcSkewBound { max_skew_ms: 500 };
    let local = Hlc::new(10_000, 1);
    let skewed = Hlc::new(10_501, 0);

    let err = receive(local, skewed, 10_000, bound);
    assert_eq!(
        err,
        Err(HlcRefusal::ClockSkewBeyondBound {
            remote_wall_ms: 10_501,
            local_wall_ms: 10_000,
            bound_ms: 500,
        })
    );

    let mut posture = NodeClockPosture::new();
    assert!(posture.is_empty());
    posture.record_offset("node-remote", 10_501, 10_000);
    assert_eq!(posture.len(), 1);
    assert_eq!(posture.offset_ms("node-remote"), Some(501));
}

#[test]
fn census_no_function_maps_hlc_into_ucrs_seq() {
    let hlc_src = include_str!("../src/hlc.rs");
    assert!(
        !hlc_src.contains("impl From<Hlc> for u64"),
        "Hlc must never convert to ucrs_seq"
    );
    assert!(
        !hlc_src.contains("-> u64"),
        "hlc.rs must not expose a function mapping Hlc into a ucrs_seq u64"
    );
}
