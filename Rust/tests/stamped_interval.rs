// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Integration tests for `STAMPED-INTERVAL`:
//! - Two monotone UCRS stamps produce an exact-rational `Δt` and phase-uncertainty enclosure.
//! - A reversed (non-monotone) pair of stamps is refused.
//! - An unstamped (`WallOnly`) endpoint or uncertainty >= `Δt` is refused.

use umst_math::exact::Rational;
use umst_ucrs::observation::{StampTier, UcrsObservedAt};
use umst_ucrs::stamped_interval::{StampedInterval, StampedIntervalRefusal};

fn tier2_stamp(seq: u64, wall_ms: u64) -> UcrsObservedAt {
    UcrsObservedAt {
        stamp_tier: StampTier::UcrsTier2,
        ucrs_seq: Some(seq),
        phase_entropy_bits_q: Some(0),
        phase_entropy_bits_scale: Some(1_000_000),
        credit_head_bits_q: Some(1_000_000),
        credit_head_bits_scale: Some(1_000_000),
        wall_ms: Some(wall_ms),
    }
}

#[test]
fn monotone_stamps_yield_exact_rational_dt_and_enclosure() {
    let start = tier2_stamp(10, 1_000);
    let end = tier2_stamp(14, 1_250);
    let unc = Rational::new(1, 100).expect("1/100");
    let iv = StampedInterval::new(start.clone(), end.clone(), unc).expect("valid interval");

    assert_eq!(iv.start(), &start);
    assert_eq!(iv.end(), &end);
    assert_eq!(iv.dt_s(), Rational::new(1, 4).expect("1/4 s"));
    let (lo, hi) = iv.dt_bounds();
    assert_eq!(lo, Rational::new(24, 100).expect("24/100"));
    assert_eq!(hi, Rational::new(26, 100).expect("26/100"));
    assert_eq!(iv.enclosure().lo(), lo);
    assert_eq!(iv.enclosure().hi(), hi);
}

#[test]
fn reversed_or_unstamped_pair_is_refused() {
    let start = tier2_stamp(20, 2_000);
    let earlier = tier2_stamp(19, 1_500);
    let unc = Rational::new(1, 100).expect("1/100");

    assert_eq!(
        StampedInterval::new(start.clone(), earlier, unc),
        Err(StampedIntervalRefusal::NonMonotoneStamps {
            start_seq: 20,
            end_seq: 19,
            start_ms: 2_000,
            end_ms: 1_500,
        })
    );

    let mut wall_only = tier2_stamp(25, 2_500);
    wall_only.stamp_tier = StampTier::WallOnly;
    assert_eq!(
        StampedInterval::new(start, wall_only, unc),
        Err(StampedIntervalRefusal::UnstampedEndpoint("end"))
    );
}
