//! Checking a signature over a digest with a certificate's public key: RSA
//! PKCS#1 v1.5 and ECDSA on P-256, the two key kinds Vitela signs with.

use der::asn1::ObjectIdentifier;
use der::Encode;
use p256::ecdsa::signature::hazmat::PrehashVerifier as _;
use rsa::pkcs8::DecodePublicKey as _;
use sha2::{Digest, Sha256, Sha384, Sha512};
use spki::SubjectPublicKeyInfoOwned;

use crate::DigestAlgorithm;

const RSA_ENCRYPTION: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
const SHA_256_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.11");
const SHA_384_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.12");
const SHA_512_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.13");
const ID_EC_PUBLIC_KEY: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
const ECDSA_WITH_SHA_256: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.2");
const ECDSA_WITH_SHA_384: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.3");
const ECDSA_WITH_SHA_512: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.4");
const PRIME_256_V1: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.3.1.7");
const ID_SHA_256: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.1");
const ID_SHA_384: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.2");
const ID_SHA_512: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.3");

/// Why a signature did not verify.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    /// The key or the algorithm is one this reader cannot check; the clause
    /// names it.
    Unsupported(String),
    /// The signature does not verify with the key.
    Mismatch,
}

/// The digest algorithm a CMS `digestAlgorithm` OID names.
pub(super) fn digest_algorithm(oid: ObjectIdentifier) -> Option<DigestAlgorithm> {
    match oid {
        ID_SHA_256 => Some(DigestAlgorithm::Sha256),
        ID_SHA_384 => Some(DigestAlgorithm::Sha384),
        ID_SHA_512 => Some(DigestAlgorithm::Sha512),
        _ => None,
    }
}

/// `bytes` hashed with `algorithm`.
pub(super) fn hash(algorithm: DigestAlgorithm, bytes: &[u8]) -> Vec<u8> {
    match algorithm {
        DigestAlgorithm::Sha256 => Sha256::digest(bytes).to_vec(),
        DigestAlgorithm::Sha384 => Sha384::digest(bytes).to_vec(),
        DigestAlgorithm::Sha512 => Sha512::digest(bytes).to_vec(),
    }
}

/// The digest a certificate signature algorithm hashes with, and whether
/// it is RSA (`true`) or ECDSA.
fn certificate_signature_algorithm(oid: ObjectIdentifier) -> Option<(DigestAlgorithm, bool)> {
    match oid {
        SHA_256_WITH_RSA => Some((DigestAlgorithm::Sha256, true)),
        SHA_384_WITH_RSA => Some((DigestAlgorithm::Sha384, true)),
        SHA_512_WITH_RSA => Some((DigestAlgorithm::Sha512, true)),
        ECDSA_WITH_SHA_256 => Some((DigestAlgorithm::Sha256, false)),
        ECDSA_WITH_SHA_384 => Some((DigestAlgorithm::Sha384, false)),
        ECDSA_WITH_SHA_512 => Some((DigestAlgorithm::Sha512, false)),
        _ => None,
    }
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
    match certificate_signature_algorithm(signature_algorithm) {
        Some((combined_digest, is_rsa)) => {
            if combined_digest != digest || is_rsa != is_rsa_key {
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
    let Some((digest, is_rsa)) = certificate_signature_algorithm(signature_algorithm) else {
        return Err(Failure::Unsupported(format!(
            "the certificate signature algorithm {signature_algorithm} is not supported"
        )));
    };
    if is_rsa != (issuer_key.algorithm.oid == RSA_ENCRYPTION) {
        return Err(Failure::Mismatch);
    }
    verify_prehash(issuer_key, digest, &hash(digest, tbs_der), signature)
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
            SHA_384_WITH_RSA,
            DigestAlgorithm::Sha256,
            &[0; 32],
            b"sig",
        );

        assert!(matches!(result, Err(Failure::Unsupported(_))));
    }

    #[test]
    fn digest_oids_map_to_their_algorithms() {
        assert_eq!(digest_algorithm(ID_SHA_384), Some(DigestAlgorithm::Sha384));
        // SHA-1 is not accepted.
        assert_eq!(
            digest_algorithm(ObjectIdentifier::new_unwrap("1.3.14.3.2.26")),
            None
        );
    }
}
