//! Real NIST-standardized Post-Quantum Cryptography (FIPS 203 & FIPS 204),
//! classical-hybrid authenticated encryption (X25519 + ML-KEM-768 + HKDF-SHA256 + AES-256-GCM),
//! quantum-resistant digests (SHA3-256 / SHA3-512 / SHA-256), constant-time checks,
//! and PBKDF2-HMAC-SHA256 credential hashing.

use aes_gcm::aead::{Aead, KeyInit as AeadKeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use hkdf::Hkdf;
use ml_dsa::{
    EncodedSignature, EncodedVerifyingKey, Keypair as _, MlDsa44, MlDsa65, MlDsa87, MlDsaParams,
    Seed as DsaSeed, Signature as DsaSignature, SigningKey as DsaSigningKey,
    VerifyingKey as DsaVerifyingKey,
};
use ml_kem::kem::{Decapsulate, Encapsulate, KeyExport as KemKeyExport};
use ml_kem::{
    Ciphertext as KemCiphertext, DecapsulationKey, EncapsulationKey, MlKem512, MlKem768,
    MlKem1024, Seed as KemSeed,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use sha3::{Sha3_256, Sha3_512};
use subtle::ConstantTimeEq;
use x25519_dalek::{EphemeralSecret, PublicKey as X25519PublicKey, StaticSecret as X25519StaticSecret};
use zeroize::Zeroizing;

const HYBRID_ENVELOPE_VERSION: &str = "nexus-pqc-hybrid-v1";
const HYBRID_ENVELOPE_ALG: &str = "X25519+ML-KEM-768+HKDF-SHA256+AES-256-GCM";
const HYBRID_HKDF_SALT: &[u8] = b"nexus-pqc-hybrid-v1-salt";
const HYBRID_HKDF_INFO_PREFIX: &[u8] = b"nexus-pqc-hybrid-v1:aes-256-gcm-key";
const SIGNED_ENVELOPE_VERSION: &str = "nexus-pqc-sig-v1";
const PBKDF2_ITERATIONS: u32 = 100_000;

/// NIST FIPS 203 ML-KEM parameter sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KemAlgorithm {
    #[serde(rename = "ML-KEM-512")]
    MlKem512,
    #[serde(rename = "ML-KEM-768")]
    MlKem768,
    #[serde(rename = "ML-KEM-1024")]
    MlKem1024,
}

impl KemAlgorithm {
    pub fn parse(raw: &str) -> Option<Self> {
        let norm = raw.trim().to_ascii_lowercase().replace(['_', ' '], "-");
        match norm.as_str() {
            "ml-kem-512" | "mlkem512" | "kyber512" | "512" => Some(Self::MlKem512),
            "ml-kem-768" | "mlkem768" | "kyber768" | "768" | "default" => Some(Self::MlKem768),
            "ml-kem-1024" | "mlkem1024" | "kyber1024" | "1024" => Some(Self::MlKem1024),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MlKem512 => "ML-KEM-512",
            Self::MlKem768 => "ML-KEM-768",
            Self::MlKem1024 => "ML-KEM-1024",
        }
    }

    pub const fn nist_category(self) -> u8 {
        match self {
            Self::MlKem512 => 1,
            Self::MlKem768 => 3,
            Self::MlKem1024 => 5,
        }
    }
}

/// NIST FIPS 204 ML-DSA parameter sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DsaAlgorithm {
    #[serde(rename = "ML-DSA-44")]
    MlDsa44,
    #[serde(rename = "ML-DSA-65")]
    MlDsa65,
    #[serde(rename = "ML-DSA-87")]
    MlDsa87,
}

impl DsaAlgorithm {
    pub fn parse(raw: &str) -> Option<Self> {
        let norm = raw.trim().to_ascii_lowercase().replace(['_', ' '], "-");
        match norm.as_str() {
            "ml-dsa-44" | "mldsa44" | "dilithium2" | "44" => Some(Self::MlDsa44),
            "ml-dsa-65" | "mldsa65" | "dilithium3" | "65" | "default" => Some(Self::MlDsa65),
            "ml-dsa-87" | "mldsa87" | "dilithium5" | "87" => Some(Self::MlDsa87),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MlDsa44 => "ML-DSA-44",
            Self::MlDsa65 => "ML-DSA-65",
            Self::MlDsa87 => "ML-DSA-87",
        }
    }

    pub const fn nist_category(self) -> u8 {
        match self {
            Self::MlDsa44 => 2,
            Self::MlDsa65 => 3,
            Self::MlDsa87 => 5,
        }
    }
}

/// Quantum-safe and standard cryptographic hash functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HashAlgorithm {
    #[serde(rename = "SHA3-256")]
    Sha3_256,
    #[serde(rename = "SHA3-512")]
    Sha3_512,
    #[serde(rename = "SHA-256")]
    Sha256,
}

