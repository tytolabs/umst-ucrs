// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later
//! Round-trip and negative tests for Category 5 PQ signatures (`ML-DSA-87`, `SLH-DSA-256s`).

use umst_ucrs::crypto::sig::{ml_dsa_87, slh_dsa_256s};

#[test]
fn ml_dsa_87_roundtrip_and_reject() {
    let (pk, sk) = ml_dsa_87::keypair_bytes();
    let msg = b"umst-cat5-ml-dsa-87-roundtrip";
    let sig = ml_dsa_87::sign(msg, &sk, &pk).expect("ml_dsa_87 sign");
    ml_dsa_87::verify(&sig, msg, &pk).expect("ml_dsa_87 verify");
    assert_eq!(
        ml_dsa_87::verify(&sig, b"tampered", &pk),
        Err(ml_dsa_87::SigError::Invalid)
    );
    assert_eq!(
        ml_dsa_87::verify(&sig[..sig.len() - 1], msg, &pk),
        Err(ml_dsa_87::SigError::MalformedInput)
    );
}

#[test]
fn slh_dsa_256s_roundtrip_and_reject() {
    let (pk, sk) = slh_dsa_256s::keypair_bytes();
    let msg = b"umst-cat5-slh-dsa-256s-roundtrip";
    let sig = slh_dsa_256s::sign(msg, &sk, &pk).expect("slh_dsa_256s sign");
    slh_dsa_256s::verify(&sig, msg, &pk).expect("slh_dsa_256s verify");
    assert_eq!(
        slh_dsa_256s::verify(&sig, b"tampered", &pk),
        Err(slh_dsa_256s::SigError::Invalid)
    );
    assert_eq!(
        slh_dsa_256s::verify(&sig[..sig.len() - 1], msg, &pk),
        Err(slh_dsa_256s::SigError::MalformedInput)
    );
}
