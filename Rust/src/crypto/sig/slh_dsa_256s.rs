// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later
//! SLH-DSA-256s hook — PQClean **SPHINCS+-SHA2-256s-simple** (`pqcrypto-sphincsplus`).

use pqcrypto_sphincsplus::sphincssha2256ssimple::{self};
use pqcrypto_traits::sign::{
    DetachedSignature as DetSigTrait, PublicKey as SignPk, SecretKey as SignSk,
};

/// SLH-DSA-256s (SPHINCS+ SHA2-256s) signature-specific errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SigError {
    #[error("malformed SLH-DSA-256s input")]
    MalformedInput,
    #[error("SLH-DSA-256s verification failed")]
    Invalid,
}

pub fn sign(msg: &[u8], sk: &[u8], pk: &[u8]) -> Result<Vec<u8>, SigError> {
    let sk = SignSk::from_bytes(sk).map_err(|_| SigError::MalformedInput)?;
    let pk = SignPk::from_bytes(pk).map_err(|_| SigError::MalformedInput)?;
    let sig = sphincssha2256ssimple::detached_sign(msg, &sk);
    sphincssha2256ssimple::verify_detached_signature(&sig, msg, &pk)
        .map_err(|_| SigError::Invalid)?;
    Ok(DetSigTrait::as_bytes(&sig).to_vec())
}

/// Random SLH-DSA-256s (SPHINCS+ SHA2-256s-simple) keypair bytes.
#[must_use]
pub fn keypair_bytes() -> (Vec<u8>, Vec<u8>) {
    let (pk, sk) = sphincssha2256ssimple::keypair();
    (
        SignPk::as_bytes(&pk).to_vec(),
        SignSk::as_bytes(&sk).to_vec(),
    )
}

pub fn verify(sig: &[u8], msg: &[u8], pk: &[u8]) -> Result<(), SigError> {
    if pk.len() != sphincssha2256ssimple::public_key_bytes()
        || sig.len() != sphincssha2256ssimple::signature_bytes()
    {
        return Err(SigError::MalformedInput);
    }
    let pk = SignPk::from_bytes(pk).map_err(|_| SigError::MalformedInput)?;
    let sig = DetSigTrait::from_bytes(sig).map_err(|_| SigError::MalformedInput)?;
    sphincssha2256ssimple::verify_detached_signature(&sig, msg, &pk).map_err(|_| SigError::Invalid)
}
