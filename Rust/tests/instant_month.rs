// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Instant month tests for `UtcInstant`.

use umst_ucrs::stamp::UtcInstant;

#[test]
fn month_turns_at_midnight_utc_and_leap_day_is_in_february() {
    let before = UtcInstant::parse("2026-01-31T23:59:59.999Z").expect("valid");
    let at_midnight = UtcInstant::parse("2026-02-01T00:00:00Z").expect("valid");
    assert_eq!(before.calendar_month_utc(), (2026, 1));
    assert_eq!(at_midnight.calendar_month_utc(), (2026, 2));

    let leap_day = UtcInstant::parse("2024-02-29T12:34:56Z").expect("leap day");
    let after_leap = UtcInstant::parse("2024-03-01T00:00:00Z").expect("march 1");
    assert_eq!(leap_day.calendar_month_utc(), (2024, 2));
    assert_eq!(after_leap.calendar_month_utc(), (2024, 3));
}

#[test]
fn pre_epoch_instants_and_all_twelve_months_read_back() {
    let pre_epoch_dec = UtcInstant::from_unix_ms(-1);
    assert_eq!(pre_epoch_dec.calendar_month_utc(), (1969, 12));

    let pre_epoch_leap = UtcInstant::parse("1968-02-29T00:00:00Z").expect("1968 leap");
    assert_eq!(pre_epoch_leap.calendar_month_utc(), (1968, 2));

    for month in 1_u8..=12 {
        let iso = format!("2025-{month:02}-15T00:00:00Z");
        let inst = UtcInstant::parse(&iso).expect("valid month");
        assert_eq!(inst.calendar_month_utc(), (2025, month));
    }
}
