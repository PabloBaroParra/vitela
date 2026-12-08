//! The object identifiers the signer (`cms`) and the reader (`verify`)
//! share: one list, so writing and checking a signature name the same
//! algorithms.

use der::asn1::ObjectIdentifier;

/// CMS `id-data` content type.
pub(crate) const ID_DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.1");
/// CMS `id-signedData` content type.
pub(crate) const ID_SIGNED_DATA: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.2");
/// CMS `contentType` signed attribute.
pub(crate) const ID_CONTENT_TYPE: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.3");
/// CMS `messageDigest` signed attribute.
pub(crate) const ID_MESSAGE_DIGEST: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.4");
/// CMS `signingTime` signed attribute.
pub(crate) const ID_SIGNING_TIME: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.5");

/// SHA-256 digest.
pub(crate) const ID_SHA_256: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.1");
/// SHA-384 digest.
pub(crate) const ID_SHA_384: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.2");
/// SHA-512 digest.
pub(crate) const ID_SHA_512: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.3");

/// RSA PKCS#1 v1.5 with SHA-256.
pub(crate) const SHA_256_WITH_RSA_ENCRYPTION: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.11");
/// RSA PKCS#1 v1.5 with SHA-384.
pub(crate) const SHA_384_WITH_RSA_ENCRYPTION: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.12");
/// RSA PKCS#1 v1.5 with SHA-512.
pub(crate) const SHA_512_WITH_RSA_ENCRYPTION: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.13");
/// ECDSA with SHA-256.
pub(crate) const ECDSA_WITH_SHA_256: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.2");
/// ECDSA with SHA-384.
pub(crate) const ECDSA_WITH_SHA_384: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.3");
/// ECDSA with SHA-512.
pub(crate) const ECDSA_WITH_SHA_512: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.4");

/// An RSA public key.
pub(crate) const RSA_ENCRYPTION: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
/// An elliptic-curve public key.
pub(crate) const ID_EC_PUBLIC_KEY: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
/// The P-256 curve.
pub(crate) const PRIME_256_V1: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.10045.3.1.7");

/// `commonName` in an X.509 name.
pub(crate) const ID_AT_COMMON_NAME: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.4.3");
/// The `subjectKeyIdentifier` certificate extension.
pub(crate) const ID_CE_SUBJECT_KEY_IDENTIFIER: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("2.5.29.14");
/// The `keyUsage` certificate extension.
pub(crate) const ID_CE_KEY_USAGE: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.15");
/// The `basicConstraints` certificate extension.
pub(crate) const ID_CE_BASIC_CONSTRAINTS: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("2.5.29.19");
/// The `extendedKeyUsage` certificate extension.
pub(crate) const ID_CE_EXT_KEY_USAGE: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.37");
/// The `authorityKeyIdentifier` certificate extension.
pub(crate) const ID_CE_AUTHORITY_KEY_IDENTIFIER: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("2.5.29.35");

/// The `subjectAltName` certificate extension.
pub(crate) const ID_CE_SUBJECT_ALT_NAME: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("2.5.29.17");
/// The `certificatePolicies` certificate extension.
pub(crate) const ID_CE_CERTIFICATE_POLICIES: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("2.5.29.32");
/// The `policyMappings` certificate extension.
pub(crate) const ID_CE_POLICY_MAPPINGS: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("2.5.29.33");
/// The `policyConstraints` certificate extension.
pub(crate) const ID_CE_POLICY_CONSTRAINTS: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("2.5.29.36");
/// The `inhibitAnyPolicy` certificate extension.
pub(crate) const ID_CE_INHIBIT_ANY_POLICY: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("2.5.29.54");

/// `anyExtendedKeyUsage`: any purpose.
pub(crate) const ANY_EXTENDED_KEY_USAGE: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("2.5.29.37.0");
/// `id-kp-emailProtection` (S/MIME), which document signers commonly carry.
pub(crate) const ID_KP_EMAIL_PROTECTION: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.3.6.1.5.5.7.3.4");
/// `id-kp-documentSigning` (RFC 9336).
pub(crate) const ID_KP_DOCUMENT_SIGNING: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.3.6.1.5.5.7.3.36");
/// Adobe Authentic Documents Trust (AATL) document signing.
pub(crate) const ADOBE_AUTHENTIC_DOCUMENTS_TRUST: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.113583.1.1.5");
/// Microsoft document signing.
pub(crate) const MICROSOFT_DOCUMENT_SIGNING: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.3.6.1.4.1.311.10.3.12");
