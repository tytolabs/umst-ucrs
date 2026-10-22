// SPDX-FileCopyrightText: 2026 Santhosh Shyamsundar and Santosh Prabhu Shenbagamoorthy
// SPDX-License-Identifier: AGPL-3.0-or-later
//! A clock reading cannot go back. The stamp of a temporal witness takes its clock reading as an argument, so the
//! refusal of a clock that went back is testable: a reading earlier than the last stamp is a typed `ClockWentBack` that leaves the witness as it was, and
//! an equal or later reading advances the sequence.

use umst_ucrs::observation::TemporalWitness;
use umst_ucrs::stamp::{StampRefusal, TemporalConfig, UtcInstant};

fn witness() -> TemporalWitness {
    TemporalWitness::from_config(TemporalConfig {
        peer_id: 7,
        drift_ppb: 10.0,
        temperature_lo_k: 290.0,
        temperature_hi_k: 310.0,
    })
    .unwrap_or_else(|e| panic!("a stated configuration: {e}"))
}

fn at(ms: i64) -> UtcInstant {
    UtcInstant::from_unix_ms(ms)
}

#[test]
fn a_reading_earlier_than_the_last_stamp_is_refused_and_leaves_the_witness_unchanged() {
    let mut w = witness();
    let first = w
        .stamp_typed_at(at(1_000))
        .unwrap_or_else(|e| panic!("the first stamp: {e}"));
    assert_eq!(first.ucrs_seq(), Some(1));
    assert_eq!(
        w.stamp_typed_at(at(999)).err(),
        Some(StampRefusal::ClockWentBack {
            last: at(1_000),
            now: at(999)
        })
    );
    let next = w
        .stamp_typed_at(at(1_001))
        .unwrap_or_else(|e| panic!("a later reading: {e}"));
    assert_eq!(
        next.ucrs_seq(),
        Some(2),
        "the refused stamp took no sequence number"
    );
    assert_eq!(next.instant(), Some(at(1_001)));
}

#[test]
fn an_equal_or_later_reading_advances_the_sequence() {
    let mut w = witness();
    let readings = [1_000, 1_000, 1_001, 5_000];
    for (i, ms) in readings.into_iter().enumerate() {
        let stamp = w
            .stamp_typed_at(at(ms))
            .unwrap_or_else(|e| panic!("reading {ms}: {e}"));
        assert_eq!(stamp.ucrs_seq(), u64::try_from(i + 1).ok());
        assert_eq!(stamp.instant(), Some(at(ms)));
    }
}

#[test]
fn the_wall_clock_stamp_reads_the_clock_once_and_goes_through_the_same_guard() {
    let mut w = witness();
    let far_future = w
        .stamp_typed_at(at(i64::MAX / 2))
        .unwrap_or_else(|e| panic!("a far reading: {e}"));
    assert_eq!(far_future.ucrs_seq(), Some(1));
    assert!(
        matches!(w.stamp_typed(), Err(StampRefusal::ClockWentBack { .. })),
        "the real clock reads before a stamp taken far in the future"
    );
}

#[test]
fn the_wall_clock_stamp_carries_the_instant_of_the_system_clock() {
    let first = witness()
        .stamp_typed()
        .unwrap_or_else(|e| panic!("a stamp at the wall clock: {e}"));
    // 2023-11-14 in Unix milliseconds: a system clock reading earlier than this is not the present
    assert!(first.instant() > Some(at(1_700_000_000_000)), "{first:?}");
}
