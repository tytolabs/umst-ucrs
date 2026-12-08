// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Integration tests for `FFU-2-EVIDENCE-RETURN` (`UMST_FFU.md §3.5, §9 row 4`).
//!
//! Verifies that every spine consumed by the clock unit (UCRS, Urge, forecasting scorer) receives
//! a stamped, origin-attested [`ClockEvidence`] row on each step, that removing the Urge (or
//! Forecast) writer causes the unit to refuse with [`ClockUnitRefusal::EmptyEvidenceReturn`], and
//! that unlicensed cold-wire origin fields refuse with [`ClockUnitRefusal::NotLicensed`].

use umst_ucrs::ffu_clock_unit::{
    ClockOriginWireRef, ClockUnit, ClockUnitRefusal, SpineEvidenceLog, SpineId,
};
use umst_ucrs::landauer;

fn setup_unit_with_three_spines() -> (ClockUnit, f64) {
    let temperature_k = 300.0;
    let budget_j = landauer::landauer_cost(20.0, temperature_k);
    let mut unit = ClockUnit::new(42, 10.0, temperature_k, budget_j, 8.0).expect("valid unit");
    unit.consume_spine(SpineId::Urge);
    unit.consume_spine(SpineId::Forecast);
    (unit, temperature_k)
}

#[test]
fn evidence_return_delivers_origin_stamped_rows_to_ucrs_urge_and_forecast() {
    let (mut unit, temperature_k) = setup_unit_with_three_spines();
    let obs_j = landauer::landauer_cost(1.0, temperature_k) * 2.0;
    unit.observe("chrony_nts_v1", Some(obs_j), 1.0)
        .expect("paid observation");

    let cands = unit
        .propose_candidates("peer_alpha", 1.0)
        .expect("candidates");
    let chosen = unit
        .select_by_cand_energy(&cands)
        .expect("strict descent")
        .clone();

    let ctx_digest = [0xABu8; 32];
    let wire_origin = ClockOriginWireRef::registered(ctx_digest);
    let mut ucrs_writer = SpineEvidenceLog::new(SpineId::Ucrs);
    let mut urge_writer = SpineEvidenceLog::new(SpineId::Urge);
    let mut forecast_writer = SpineEvidenceLog::new(SpineId::Forecast);

    let receipt = unit
        .clock_step_with_evidence_return(
            &chosen,
            wire_origin,
            Some(&mut ucrs_writer),
            Some(&mut urge_writer),
            Some(&mut forecast_writer),
        )
        .expect("all consumed spines wired");

    assert!(receipt.had_origin);
    assert_eq!(ucrs_writer.rows().len(), 1);
    assert_eq!(urge_writer.rows().len(), 1);
    assert_eq!(forecast_writer.rows().len(), 1);

    for (writer, expected_spine) in [
        (&ucrs_writer, SpineId::Ucrs),
        (&urge_writer, SpineId::Urge),
        (&forecast_writer, SpineId::Forecast),
    ] {
        let row = &writer.rows()[0];
        assert_eq!(row.spine, expected_spine);
        assert!(row.had_origin);
        assert_eq!(row.origin_ctx_digest, Some(ctx_digest));
    }
    assert!(unit.admissible_unit().is_ok());
}

#[test]
fn removing_urge_writer_makes_clock_unit_refuse() {
    let (mut unit, _) = setup_unit_with_three_spines();
    let before_desync = unit.therm.desync_energy_j;
    let cands = unit
        .propose_candidates("peer_alpha", 1.0)
        .expect("candidates");
    let chosen = unit
        .select_by_cand_energy(&cands)
        .expect("strict descent")
        .clone();

    let wire_origin = ClockOriginWireRef::registered([0x11u8; 32]);
    let mut ucrs_writer = SpineEvidenceLog::new(SpineId::Ucrs);
    let mut forecast_writer = SpineEvidenceLog::new(SpineId::Forecast);
    let urge_writer: Option<&mut SpineEvidenceLog> = None;

    let err = unit
        .clock_step_with_evidence_return(
            &chosen,
            wire_origin,
            Some(&mut ucrs_writer),
            urge_writer,
            Some(&mut forecast_writer),
        )
        .expect_err("missing Urge writer must refuse");

    assert_eq!(err, ClockUnitRefusal::EmptyEvidenceReturn(SpineId::Urge));
    assert_eq!(unit.therm.desync_energy_j, before_desync);
    assert!(ucrs_writer.is_empty());
    assert!(forecast_writer.is_empty());
}

#[test]
fn removing_forecast_writer_refuses_fm_evidence_return() {
    let (mut unit, _) = setup_unit_with_three_spines();
    let cands = unit
        .propose_candidates("peer_alpha", 1.0)
        .expect("candidates");
    let chosen = unit
        .select_by_cand_energy(&cands)
        .expect("strict descent")
        .clone();

    let wire_origin = ClockOriginWireRef::registered([0x22u8; 32]);
    let mut ucrs_writer = SpineEvidenceLog::new(SpineId::Ucrs);
    let mut urge_writer = SpineEvidenceLog::new(SpineId::Urge);
    let forecast_writer: Option<&mut SpineEvidenceLog> = None;

    let err = unit
        .clock_step_with_evidence_return(
            &chosen,
            wire_origin,
            Some(&mut ucrs_writer),
            Some(&mut urge_writer),
            forecast_writer,
        )
        .expect_err("missing Forecast writer must refuse");

    assert_eq!(
        err,
        ClockUnitRefusal::EmptyEvidenceReturn(SpineId::Forecast)
    );
}

#[test]
fn unlicensed_cold_wire_origin_refuses_evidence_return() {
    let (mut unit, _) = setup_unit_with_three_spines();
    let cands = unit
        .propose_candidates("peer_alpha", 1.0)
        .expect("candidates");
    let chosen = unit
        .select_by_cand_energy(&cands)
        .expect("strict descent")
        .clone();

    let mut ucrs_writer = SpineEvidenceLog::new(SpineId::Ucrs);
    let mut urge_writer = SpineEvidenceLog::new(SpineId::Urge);
    let mut forecast_writer = SpineEvidenceLog::new(SpineId::Forecast);

    for bad_origin in [
        ClockOriginWireRef::absent(),
        ClockOriginWireRef::unoriginated(),
        ClockOriginWireRef {
            had_origin: Some(true),
            origin_ctx_digest: None,
        },
    ] {
        let err = unit
            .clock_step_with_evidence_return(
                &chosen,
                bad_origin,
                Some(&mut ucrs_writer),
                Some(&mut urge_writer),
                Some(&mut forecast_writer),
            )
            .expect_err("unlicensed origin must refuse");
        assert_eq!(err, ClockUnitRefusal::NotLicensed);
    }
    assert!(ucrs_writer.is_empty());
    assert!(urge_writer.is_empty());
    assert!(forecast_writer.is_empty());
}
