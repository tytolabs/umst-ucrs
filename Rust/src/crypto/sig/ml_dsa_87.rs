// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later
//! ML-DSA-87 engineering lane — PQClean **Dilithium5** (`pqcrypto-dilithium`).
//!
//! NIST FIPS 204 Category 5 parameter class maps to Dilithium5 in PQClean (`ML-DSA-87` slice naming).

use pqcrypto_dilithium::dilithium5::{self};
use pqcrypto_traits::sign::{
    DetachedSignature as DetSigTrait, PublicKey as SignPk, SecretKey as SignSk,
};

/// ML-DSA-87 (Dilithium5) signature-specific errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SigError {
    #[error("malformed ML-DSA-87 input")]
    MalformedInput,
    #[error("ML-DSA-87 verification failed")]
    Invalid,
}

/// Detached-sign `msg` with secret key; `pk` must be the matching public key (pair-wise consistency).
pub fn sign(msg: &[u8], sk: &[u8], pk: &[u8]) -> Result<Vec<u8>, SigError> {
    let sk = SignSk::from_bytes(sk).map_err(|_| SigError::MalformedInput)?;
    let pk = SignPk::from_bytes(pk).map_err(|_| SigError::MalformedInput)?;
    let sig = dilithium5::detached_sign(msg, &sk);
    dilithium5::verify_detached_signature(&sig, msg, &pk).map_err(|_| SigError::Invalid)?;
    Ok(DetSigTrait::as_bytes(&sig).to_vec())
}

/// Random ML-DSA-87 (Dilithium5) keypair bytes.
#[must_use]
pub fn keypair_bytes() -> (Vec<u8>, Vec<u8>) {
    let (pk, sk) = dilithium5::keypair();
    (
        SignPk::as_bytes(&pk).to_vec(),
        SignSk::as_bytes(&sk).to_vec(),
    )
}

pub fn verify(sig: &[u8], msg: &[u8], pk: &[u8]) -> Result<(), SigError> {
    if pk.len() != dilithium5::public_key_bytes() || sig.len() != dilithium5::signature_bytes() {
        return Err(SigError::MalformedInput);
    }
    let pk = SignPk::from_bytes(pk).map_err(|_| SigError::MalformedInput)?;
    let sig = DetSigTrait::from_bytes(sig).map_err(|_| SigError::MalformedInput)?;
    dilithium5::verify_detached_signature(&sig, msg, &pk).map_err(|_| SigError::Invalid)
}
