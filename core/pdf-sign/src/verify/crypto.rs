//! Checking a signature over a digest with a certificate's public key: RSA
//! PKCS#1 v1.5 and ECDSA on P-256, the two key kinds Vitela signs with.

use der::asn1::ObjectIdentifier;
use der::Encode;
use p256::ecdsa::signature::hazmat::PrehashVerifier as _;
use rsa::pkcs8::DecodePublicKey as _;
use sha2::{Sha256, Sha384, Sha512};
use spki::SubjectPublicKeyInfoOwned;

use crate::cms::{digest, signing_algorithm_of};
use crate::oid::{ID_EC_PUBLIC_KEY, PRIME_256_V1, RSA_ENCRYPTION};
use crate::{DigestAlgorithm, SigningAlgorithm};

/// Why a signature did not verify.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    /// The key or the algorithm is one this reader cannot check; the clause
    /// names it.
    Unsupported(String),
    /// The signature does not verify with the key.
    Mismatch,
}

/// Whether `algorithm` signs with the kind of key `key` is.
fn fits_key(algorithm: SigningAlgorithm, key: &SubjectPublicKeyInfoOwned) -> bool {
    let is_rsa_key = key.algorithm.oid == RSA_ENCRYPTION;
    matches!(algorithm, SigningAlgorithm::RsaPkcs1v15(_)) == is_rsa_key
}

/// Checks a CMS signer's `signature` over `message` (the signed attributes,
/// or the document digest's input when there are none — here already
/// hashed as `prehash` with the signer's `digest`). `signature_algorithm`
/// is the signer info's own; a combined OID must agree with `digest`.
pub(super) fn verify_cms_signature(
    key: &SubjectPublicKeyInfoOwned,
    signature_algorithm: ObjectIdentifier,
    digest: DigestAlgorithm,
    prehash: &[u8],
    signature: &[u8],
) -> Result<(), Failure> {
    let is_rsa_key = key.algorithm.oid == RSA_ENCRYPTION;
    match signing_algorithm_of(signature_algorithm) {
        Some(algorithm) => {
            if algorithm.digest_algorithm() != digest || !fits_key(algorithm, key) {
                return Err(Failure::Unsupported(format!(
                    "the signature algorithm {signature_algorithm} does not match the signer's \
                     digest or key"
                )));
            }
        }
        None if signature_algorithm == RSA_ENCRYPTION && is_rsa_key => {}
        None if signature_algorithm == ID_EC_PUBLIC_KEY && !is_rsa_key => {}
        None => {
            return Err(Failure::Unsupported(format!(
                "the signature algorithm {signature_algorithm} is not supported"
            )))
        }
    }
    verify_prehash(key, digest, prehash, signature)
}

/// Checks that `issuer_key` signed a certificate whose to-be-signed part
/// is `tbs_der`, with `signature_algorithm`.
pub(super) fn verify_certificate_signature(
    issuer_key: &SubjectPublicKeyInfoOwned,
    signature_algorithm: ObjectIdentifier,
    tbs_der: &[u8],
    signature: &[u8],
) -> Result<(), Failure> {
    let Some(algorithm) = signing_algorithm_of(signature_algorithm) else {
        return Err(Failure::Unsupported(format!(
            "the certificate signature algorithm {signature_algorithm} is not supported"
        )));
    };
    if !fits_key(algorithm, issuer_key) {
        return Err(Failure::Mismatch);
    }
    let algorithm = algorithm.digest_algorithm();
    verify_prehash(
        issuer_key,
        algorithm,
        &digest(algorithm, tbs_der),
        signature,
    )
}

fn verify_prehash(
    key: &SubjectPublicKeyInfoOwned,
    digest: DigestAlgorithm,
    prehash: &[u8],
    signature: &[u8],
) -> Result<(), Failure> {
    match key.algorithm.oid {
        RSA_ENCRYPTION => verify_rsa(key, digest, prehash, signature),
        ID_EC_PUBLIC_KEY => verify_p256(key, prehash, signature),
        other => Err(Failure::Unsupported(format!(
            "the public key algorithm {other} is not supported"
        ))),
    }
}