impl HashAlgorithm {
    pub fn parse(raw: &str) -> Option<Self> {
        let norm = raw.trim().to_ascii_lowercase().replace(['_', ' '], "-");
        match norm.as_str() {
            "sha3-256" | "sha3" | "keccak256" => Some(Self::Sha3_256),
            "sha3-512" | "sha512" => Some(Self::Sha3_512),
            "sha-256" | "sha256" => Some(Self::Sha256),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sha3_256 => "SHA3-256",
            Self::Sha3_512 => "SHA3-512",
            Self::Sha256 => "SHA-256",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KemKeypair {
    pub algorithm: KemAlgorithm,
    pub standard: String,
    pub nist_category: u8,
    pub encapsulation_key_b64: String,
    pub seed_b64: String,
    pub fingerprint: String,
    pub encapsulation_key_bytes: usize,
    pub seed_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KemEncapsulationResult {
    pub algorithm: KemAlgorithm,
    pub ciphertext_b64: String,
    pub shared_secret_b64: String,
    pub ciphertext_bytes: usize,
    pub shared_secret_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DsaKeypair {
    pub algorithm: DsaAlgorithm,
    pub standard: String,
    pub nist_category: u8,
    pub verifying_key_b64: String,
    pub seed_b64: String,
    pub fingerprint: String,
    pub verifying_key_bytes: usize,
    pub seed_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HybridPublicBundle {
    pub version: u8,
    pub algorithm: String,
    pub fingerprint: String,
    pub x25519_public_b64: String,
    pub mlkem768_public_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HybridKeypair {
    pub algorithm: String,
    pub standard: String,
    pub nist_category: u8,
    pub x25519_public_b64: String,
    pub mlkem768_public_b64: String,
    pub public_bundle_b64: String,
    pub x25519_secret_b64: String,
    pub mlkem768_seed_b64: String,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HybridEnvelopeV1 {
    pub version: String,
    pub algorithm: String,
    pub recipient_fingerprint: String,
    pub x25519_ephemeral_pk: String,
    pub mlkem_ciphertext: String,
    pub nonce: String,
    pub ciphertext: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aad: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedEnvelopeV1 {
    pub version: String,
    pub algorithm: DsaAlgorithm,
    pub key_fingerprint: String,
    pub verifying_key: String,
    pub context: String,
    pub message_sha3_256: String,
    pub signature: String,
    pub signed_at: String,
}

// ─────────────────────────────────────────────
// CSPRNG, Hashing & Constant-Time Helpers
// ─────────────────────────────────────────────

pub fn fill_csprng(buf: &mut [u8]) -> Result<(), String> {
    getrandom::fill(buf).map_err(|e| format!("CSPRNG failure: {e}"))
}

pub fn generate_csprng_token_hex(num_bytes: usize) -> Result<String, String> {
    let mut buf = Zeroizing::new(vec![0u8; num_bytes]);
    fill_csprng(&mut buf)?;
    Ok(to_hex(&buf))
}

pub fn hash_bytes(alg: HashAlgorithm, data: &[u8]) -> Vec<u8> {
    match alg {
        HashAlgorithm::Sha3_256 => Sha3_256::digest(data).to_vec(),
        HashAlgorithm::Sha3_512 => Sha3_512::digest(data).to_vec(),
        HashAlgorithm::Sha256 => Sha256::digest(data).to_vec(),
    }
}

pub fn hash_hex(alg: HashAlgorithm, data: &[u8]) -> String {
    to_hex(&hash_bytes(alg, data))
}

pub fn sha3_256_hex(data: &[u8]) -> String {
    hash_hex(HashAlgorithm::Sha3_256, data)
}

pub fn sha3_512_hex(data: &[u8]) -> String {
    hash_hex(HashAlgorithm::Sha3_512, data)
}

pub fn sha256_hex(data: &[u8]) -> String {
    hash_hex(HashAlgorithm::Sha256, data)
}

pub fn key_fingerprint(tag: &str, key_bytes: &[u8]) -> String {
    let mut hasher = Sha3_256::new();
    hasher.update(tag.as_bytes());
    hasher.update(b":");
    hasher.update(key_bytes);
    let digest = hasher.finalize();
    format!("sha3-256:{}", to_hex(&digest[..16]))
}

pub fn hybrid_bundle_fingerprint(x25519_pk: &[u8; 32], mlkem_ek: &[u8]) -> String {
    let mut hasher = Sha3_256::new();
    hasher.update(b"nexus-hybrid-x25519-mlkem768:");
    hasher.update(x25519_pk);
    hasher.update(mlkem_ek);
    let digest = hasher.finalize();
    format!("sha3-256:{}", to_hex(&digest[..16]))
}

/// Constant-time equality over SHA-256 digests so even length mismatches do not
/// short-circuit timing on bearer tokens or credentials.
pub fn constant_time_str_eq(a: &str, b: &str) -> bool {
    let da = Sha256::digest(a.as_bytes());
    let db = Sha256::digest(b.as_bytes());
    let len_eq = (a.len() as u64).ct_eq(&(b.len() as u64));
    let digest_eq = da.as_slice().ct_eq(db.as_slice());
    bool::from(len_eq & digest_eq)
}

/// Hash a password with a 16-byte CSPRNG salt and 100k PBKDF2-HMAC-SHA256 rounds.
pub fn hash_password_pbkdf2(password: &str) -> Result<String, String> {
    let mut salt = [0u8; 16];
    fill_csprng(&mut salt)?;
    let mut derived = Zeroizing::new([0u8; 32]);
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, PBKDF2_ITERATIONS, &mut *derived);
    Ok(format!(
        "pbkdf2$sha256${}${}${}",
        PBKDF2_ITERATIONS,
        B64.encode(salt),
        B64.encode(*derived)
    ))
}

/// Verify a password against a stored PBKDF2 hash (`pbkdf2$sha256$iters$salt$dk`).
pub fn verify_password_pbkdf2(password: &str, stored: &str) -> bool {
    let parts: Vec<&str> = stored.split('$').collect();
    if parts.len() != 5 || parts[0] != "pbkdf2" || parts[1] != "sha256" {
        return false;
    }
    let Ok(iters) = parts[2].parse::<u32>() else {
        return false;
    };
    if iters == 0 || iters > 5_000_000 {
        return false;
    }
    let Ok(salt) = B64.decode(parts[3]) else {
        return false;
    };
    let Ok(expected) = B64.decode(parts[4]) else {
        return false;
    };
    if expected.is_empty() {
        return false;
    }
    let mut actual = Zeroizing::new(vec![0u8; expected.len()]);
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, iters, &mut actual);
    bool::from(actual.as_slice().ct_eq(expected.as_slice()))
}

fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn decode_b64(label: &str, input: &str) -> Result<Vec<u8>, String> {
    B64.decode(input.trim())
        .map_err(|e| format!("Invalid base64 in {label}: {e}"))
}

fn decode_b64_zeroizing(label: &str, input: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    decode_b64(label, input).map(Zeroizing::new)
}

fn decode_fixed<const N: usize>(label: &str, bytes: &[u8]) -> Result<[u8; N], String> {
    bytes
        .try_into()
        .map_err(|_| format!("Invalid {label} length: expected {N} bytes, got {}", bytes.len()))
}

// ─────────────────────────────────────────────
// FIPS 203 ML-KEM
// ─────────────────────────────────────────────

macro_rules! mlkem_keygen_for {
    ($param:ty) => {{
        let mut seed = Zeroizing::new(KemSeed::default());
        fill_csprng(seed.as_mut_slice())?;
        let dk = DecapsulationKey::<$param>::from_seed(*seed);
        let ek_bytes = dk.encapsulation_key().to_bytes().as_slice().to_vec();
        (ek_bytes, seed)
    }};
}

macro_rules! mlkem_encap_for {
    ($param:ty, $ek_raw:expr) => {{
        let ek_arr = $ek_raw.try_into().map_err(|_| {
            format!(
                "Invalid ML-KEM encapsulation key length: got {} bytes",
                $ek_raw.len()
            )
        })?;
        let ek = EncapsulationKey::<$param>::new(ek_arr)
            .map_err(|_| "Invalid ML-KEM encapsulation key encoding".to_string())?;
        let (ct, ss) = ek.encapsulate();
        (ct.as_slice().to_vec(), Zeroizing::new(ss.as_slice().to_vec()))
    }};
}

macro_rules! mlkem_decap_for {
    ($param:ty, $seed_bytes:expr, $ct_raw:expr) => {{
        use zeroize::Zeroize as _;
        let mut sb = $seed_bytes;
        let seed = KemSeed::from(sb);
        sb.zeroize();
        let dk = DecapsulationKey::<$param>::from_seed(seed);
        let ct: &KemCiphertext<$param> = $ct_raw.try_into().map_err(|_| {
            format!(
                "Invalid ML-KEM ciphertext length: got {} bytes",
                $ct_raw.len()
            )
        })?;
        let ss = dk.decapsulate(ct);
        Zeroizing::new(ss.as_slice().to_vec())
    }};
}

pub fn generate_kem_keypair(alg: KemAlgorithm) -> Result<KemKeypair, String> {
    let (ek_bytes, seed) = match alg {
        KemAlgorithm::MlKem512 => mlkem_keygen_for!(MlKem512),
        KemAlgorithm::MlKem768 => mlkem_keygen_for!(MlKem768),
        KemAlgorithm::MlKem1024 => mlkem_keygen_for!(MlKem1024),
    };
    let fingerprint = key_fingerprint(alg.as_str(), &ek_bytes);
    let seed_b64 = B64.encode(seed.as_slice());
    let ek_len = ek_bytes.len();
    Ok(KemKeypair {
        algorithm: alg,
        standard: "NIST FIPS 203".to_string(),
        nist_category: alg.nist_category(),
        encapsulation_key_b64: B64.encode(&ek_bytes),
        seed_b64,
        fingerprint,
        encapsulation_key_bytes: ek_len,
        seed_bytes: 64,
    })
}

pub fn kem_encapsulate(
    alg: KemAlgorithm,
    encapsulation_key_b64: &str,
) -> Result<KemEncapsulationResult, String> {
    let ek_raw = decode_b64("encapsulationKey", encapsulation_key_b64)?;
    let (ct_vec, ss_vec) = match alg {
        KemAlgorithm::MlKem512 => mlkem_encap_for!(MlKem512, ek_raw.as_slice()),
        KemAlgorithm::MlKem768 => mlkem_encap_for!(MlKem768, ek_raw.as_slice()),
        KemAlgorithm::MlKem1024 => mlkem_encap_for!(MlKem1024, ek_raw.as_slice()),
    };
    let ct_len = ct_vec.len();
    let ss_len = ss_vec.len();
    Ok(KemEncapsulationResult {
        algorithm: alg,
        ciphertext_b64: B64.encode(&ct_vec),
        shared_secret_b64: B64.encode(ss_vec.as_slice()),
        ciphertext_bytes: ct_len,
        shared_secret_bytes: ss_len,
    })
}

pub fn kem_decapsulate(
    alg: KemAlgorithm,
    seed_b64: &str,
    ciphertext_b64: &str,
) -> Result<String, String> {
    let seed_raw = decode_b64_zeroizing("seed", seed_b64)?;
    let seed_bytes: [u8; 64] = decode_fixed("ML-KEM seed", &seed_raw)?;
    let ct_raw = decode_b64("ciphertext", ciphertext_b64)?;
    let ss = match alg {
        KemAlgorithm::MlKem512 => mlkem_decap_for!(MlKem512, seed_bytes, ct_raw.as_slice()),
        KemAlgorithm::MlKem768 => mlkem_decap_for!(MlKem768, seed_bytes, ct_raw.as_slice()),
        KemAlgorithm::MlKem1024 => mlkem_decap_for!(MlKem1024, seed_bytes, ct_raw.as_slice()),
    };
    Ok(B64.encode(ss.as_slice()))
}

// ─────────────────────────────────────────────
// FIPS 204 ML-DSA
// ─────────────────────────────────────────────

pub fn generate_dsa_keypair(alg: DsaAlgorithm) -> Result<DsaKeypair, String> {
    let mut seed_arr = Zeroizing::new([0u8; 32]);
    fill_csprng(&mut *seed_arr)?;
    let seed = DsaSeed::from(*seed_arr);
    let vk_bytes = match alg {
        DsaAlgorithm::MlDsa44 => DsaSigningKey::<MlDsa44>::from_seed(&seed)
            .verifying_key()
            .encode()
            .as_slice()
            .to_vec(),
        DsaAlgorithm::MlDsa65 => DsaSigningKey::<MlDsa65>::from_seed(&seed)
            .verifying_key()
            .encode()
            .as_slice()
            .to_vec(),
        DsaAlgorithm::MlDsa87 => DsaSigningKey::<MlDsa87>::from_seed(&seed)
            .verifying_key()
            .encode()
            .as_slice()
            .to_vec(),
    };
    let fingerprint = key_fingerprint(alg.as_str(), &vk_bytes);
    let vk_len = vk_bytes.len();
    Ok(DsaKeypair {
        algorithm: alg,
        standard: "NIST FIPS 204".to_string(),
        nist_category: alg.nist_category(),
        verifying_key_b64: B64.encode(&vk_bytes),
        seed_b64: B64.encode(*seed_arr),
        fingerprint,
        verifying_key_bytes: vk_len,
        seed_bytes: 32,
    })
}

pub fn dsa_sign(
    alg: DsaAlgorithm,
    seed_b64: &str,
    message: &[u8],
    context: &str,
) -> Result<SignedEnvelopeV1, String> {
    if context.len() > 255 {
        return Err(format!(
            "FIPS 204 context string exceeds 255-byte limit ({} bytes)",
            context.len()
        ));
    }
    let seed_raw = decode_b64_zeroizing("seed", seed_b64)?;
    let seed_arr: [u8; 32] = decode_fixed("ML-DSA seed", &seed_raw)?;
    let seed = Zeroizing::new(DsaSeed::from(seed_arr));
    let (vk_bytes, sig_bytes) = match alg {
        DsaAlgorithm::MlDsa44 => sign_with_param::<MlDsa44>(&seed, message, context.as_bytes())?,
        DsaAlgorithm::MlDsa65 => sign_with_param::<MlDsa65>(&seed, message, context.as_bytes())?,
        DsaAlgorithm::MlDsa87 => sign_with_param::<MlDsa87>(&seed, message, context.as_bytes())?,
    };
    let key_fingerprint = key_fingerprint(alg.as_str(), &vk_bytes);
    Ok(SignedEnvelopeV1 {
        version: SIGNED_ENVELOPE_VERSION.to_string(),
        algorithm: alg,
        key_fingerprint,
        verifying_key: B64.encode(&vk_bytes),
        context: context.to_string(),
        message_sha3_256: sha3_256_hex(message),
        signature: B64.encode(&sig_bytes),
        signed_at: chrono::Utc::now().to_rfc3339(),
    })
}

fn sign_with_param<P: MlDsaParams>(
    seed: &DsaSeed,
    message: &[u8],
    ctx: &[u8],
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let sk = DsaSigningKey::<P>::from_seed(seed);
    let vk_bytes = sk.verifying_key().encode().as_slice().to_vec();
    let mut rng = ml_dsa::signature::rand_core::UnwrapErr(getrandom::SysRng);
    let sig = sk
        .expanded_key()
        .sign_randomized(message, ctx, &mut rng)
        .map_err(|_| "ML-DSA signing failed".to_string())?;
    Ok((vk_bytes, sig.encode().as_slice().to_vec()))
}

pub fn dsa_verify(
    alg: DsaAlgorithm,
    verifying_key_b64: &str,
    message: &[u8],
    signature_b64: &str,
    context: &str,
) -> Result<bool, String> {
    if context.len() > 255 {
        return Err(format!(
            "FIPS 204 context string exceeds 255-byte limit ({} bytes)",
            context.len()
        ));
    }
    let vk_raw = decode_b64("verifyingKey", verifying_key_b64)?;
    let sig_raw = decode_b64("signature", signature_b64)?;
    match alg {
        DsaAlgorithm::MlDsa44 => {
            verify_with_param::<MlDsa44>(&vk_raw, message, context.as_bytes(), &sig_raw)
        }
        DsaAlgorithm::MlDsa65 => {
            verify_with_param::<MlDsa65>(&vk_raw, message, context.as_bytes(), &sig_raw)
        }
        DsaAlgorithm::MlDsa87 => {
            verify_with_param::<MlDsa87>(&vk_raw, message, context.as_bytes(), &sig_raw)
        }
    }
}

fn verify_with_param<P: MlDsaParams>(
    vk_raw: &[u8],
    message: &[u8],
    ctx: &[u8],
    sig_raw: &[u8],
) -> Result<bool, String> {
    let vk_enc: &EncodedVerifyingKey<P> = vk_raw.try_into().map_err(|_| {
        format!(
            "Invalid ML-DSA verifying key length: got {} bytes",
            vk_raw.len()
        )
    })?;
    let sig_enc: &EncodedSignature<P> = sig_raw.try_into().map_err(|_| {
        format!(
            "Invalid ML-DSA signature length: got {} bytes",
            sig_raw.len()
        )
    })?;
    let vk = DsaVerifyingKey::<P>::decode(vk_enc);
    let Some(sig) = DsaSignature::<P>::decode(sig_enc) else {
        return Ok(false);
    };
    Ok(vk.verify_with_context(message, ctx, &sig))
}

pub fn verify_signed_envelope(
    envelope: &SignedEnvelopeV1,
    message: &[u8],
) -> Result<bool, String> {
    if envelope.version != SIGNED_ENVELOPE_VERSION {
        return Err(format!(
            "Unsupported signature envelope version: {}",
            envelope.version
        ));
    }
    let digest_hex = sha3_256_hex(message);
    if !constant_time_str_eq(&digest_hex, &envelope.message_sha3_256) {
        return Ok(false);
    }
    let vk_raw = decode_b64("verifyingKey", &envelope.verifying_key)?;
    let expected_fp = key_fingerprint(envelope.algorithm.as_str(), &vk_raw);
    if !constant_time_str_eq(&expected_fp, &envelope.key_fingerprint) {
        return Ok(false);
    }
    dsa_verify(
        envelope.algorithm,
        &envelope.verifying_key,
        message,
        &envelope.signature,
        &envelope.context,
    )
}

// ─────────────────────────────────────────────
// Hybrid Post-Quantum KEM + AEAD (X25519 + ML-KEM-768 + HKDF-SHA256 + AES-256-GCM)
// ─────────────────────────────────────────────

pub fn generate_hybrid_keypair() -> Result<HybridKeypair, String> {
    let mut x_sk_bytes = Zeroizing::new([0u8; 32]);
    fill_csprng(&mut *x_sk_bytes)?;
    let x_sk = X25519StaticSecret::from(*x_sk_bytes);
    let x_pk = X25519PublicKey::from(&x_sk);

    let mut ml_seed = Zeroizing::new(KemSeed::default());
    fill_csprng(ml_seed.as_mut_slice())?;
    let ml_dk = DecapsulationKey::<MlKem768>::from_seed(*ml_seed);
    let ml_ek_bytes = ml_dk.encapsulation_key().to_bytes();

    let fingerprint = hybrid_bundle_fingerprint(x_pk.as_bytes(), ml_ek_bytes.as_slice());
    let bundle = HybridPublicBundle {
        version: 1,
        algorithm: "X25519+ML-KEM-768".to_string(),
        fingerprint: fingerprint.clone(),
        x25519_public_b64: B64.encode(x_pk.as_bytes()),
        mlkem768_public_b64: B64.encode(ml_ek_bytes.as_slice()),
    };
    let bundle_json = serde_json::to_vec(&bundle)
        .map_err(|e| format!("Failed to serialize hybrid public bundle: {e}"))?;

    Ok(HybridKeypair {
        algorithm: "X25519+ML-KEM-768".to_string(),
        standard: "RFC 7748 + NIST FIPS 203 + NIST SP 800-56C".to_string(),
        nist_category: 3,
        x25519_public_b64: bundle.x25519_public_b64,
        mlkem768_public_b64: bundle.mlkem768_public_b64,
        public_bundle_b64: B64.encode(bundle_json),
        x25519_secret_b64: B64.encode(*x_sk_bytes),
        mlkem768_seed_b64: B64.encode(ml_seed.as_slice()),
        fingerprint,
    })
}

pub fn parse_hybrid_public_bundle(input: &str) -> Result<HybridPublicBundle, String> {
    let trimmed = input.trim();
    let bundle: HybridPublicBundle = if trimmed.starts_with('{') {
        serde_json::from_str(trimmed)
            .map_err(|e| format!("Invalid hybrid public bundle JSON: {e}"))?
    } else {
        let raw = decode_b64("publicBundle", trimmed)?;
        serde_json::from_slice(&raw)
            .map_err(|e| format!("Invalid base64 hybrid public bundle: {e}"))?
    };
    if bundle.version != 1 {
        return Err(format!("Unsupported hybrid bundle version: {}", bundle.version));
    }
    let x_raw = decode_b64("x25519Public", &bundle.x25519_public_b64)?;
    let x_arr = decode_fixed::<32>("x25519Public", &x_raw)?;
    let ml_raw = decode_b64("mlkem768Public", &bundle.mlkem768_public_b64)?;
    let expected_fp = hybrid_bundle_fingerprint(&x_arr, &ml_raw);
    if !constant_time_str_eq(&expected_fp, &bundle.fingerprint) {
        return Err("Hybrid public bundle fingerprint mismatch".to_string());
    }
    Ok(bundle)
}

fn derive_hybrid_aead_key(
    ss_pq: &[u8],
    ss_x25519: &[u8],
    ct_pq: &[u8],
    epk_x25519: &[u8],
    recipient_mlkem_ek: &[u8],
    recipient_x25519_pk: &[u8],
    header_aad: &[u8],
) -> Result<Zeroizing<[u8; 32]>, String> {
    let mut ikm = Zeroizing::new(Vec::with_capacity(
        ss_pq.len()
            + ss_x25519.len()
            + ct_pq.len()
            + epk_x25519.len()
            + recipient_mlkem_ek.len()
            + recipient_x25519_pk.len(),
    ));
    ikm.extend_from_slice(ss_pq);
    ikm.extend_from_slice(ss_x25519);
    ikm.extend_from_slice(ct_pq);
    ikm.extend_from_slice(epk_x25519);
    ikm.extend_from_slice(recipient_mlkem_ek);
    ikm.extend_from_slice(recipient_x25519_pk);

    let hk = Hkdf::<Sha256>::new(Some(HYBRID_HKDF_SALT), &ikm);
    let mut info = Vec::with_capacity(HYBRID_HKDF_INFO_PREFIX.len() + 4 + header_aad.len());
    info.extend_from_slice(HYBRID_HKDF_INFO_PREFIX);
    info.extend_from_slice(&(header_aad.len() as u32).to_be_bytes());
    info.extend_from_slice(header_aad);

    let mut aes_key = Zeroizing::new([0u8; 32]);
    hk.expand(&info, &mut *aes_key)
        .map_err(|_| "HKDF key expansion failed".to_string())?;
    Ok(aes_key)
}

fn build_hybrid_header_aad(recipient_fingerprint: &str, user_aad: Option<&str>) -> String {
    format!(
        "{HYBRID_ENVELOPE_VERSION}|{recipient_fingerprint}|{}",
        user_aad.unwrap_or("")
    )
}

pub fn hybrid_encrypt(
    x25519_public_b64: &str,
    mlkem768_public_b64: &str,
    plaintext: &[u8],
    aad: Option<&str>,
) -> Result<HybridEnvelopeV1, String> {
    let x_pk_raw = decode_b64("x25519Public", x25519_public_b64)?;
    let x_pk_arr: [u8; 32] = decode_fixed("X25519 public key", &x_pk_raw)?;
    let x_recipient_pk = X25519PublicKey::from(x_pk_arr);

    let ml_ek_raw = decode_b64("mlkem768Public", mlkem768_public_b64)?;
    let ml_ek_arr = ml_ek_raw.as_slice().try_into().map_err(|_| {
        format!(
            "Invalid ML-KEM-768 encapsulation key length: got {} bytes",
            ml_ek_raw.len()
        )
    })?;
    let ml_ek = EncapsulationKey::<MlKem768>::new(ml_ek_arr)
        .map_err(|_| "Invalid ML-KEM-768 encapsulation key".to_string())?;

    // Ephemeral X25519 DH + contributory check
    let mut esk_bytes = Zeroizing::new([0u8; 32]);
    fill_csprng(&mut *esk_bytes)?;
    let x_ephemeral = EphemeralSecret::random_from_rng(&mut ml_dsa::signature::rand_core::UnwrapErr(
        getrandom::SysRng,
    ));
    let x_epk = X25519PublicKey::from(&x_ephemeral);
    let ss_x = x_ephemeral.diffie_hellman(&x_recipient_pk);
    if !ss_x.was_contributory() {
        return Err("Rejected non-contributory X25519 public key".to_string());
    }

    // ML-KEM-768 encapsulation
    let (ct_pq, ss_pq) = ml_ek.encapsulate();

    let recipient_fingerprint = hybrid_bundle_fingerprint(&x_pk_arr, &ml_ek_raw);
    let clean_aad = aad.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let header_aad = build_hybrid_header_aad(&recipient_fingerprint, clean_aad.as_deref());

    let aes_key = derive_hybrid_aead_key(
        ss_pq.as_slice(),
        ss_x.as_bytes(),
        ct_pq.as_slice(),
        x_epk.as_bytes(),
        &ml_ek_raw,
        &x_pk_arr,
        header_aad.as_bytes(),
    )?;

    let mut nonce_bytes = [0u8; 12];
    fill_csprng(&mut nonce_bytes)?;
    let cipher = Aes256Gcm::new_from_slice(&*aes_key)
        .map_err(|_| "Failed to initialize AES-256-GCM".to_string())?;
    let nonce = Nonce::from(nonce_bytes);
    let ciphertext = cipher
        .encrypt(
            &nonce,
            Payload {
                msg: plaintext,
                aad: header_aad.as_bytes(),
            },
        )
        .map_err(|_| "AES-256-GCM encryption failed".to_string())?;

    Ok(HybridEnvelopeV1 {
        version: HYBRID_ENVELOPE_VERSION.to_string(),
        algorithm: HYBRID_ENVELOPE_ALG.to_string(),
        recipient_fingerprint,
        x25519_ephemeral_pk: B64.encode(x_epk.as_bytes()),
        mlkem_ciphertext: B64.encode(ct_pq.as_slice()),
        nonce: B64.encode(nonce_bytes),
        ciphertext: B64.encode(ciphertext),
        aad: clean_aad,
    })
}

pub fn hybrid_encrypt_bundle(
    public_bundle: &str,
    plaintext: &[u8],
    aad: Option<&str>,
) -> Result<HybridEnvelopeV1, String> {
    let bundle = parse_hybrid_public_bundle(public_bundle)?;
    hybrid_encrypt(
        &bundle.x25519_public_b64,
        &bundle.mlkem768_public_b64,
        plaintext,
        aad,
    )
}

pub fn hybrid_decrypt(
    x25519_secret_b64: &str,
    mlkem768_seed_b64: &str,
    envelope: &HybridEnvelopeV1,
) -> Result<Vec<u8>, String> {
    if envelope.version != HYBRID_ENVELOPE_VERSION {
        return Err(format!("Unsupported envelope version: {}", envelope.version));
    }
    if envelope.algorithm != HYBRID_ENVELOPE_ALG {
        return Err(format!("Unsupported hybrid algorithm: {}", envelope.algorithm));
    }

    let x_sk_raw = decode_b64_zeroizing("x25519Secret", x25519_secret_b64)?;
    let x_sk_arr: [u8; 32] = decode_fixed("X25519 secret key", &x_sk_raw)?;
    let x_sk = X25519StaticSecret::from(x_sk_arr);
    let x_pk = X25519PublicKey::from(&x_sk);

    let ml_seed_raw = decode_b64_zeroizing("mlkem768Seed", mlkem768_seed_b64)?;
    let ml_seed_arr: [u8; 64] = decode_fixed("ML-KEM-768 seed", &ml_seed_raw)?;
    let ml_dk = DecapsulationKey::<MlKem768>::from_seed(KemSeed::from(ml_seed_arr));
    let ml_ek_bytes = ml_dk.encapsulation_key().to_bytes();

    let expected_fp = hybrid_bundle_fingerprint(x_pk.as_bytes(), ml_ek_bytes.as_slice());
    if !constant_time_str_eq(&expected_fp, &envelope.recipient_fingerprint) {
        return Err("Envelope recipient fingerprint does not match decryption key".to_string());
    }

    let epk_raw = decode_b64("x25519EphemeralPk", &envelope.x25519_ephemeral_pk)?;
    let epk_arr: [u8; 32] = decode_fixed("X25519 ephemeral public key", &epk_raw)?;
    let epk = X25519PublicKey::from(epk_arr);
    let ss_x = x_sk.diffie_hellman(&epk);
    if !ss_x.was_contributory() {
        return Err("Rejected non-contributory ephemeral X25519 key".to_string());
    }

    let ct_pq_raw = decode_b64("mlkemCiphertext", &envelope.mlkem_ciphertext)?;
    let ct_pq: &KemCiphertext<MlKem768> = ct_pq_raw.as_slice().try_into().map_err(|_| {
        format!(
            "Invalid ML-KEM-768 ciphertext length: got {} bytes",
            ct_pq_raw.len()
        )
    })?;
    let ss_pq = ml_dk.decapsulate(ct_pq);

    let header_aad = build_hybrid_header_aad(
        &envelope.recipient_fingerprint,
        envelope.aad.as_deref(),
    );
    let aes_key = derive_hybrid_aead_key(
        ss_pq.as_slice(),
        ss_x.as_bytes(),
        &ct_pq_raw,
        epk.as_bytes(),
        ml_ek_bytes.as_slice(),
        x_pk.as_bytes(),
        header_aad.as_bytes(),
    )?;

    let nonce_raw = decode_b64("nonce", &envelope.nonce)?;
    let nonce_arr: [u8; 12] = decode_fixed("AES-GCM nonce", &nonce_raw)?;
    let nonce = Nonce::from(nonce_arr);
    let ct_raw = decode_b64("ciphertext", &envelope.ciphertext)?;

    let cipher = Aes256Gcm::new_from_slice(&*aes_key)
        .map_err(|_| "Failed to initialize AES-256-GCM".to_string())?;
    cipher
        .decrypt(
            &nonce,
            Payload {
                msg: ct_raw.as_slice(),
                aad: header_aad.as_bytes(),
            },
        )
        .map_err(|_| "Decryption failed: authentication tag mismatch or wrong key".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha3_nist_empty_vector_matches() {
        assert_eq!(
            sha3_256_hex(b""),
            "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a"
        );
        assert_eq!(
            sha3_512_hex(b""),
            "a69f73cca23a9ac5c8b567dc185a756e97c982164fe25859e0d1dcc1475c80a6\
             15b2123af1f5f94c11e3e9402c3ac558f500199d95b6d3e301758586281dcd26"
        );
    }

    #[test]
    fn ml_kem_roundtrip_and_implicit_rejection_across_all_parameter_sets() {
        for alg in [
            KemAlgorithm::MlKem512,
            KemAlgorithm::MlKem768,
            KemAlgorithm::MlKem1024,
        ] {
            let kp = generate_kem_keypair(alg).expect("keygen");
            let enc = kem_encapsulate(alg, &kp.encapsulation_key_b64).expect("encapsulate");
            let ss_dec =
                kem_decapsulate(alg, &kp.seed_b64, &enc.ciphertext_b64).expect("decapsulate");
            assert_eq!(enc.shared_secret_b64, ss_dec, "{alg:?} shared secret mismatch");

            // Implicit rejection: modifying ciphertext yields a different 32-byte secret
            let mut ct_bytes = B64.decode(&enc.ciphertext_b64).unwrap();
            ct_bytes[0] ^= 0xFF;
            let tampered_ct = B64.encode(ct_bytes);
            let ss_tampered = kem_decapsulate(alg, &kp.seed_b64, &tampered_ct).unwrap();
            assert_ne!(ss_tampered, enc.shared_secret_b64);
        }
    }

    #[test]
    fn ml_dsa_sign_verify_and_tamper_detection_across_all_parameter_sets() {
        for alg in [
            DsaAlgorithm::MlDsa44,
            DsaAlgorithm::MlDsa65,
            DsaAlgorithm::MlDsa87,
        ] {
            let kp = generate_dsa_keypair(alg).expect("dsa keygen");
            let msg = b"Nexus Studio PQC document attestation";
            let env = dsa_sign(alg, &kp.seed_b64, msg, "nexus-ctx").expect("sign");
            assert!(verify_signed_envelope(&env, msg).expect("verify"));
            assert!(!verify_signed_envelope(&env, b"Tampered message").expect("tamper check"));

            // Context mismatch must fail
            assert!(
                !dsa_verify(alg, &kp.verifying_key_b64, msg, &env.signature, "other-ctx")
                    .expect("ctx check")
            );
        }
    }

    #[test]
    fn hybrid_x25519_mlkem768_aead_roundtrip_and_tamper_resistance() {
        let kp = generate_hybrid_keypair().expect("hybrid keygen");
        let plaintext = b"Top secret quantum-resistant workspace payload";
        let env = hybrid_encrypt_bundle(&kp.public_bundle_b64, plaintext, Some("vault-item"))
            .expect("hybrid encrypt");

        let decrypted =
            hybrid_decrypt(&kp.x25519_secret_b64, &kp.mlkem768_seed_b64, &env).expect("decrypt");
        assert_eq!(decrypted, plaintext);

        // Tamper ciphertext -> GCM auth failure
        let mut bad_ct_env = env.clone();
        let mut ct = B64.decode(&bad_ct_env.ciphertext).unwrap();
        ct[0] ^= 0x01;
        bad_ct_env.ciphertext = B64.encode(ct);
        assert!(hybrid_decrypt(&kp.x25519_secret_b64, &kp.mlkem768_seed_b64, &bad_ct_env).is_err());

        // Tamper AAD -> GCM auth failure
        let mut bad_aad_env = env.clone();
        bad_aad_env.aad = Some("evil-context".to_string());
        assert!(hybrid_decrypt(&kp.x25519_secret_b64, &kp.mlkem768_seed_b64, &bad_aad_env).is_err());

        // Wrong keypair -> fingerprint / auth rejection
        let other = generate_hybrid_keypair().expect("other keygen");
        assert!(hybrid_decrypt(&other.x25519_secret_b64, &other.mlkem768_seed_b64, &env).is_err());
    }

    #[test]
    fn pbkdf2_hashing_and_constant_time_eq_work() {
        let hash = hash_password_pbkdf2("sjs12345").expect("pbkdf2");
        assert!(hash.starts_with("pbkdf2$sha256$100000$"));
        assert!(verify_password_pbkdf2("sjs12345", &hash));
        assert!(!verify_password_pbkdf2("wrongpass", &hash));

        assert!(constant_time_str_eq("abcdef123", "abcdef123"));
        assert!(!constant_time_str_eq("abcdef123", "abcdef124"));
        assert!(!constant_time_str_eq("short", "much-longer"));
    }
}
