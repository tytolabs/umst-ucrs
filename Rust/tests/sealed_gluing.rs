// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Sealed gluing: verifies `sections_glue_sealed` and `sealed_gluing_witness` refuse unsealed
//! sections even when admissible with positive margin, and glue only when every section carries a
//! passing seal check.

use umst_ucrs::design_sheaf::{sealed_gluing_witness, sections_glue_sealed, SheafSection};

fn admissible_section(label: &str) -> SheafSection {
    SheafSection {
        vertebra_label: label.to_owned(),
        admissible: true,
        margin: 1.0,
        verdict_label: "ADMITTED".to_owned(),
    }
}

#[test]
fn unsealed_section_fails_to_glue_while_sealed_section_glues() {
    let sections = vec![admissible_section("v0"), admissible_section("v1")];
    assert!(
        !sections_glue_sealed(&sections, |s| s.vertebra_label == "v0"),
        "unsealed vertebra v1 must fail sealed gluing"
    );
    let unsealed_witness = sealed_gluing_witness(&sections, |_| false);
    assert!(!unsealed_witness.sections_glue());

    assert!(
        sections_glue_sealed(&sections, |_| true),
        "all sealed admissible vertebrae must glue"
    );
    let sealed_witness = sealed_gluing_witness(&sections, |_| true);
    assert!(sealed_witness.sections_glue());
    assert_eq!(sealed_witness.conservation_axiom, "d∘d=0");
}
