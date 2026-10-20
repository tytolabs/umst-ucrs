// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sheaf gluing computes the jump of each section: a section glues when its admissibility flag
//! holds and its margin is non-negative, so a negative margin is a jump that does not glue and no
//! label exempts a section.

use umst_ucrs::shared_types::design_sheaf::{
    sections_glue, spine_admissible_under_gluing, DesignSheafOverSpine, SheafSection,
};
use umst_ucrs::shared_types::frame_spine::{
    Frame, MaterialState, Spine, SpineTime, Vertebra, VertebraGateVerdict,
};
use umst_ucrs::shared_types::observation::UcrsObservedAt;

fn vertebra(t: SpineTime, admissible: bool, margin: f64) -> Vertebra {
    Vertebra {
        t,
        rho_ref: vec![0.0, 1.0],
        material: MaterialState::cured_service(),
        load: [0.0, -9.81, 0.0],
        gate: VertebraGateVerdict {
            admissible,
            h_notension: margin,
            verdict_label: "section".into(),
        },
        stamp: UcrsObservedAt::wall_only(),
    }
}

fn spine(vertebrae: Vec<Vertebra>) -> Spine {
    Spine {
        frame: Frame::default_negative_y(),
        vertebrae,
    }
}

#[test]
fn formwork_strike_with_negative_margin_is_refused_and_non_negative_margin_glues() {
    let refused = spine(vec![vertebra(SpineTime::origin(), true, -0.25)]);
    assert!(!spine_admissible_under_gluing(&refused));
    assert!(
        !DesignSheafOverSpine::<()>::from_spine(&refused)
            .gluing
            .sections_glue
    );
    let glued = spine(vec![vertebra(SpineTime::origin(), true, 0.25)]);
    assert!(spine_admissible_under_gluing(&glued));
    assert!(
        DesignSheafOverSpine::<()>::from_spine(&glued)
            .gluing
            .sections_glue
    );
}

#[test]
fn a_flag_without_margin_and_a_margin_without_flag_both_refuse() {
    assert!(!spine_admissible_under_gluing(&spine(vec![vertebra(
        SpineTime::service(),
        true,
        -1.0
    )])));
    assert!(!spine_admissible_under_gluing(&spine(vec![vertebra(
        SpineTime::service(),
        false,
        1.0
    )])));
}

#[test]
fn a_nan_margin_refuses() {
    assert!(!spine_admissible_under_gluing(&spine(vec![vertebra(
        SpineTime::service(),
        true,
        f64::NAN
    )])));
}

#[test]
fn one_bad_section_refuses_the_whole_cover() {
    let s = spine(vec![
        vertebra(SpineTime::service(), true, 1.0),
        vertebra(SpineTime::service(), true, -1e-9),
    ]);
    assert!(!spine_admissible_under_gluing(&s));
}

#[test]
fn sections_glue_reads_the_sections_it_is_given() {
    let ok = SheafSection {
        vertebra_label: "service".into(),
        admissible: true,
        margin: 0.0,
        verdict_label: "section".into(),
    };
    let bad = SheafSection {
        margin: -0.5,
        ..ok.clone()
    };
    assert!(sections_glue(&[ok.clone()]));
    assert!(!sections_glue(&[ok, bad]));
}