fn verify_rsa(
    key: &SubjectPublicKeyInfoOwned,
    digest: DigestAlgorithm,
    prehash: &[u8],
    signature: &[u8],
) -> Result<(), Failure> {
    let der = key
        .to_der()
        .map_err(|_| Failure::Unsupported("the RSA public key could not be read".to_owned()))?;
    let key = rsa::RsaPublicKey::from_public_key_der(&der)
        .map_err(|_| Failure::Unsupported("the RSA public key could not be read".to_owned()))?;
    let scheme = match digest {
        DigestAlgorithm::Sha256 => rsa::Pkcs1v15Sign::new::<Sha256>(),
        DigestAlgorithm::Sha384 => rsa::Pkcs1v15Sign::new::<Sha384>(),
        DigestAlgorithm::Sha512 => rsa::Pkcs1v15Sign::new::<Sha512>(),
    };
    key.verify(scheme, prehash, signature)
        .map_err(|_| Failure::Mismatch)
}

fn verify_p256(
    key: &SubjectPublicKeyInfoOwned,
    prehash: &[u8],
    signature: &[u8],
) -> Result<(), Failure> {
    let curve = key
        .algorithm
        .parameters
        .as_ref()
        .and_then(|parameters| parameters.decode_as::<ObjectIdentifier>().ok());
    if curve != Some(PRIME_256_V1) {
        return Err(Failure::Unsupported(match curve {
            Some(curve) => format!("the elliptic curve {curve} is not supported"),
            None => "the elliptic curve is not named".to_owned(),
        }));
    }
    let point = key.subject_public_key.raw_bytes();
    let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(point)
        .map_err(|_| Failure::Unsupported("the P-256 public key could not be read".to_owned()))?;
    let signature = p256::ecdsa::Signature::from_der(signature).map_err(|_| Failure::Mismatch)?;
    key.verify_prehash(prehash, &signature)
        .map_err(|_| Failure::Mismatch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use der::{asn1::BitString, Any};
    use spki::AlgorithmIdentifierOwned;

    use crate::oid::{ECDSA_WITH_SHA_256, SHA_384_WITH_RSA_ENCRYPTION};

    fn key(oid: ObjectIdentifier, parameters: Option<Any>) -> SubjectPublicKeyInfoOwned {
        SubjectPublicKeyInfoOwned {
            algorithm: AlgorithmIdentifierOwned { oid, parameters },
            subject_public_key: BitString::from_bytes(&[4, 1, 2]).expect("bits"),
        }
    }

    #[test]
    fn an_unknown_key_algorithm_is_unsupported_not_a_panic() {
        let ed25519 = key(ObjectIdentifier::new_unwrap("1.3.101.112"), None);

        let result = verify_certificate_signature(&ed25519, ECDSA_WITH_SHA_256, b"tbs", b"sig");

        assert!(matches!(result, Err(Failure::Unsupported(_))));
    }

    #[test]
    fn a_curve_other_than_p256_is_unsupported() {
        let p384 = key(
            ID_EC_PUBLIC_KEY,
            Some(Any::encode_from(&ObjectIdentifier::new_unwrap("1.3.132.0.34")).expect("Any")),
        );

        let result = verify_cms_signature(
            &p384,
            ECDSA_WITH_SHA_256,
            DigestAlgorithm::Sha256,
            &[0; 32],
            b"sig",
        );

        assert!(matches!(result, Err(Failure::Unsupported(_))));
    }

    #[test]
    fn rsassa_pss_is_unsupported() {
        let rsa = key(RSA_ENCRYPTION, Some(Any::null()));

        let result = verify_cms_signature(
            &rsa,
            ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.10"),
            DigestAlgorithm::Sha256,
            &[0; 32],
            b"sig",
        );

        assert!(matches!(result, Err(Failure::Unsupported(_))));
    }

    #[test]
    fn a_combined_algorithm_disagreeing_with_the_digest_is_refused() {
        let rsa = key(RSA_ENCRYPTION, Some(Any::null()));

        let result = verify_cms_signature(
            &rsa,
            SHA_384_WITH_RSA_ENCRYPTION,
            DigestAlgorithm::Sha256,
            &[0; 32],
            b"sig",
        );

        let Err(Failure::Unsupported(reason)) = result else {
            panic!("expected an unsupported signature, got {result:?}");
        };
        assert_eq!(
            reason,
            format!(
                "the signature algorithm {SHA_384_WITH_RSA_ENCRYPTION} does not match the signer's digest or key"
            )
        );
    }
}
