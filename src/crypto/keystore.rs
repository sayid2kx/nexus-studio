//! Persistent local Studio PQC keystore & PQC-sealed workspace secret vault.
//!
//! Stores Studio identity keys (`ML-DSA-65`, `Hybrid X25519+ML-KEM-768`), user
//! generated named keys, and PQC-encrypted secrets in
//! `~/.nexus-cli/pqc_keystore.json` with `0o600` file permissions on Unix.

use super::pqc::{
    DsaAlgorithm, HybridEnvelopeV1, HybridPublicBundle, KemAlgorithm, SignedEnvelopeV1, dsa_sign,
    generate_dsa_keypair, generate_hybrid_keypair, generate_kem_keypair, hybrid_decrypt,
    hybrid_encrypt,
};
use chrono::Utc;
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop};

const KEYSTORE_REL_PATH: &str = ".nexus-cli/pqc_keystore.json";
const KEYSTORE_VERSION: u32 = 1;

static KEYSTORE_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StoredKeyKind {
    HybridX25519Mlkem768,
    MlKem512,
    MlKem768,
    MlKem1024,
    MlDsa44,
    MlDsa65,
    MlDsa87,
}

impl StoredKeyKind {
    pub fn parse(raw: &str) -> Option<Self> {
        let norm = raw.trim().to_ascii_lowercase().replace(['_', ' '], "-");
        match norm.as_str() {
            "hybrid" | "hybrid-x25519-mlkem768" | "x25519+ml-kem-768" | "x25519-mlkem768" => {
                Some(Self::HybridX25519Mlkem768)
            }
            "ml-kem-512" | "mlkem512" | "ml-kem512" => Some(Self::MlKem512),
            "ml-kem-768" | "mlkem768" | "ml-kem768" => Some(Self::MlKem768),
            "ml-kem-1024" | "mlkem1024" | "ml-kem1024" => Some(Self::MlKem1024),
            "ml-dsa-44" | "mldsa44" | "ml-dsa44" => Some(Self::MlDsa44),
            "ml-dsa-65" | "mldsa65" | "ml-dsa65" => Some(Self::MlDsa65),
            "ml-dsa-87" | "mldsa87" | "ml-dsa87" => Some(Self::MlDsa87),
            _ => None,
        }
    }

    pub const fn as_display(self) -> &'static str {
        match self {
            Self::HybridX25519Mlkem768 => "X25519+ML-KEM-768",
            Self::MlKem512 => "ML-KEM-512",
            Self::MlKem768 => "ML-KEM-768",
            Self::MlKem1024 => "ML-KEM-1024",
            Self::MlDsa44 => "ML-DSA-44",
            Self::MlDsa65 => "ML-DSA-65",
            Self::MlDsa87 => "ML-DSA-87",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
struct StoredKeyRecord {
    id: String,
    label: String,
    #[zeroize(skip)]
    kind: StoredKeyKind,
    fingerprint: String,
    created_at: String,
    // Public fields
    #[serde(default, skip_serializing_if = "Option::is_none")]
    public_key_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x25519_public_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mlkem768_public_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    public_bundle_b64: Option<String>,
    // Secret seed / scalar fields (stored 0600 locally and zeroized on drop)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seed_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x25519_secret_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mlkem768_seed_b64: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SealedSecretRecord {
    id: String,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    envelope: HybridEnvelopeV1,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeystoreFile {
    version: u32,
    active_dsa_id: String,
    active_hybrid_id: String,
    keys: Vec<StoredKeyRecord>,
    #[serde(default)]
    secrets: Vec<SealedSecretRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicKeyMetadata {
    pub id: String,
    pub label: String,
    pub kind: StoredKeyKind,
    pub algorithm: String,
    pub fingerprint: String,
    pub created_at: String,
    pub is_active_identity: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_key_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x25519_public_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mlkem768_public_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_bundle_b64: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SealedSecretSummary {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub algorithm: String,
    pub recipient_fingerprint: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioIdentityBundle {
    pub version: u32,
    pub signing_key: PublicKeyMetadata,
    pub hybrid_encryption_key: PublicKeyMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeystoreSnapshot {
    pub keystore_path: String,
    pub active_dsa_id: String,
    pub active_hybrid_id: String,
    pub keys: Vec<PublicKeyMetadata>,
    pub secrets: Vec<SealedSecretSummary>,
    pub identity_bundle: StudioIdentityBundle,
}

fn keystore_path() -> Result<PathBuf, String> {
    dirs::home_dir()
        .map(|h| h.join(KEYSTORE_REL_PATH))
        .ok_or_else(|| "Could not determine user home directory for PQC keystore".to_string())
}

fn new_stored_key(kind: StoredKeyKind, label: &str) -> Result<StoredKeyRecord, String> {
    let id = format!("k_{}", &Uuid::new_v4().simple().to_string()[..12]);
    let now = Utc::now().to_rfc3339();
    match kind {
        StoredKeyKind::HybridX25519Mlkem768 => {
            let kp = generate_hybrid_keypair()?;
            Ok(StoredKeyRecord {
                id,
                label: label.to_string(),
                kind,
                fingerprint: kp.fingerprint,
                created_at: now,
                public_key_b64: None,
                x25519_public_b64: Some(kp.x25519_public_b64),
                mlkem768_public_b64: Some(kp.mlkem768_public_b64),
                public_bundle_b64: Some(kp.public_bundle_b64),
                seed_b64: None,
                x25519_secret_b64: Some(kp.x25519_secret_b64),
                mlkem768_seed_b64: Some(kp.mlkem768_seed_b64),
            })
        }
        StoredKeyKind::MlKem512 | StoredKeyKind::MlKem768 | StoredKeyKind::MlKem1024 => {
            let alg = match kind {
                StoredKeyKind::MlKem512 => KemAlgorithm::MlKem512,
                StoredKeyKind::MlKem768 => KemAlgorithm::MlKem768,
                StoredKeyKind::MlKem1024 => KemAlgorithm::MlKem1024,
                _ => unreachable!(),
            };
            let kp = generate_kem_keypair(alg)?;
            Ok(StoredKeyRecord {
                id,
                label: label.to_string(),
                kind,
                fingerprint: kp.fingerprint,
                created_at: now,
                public_key_b64: Some(kp.encapsulation_key_b64),
                x25519_public_b64: None,
                mlkem768_public_b64: None,
                public_bundle_b64: None,
                seed_b64: Some(kp.seed_b64),
                x25519_secret_b64: None,
                mlkem768_seed_b64: None,
            })
        }
        StoredKeyKind::MlDsa44 | StoredKeyKind::MlDsa65 | StoredKeyKind::MlDsa87 => {
            let alg = match kind {
                StoredKeyKind::MlDsa44 => DsaAlgorithm::MlDsa44,
                StoredKeyKind::MlDsa65 => DsaAlgorithm::MlDsa65,
                StoredKeyKind::MlDsa87 => DsaAlgorithm::MlDsa87,
                _ => unreachable!(),
            };
            let kp = generate_dsa_keypair(alg)?;
            Ok(StoredKeyRecord {
                id,
                label: label.to_string(),
                kind,
                fingerprint: kp.fingerprint,
                created_at: now,
                public_key_b64: Some(kp.verifying_key_b64),
                x25519_public_b64: None,
                mlkem768_public_b64: None,
                public_bundle_b64: None,
                seed_b64: Some(kp.seed_b64),
                x25519_secret_b64: None,
                mlkem768_seed_b64: None,
            })
        }
    }
}

fn to_public_meta(rec: &StoredKeyRecord, active_dsa_id: &str, active_hybrid_id: &str) -> PublicKeyMetadata {
    PublicKeyMetadata {
        id: rec.id.clone(),
        label: rec.label.clone(),
        kind: rec.kind,
        algorithm: rec.kind.as_display().to_string(),
        fingerprint: rec.fingerprint.clone(),
        created_at: rec.created_at.clone(),
        is_active_identity: rec.id == active_dsa_id || rec.id == active_hybrid_id,
        public_key_b64: rec.public_key_b64.clone(),
        x25519_public_b64: rec.x25519_public_b64.clone(),
        mlkem768_public_b64: rec.mlkem768_public_b64.clone(),
        public_bundle_b64: rec.public_bundle_b64.clone(),
    }
}

fn save_keystore_file(path: &PathBuf, ks: &KeystoreFile) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create keystore directory: {e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(ks)
        .map_err(|e| format!("Failed to serialize PQC keystore: {e}"))?;
    std::fs::write(&tmp, json.as_bytes())
        .map_err(|e| format!("Failed to write PQC keystore temp file: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("Failed to persist PQC keystore: {e}"))?;
    Ok(())
}

fn load_or_init_unlocked(path: &PathBuf) -> Result<KeystoreFile, String> {
    if path.exists() {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read PQC keystore: {e}"))?;
        let mut ks: KeystoreFile = serde_json::from_str(&raw)
            .map_err(|e| format!("Corrupted PQC keystore JSON: {e}"))?;
        let mut changed = false;
        if !ks.keys.iter().any(|k| k.id == ks.active_dsa_id) {
            let dsa = new_stored_key(StoredKeyKind::MlDsa65, "Studio Identity (ML-DSA-65)")?;
            ks.active_dsa_id = dsa.id.clone();
            ks.keys.push(dsa);
            changed = true;
        }
        if !ks.keys.iter().any(|k| k.id == ks.active_hybrid_id) {
            let hyb = new_stored_key(
                StoredKeyKind::HybridX25519Mlkem768,
                "Studio Encryption (X25519+ML-KEM-768)",
            )?;
            ks.active_hybrid_id = hyb.id.clone();
            ks.keys.push(hyb);
            changed = true;
        }
        if changed {
            save_keystore_file(path, &ks)?;
        }
        return Ok(ks);
    }

    let dsa = new_stored_key(StoredKeyKind::MlDsa65, "Studio Identity (ML-DSA-65)")?;
    let hyb = new_stored_key(
        StoredKeyKind::HybridX25519Mlkem768,
        "Studio Encryption (X25519+ML-KEM-768)",
    )?;
    let ks = KeystoreFile {
        version: KEYSTORE_VERSION,
        active_dsa_id: dsa.id.clone(),
        active_hybrid_id: hyb.id.clone(),
        keys: vec![dsa, hyb],
        secrets: Vec::new(),
    };
    save_keystore_file(path, &ks)?;
    Ok(ks)
}

fn build_snapshot(path: &Path, ks: &KeystoreFile) -> Result<KeystoreSnapshot, String> {
    let keys: Vec<PublicKeyMetadata> = ks
        .keys
        .iter()
        .map(|k| to_public_meta(k, &ks.active_dsa_id, &ks.active_hybrid_id))
        .collect();
    let dsa_meta = keys
        .iter()
        .find(|k| k.id == ks.active_dsa_id)
        .cloned()
        .ok_or_else(|| "Active ML-DSA identity missing".to_string())?;
    let hyb_meta = keys
        .iter()
        .find(|k| k.id == ks.active_hybrid_id)
        .cloned()
        .ok_or_else(|| "Active Hybrid encryption key missing".to_string())?;
    let secrets = ks
        .secrets
        .iter()
        .map(|s| SealedSecretSummary {
            id: s.id.clone(),
            name: s.name.clone(),
            note: s.note.clone(),
            algorithm: s.envelope.algorithm.clone(),
            recipient_fingerprint: s.envelope.recipient_fingerprint.clone(),
            created_at: s.created_at.clone(),
            updated_at: s.updated_at.clone(),
        })
        .collect();

    Ok(KeystoreSnapshot {
        keystore_path: crate::utils::path::abbreviate_home(path),
        active_dsa_id: ks.active_dsa_id.clone(),
        active_hybrid_id: ks.active_hybrid_id.clone(),
        keys,
        secrets,
        identity_bundle: StudioIdentityBundle {
            version: ks.version,
            signing_key: dsa_meta,
            hybrid_encryption_key: hyb_meta,
        },
    })
}

pub fn get_keystore_snapshot() -> Result<KeystoreSnapshot, String> {
    let _guard = KEYSTORE_LOCK.lock();
    let path = keystore_path()?;
    let ks = load_or_init_unlocked(&path)?;
    build_snapshot(&path, &ks)
}

pub fn generate_stored_key(
    kind: StoredKeyKind,
    label: Option<&str>,
    set_active: bool,
) -> Result<PublicKeyMetadata, String> {
    let _guard = KEYSTORE_LOCK.lock();
    let path = keystore_path()?;
    let mut ks = load_or_init_unlocked(&path)?;
    let default_label = format!("Studio {} Key", kind.as_display());
    let rec = new_stored_key(
        kind,
        label
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&default_label),
    )?;
    let id = rec.id.clone();
    if set_active {
        match kind {
            StoredKeyKind::HybridX25519Mlkem768 => ks.active_hybrid_id = id.clone(),
            StoredKeyKind::MlDsa44 | StoredKeyKind::MlDsa65 | StoredKeyKind::MlDsa87 => {
                ks.active_dsa_id = id.clone();
            }
            _ => {}
        }
    }
    let meta = to_public_meta(&rec, &ks.active_dsa_id, &ks.active_hybrid_id);
    ks.keys.push(rec);
    save_keystore_file(&path, &ks)?;
    Ok(meta)
}

pub fn rotate_active_identity() -> Result<KeystoreSnapshot, String> {
    let _guard = KEYSTORE_LOCK.lock();
    let path = keystore_path()?;
    let mut ks = load_or_init_unlocked(&path)?;
    let dsa = new_stored_key(StoredKeyKind::MlDsa65, "Studio Identity (ML-DSA-65)")?;
    let hyb = new_stored_key(
        StoredKeyKind::HybridX25519Mlkem768,
        "Studio Encryption (X25519+ML-KEM-768)",
    )?;
    ks.active_dsa_id = dsa.id.clone();
    ks.active_hybrid_id = hyb.id.clone();
    ks.keys.push(dsa);
    ks.keys.push(hyb);
    save_keystore_file(&path, &ks)?;
    build_snapshot(&path, &ks)
}

pub fn sign_with_studio_key(
    message: &[u8],
    context: &str,
    key_id: Option<&str>,
) -> Result<SignedEnvelopeV1, String> {
    let _guard = KEYSTORE_LOCK.lock();
    let path = keystore_path()?;
    let ks = load_or_init_unlocked(&path)?;
    let target_id = key_id.unwrap_or(&ks.active_dsa_id);
    let rec = ks
        .keys
        .iter()
        .find(|k| k.id == target_id)
        .ok_or_else(|| format!("Signing key '{target_id}' not found in PQC keystore"))?;
    let alg = match rec.kind {
        StoredKeyKind::MlDsa44 => DsaAlgorithm::MlDsa44,
        StoredKeyKind::MlDsa65 => DsaAlgorithm::MlDsa65,
        StoredKeyKind::MlDsa87 => DsaAlgorithm::MlDsa87,
        _ => return Err(format!("Key '{target_id}' is not an ML-DSA signing key")),
    };
    let seed = rec
        .seed_b64
        .as_deref()
        .ok_or_else(|| "ML-DSA seed missing in keystore record".to_string())?;
    dsa_sign(alg, seed, message, context)
}

pub fn encrypt_with_studio_key(
    plaintext: &[u8],
    key_id: Option<&str>,
    aad: Option<&str>,
) -> Result<HybridEnvelopeV1, String> {
    let _guard = KEYSTORE_LOCK.lock();
    let path = keystore_path()?;
    let ks = load_or_init_unlocked(&path)?;
    let target_id = key_id.unwrap_or(&ks.active_hybrid_id);
    let rec = ks
        .keys
        .iter()
        .find(|k| k.id == target_id)
        .ok_or_else(|| format!("Hybrid key '{target_id}' not found in PQC keystore"))?;
    if rec.kind != StoredKeyKind::HybridX25519Mlkem768 {
        return Err(format!("Key '{target_id}' is not a Hybrid X25519+ML-KEM-768 key"));
    }
    let x_pk = rec
        .x25519_public_b64
        .as_deref()
        .ok_or_else(|| "Missing X25519 public key in keystore".to_string())?;
    let ml_ek = rec
        .mlkem768_public_b64
        .as_deref()
        .ok_or_else(|| "Missing ML-KEM-768 public key in keystore".to_string())?;
    hybrid_encrypt(x_pk, ml_ek, plaintext, aad)
}

pub fn decrypt_with_studio_key(envelope: &HybridEnvelopeV1) -> Result<Vec<u8>, String> {
    let _guard = KEYSTORE_LOCK.lock();
    let path = keystore_path()?;
    let ks = load_or_init_unlocked(&path)?;
    let rec = ks
        .keys
        .iter()
        .find(|k| {
            k.kind == StoredKeyKind::HybridX25519Mlkem768
                && k.fingerprint == envelope.recipient_fingerprint
        })
        .ok_or_else(|| {
            format!(
                "No private hybrid key found in keystore matching fingerprint {}",
                envelope.recipient_fingerprint
            )
        })?;
    let x_sk = rec
        .x25519_secret_b64
        .as_deref()
        .ok_or_else(|| "Missing X25519 secret key".to_string())?;
    let ml_seed = rec
        .mlkem768_seed_b64
        .as_deref()
        .ok_or_else(|| "Missing ML-KEM-768 seed".to_string())?;
    hybrid_decrypt(x_sk, ml_seed, envelope)
}

pub fn decapsulate_with_stored_kem(key_id: &str, ciphertext_b64: &str) -> Result<String, String> {
    let _guard = KEYSTORE_LOCK.lock();
    let path = keystore_path()?;
    let ks = load_or_init_unlocked(&path)?;
    let rec = ks
        .keys
        .iter()
        .find(|k| k.id == key_id || k.fingerprint == key_id)
        .ok_or_else(|| format!("KEM key '{key_id}' not found in keystore"))?;
    let alg = match rec.kind {
        StoredKeyKind::MlKem512 => KemAlgorithm::MlKem512,
        StoredKeyKind::MlKem768 => KemAlgorithm::MlKem768,
        StoredKeyKind::MlKem1024 => KemAlgorithm::MlKem1024,
        _ => return Err(format!("Key '{key_id}' is not a standalone ML-KEM key")),
    };
    let seed = rec
        .seed_b64
        .as_deref()
        .ok_or_else(|| "ML-KEM seed missing".to_string())?;
    super::pqc::kem_decapsulate(alg, seed, ciphertext_b64)
}

pub fn seal_secret(
    name: &str,
    plaintext: &str,
    note: Option<&str>,
) -> Result<SealedSecretSummary, String> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err("Secret name cannot be empty".to_string());
    }
    if plaintext.is_empty() {
        return Err("Secret value cannot be empty".to_string());
    }

    let _guard = KEYSTORE_LOCK.lock();
    let path = keystore_path()?;
    let mut ks = load_or_init_unlocked(&path)?;
    let rec = ks
        .keys
        .iter()
        .find(|k| k.id == ks.active_hybrid_id)
        .ok_or_else(|| "Active Hybrid encryption key missing".to_string())?;
    let x_pk = rec
        .x25519_public_b64
        .as_deref()
        .ok_or_else(|| "Missing X25519 public key".to_string())?;
    let ml_ek = rec
        .mlkem768_public_b64
        .as_deref()
        .ok_or_else(|| "Missing ML-KEM-768 public key".to_string())?;

    let aad = format!("nexus-vault-secret:{trimmed_name}");
    let envelope = hybrid_encrypt(x_pk, ml_ek, plaintext.as_bytes(), Some(&aad))?;
    let now = Utc::now().to_rfc3339();
    let clean_note = note.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);

    let summary = if let Some(existing) = ks
        .secrets
        .iter_mut()
        .find(|s| s.name.eq_ignore_ascii_case(trimmed_name))
    {
        existing.envelope = envelope.clone();
        existing.note = clean_note.clone();
        existing.updated_at = now.clone();
        SealedSecretSummary {
            id: existing.id.clone(),
            name: existing.name.clone(),
            note: existing.note.clone(),
            algorithm: existing.envelope.algorithm.clone(),
            recipient_fingerprint: existing.envelope.recipient_fingerprint.clone(),
            created_at: existing.created_at.clone(),
            updated_at: existing.updated_at.clone(),
        }
    } else {
        let id = format!("sec_{}", &Uuid::new_v4().simple().to_string()[..12]);
        let item = SealedSecretRecord {
            id: id.clone(),
            name: trimmed_name.to_string(),
            note: clean_note.clone(),
            envelope: envelope.clone(),
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        let summary = SealedSecretSummary {
            id,
            name: trimmed_name.to_string(),
            note: clean_note,
            algorithm: envelope.algorithm,
            recipient_fingerprint: envelope.recipient_fingerprint,
            created_at: now.clone(),
            updated_at: now,
        };
        ks.secrets.push(item);
        summary
    };

    save_keystore_file(&path, &ks)?;
    Ok(summary)
}

pub fn unseal_secret(id_or_name: &str) -> Result<(SealedSecretSummary, String), String> {
    let target = id_or_name.trim();
    let _guard = KEYSTORE_LOCK.lock();
    let path = keystore_path()?;
    let ks = load_or_init_unlocked(&path)?;
    let secret = ks
        .secrets
        .iter()
        .find(|s| s.id == target || s.name.eq_ignore_ascii_case(target))
        .ok_or_else(|| format!("Sealed secret '{target}' not found"))?;
    let key = ks
        .keys
        .iter()
        .find(|k| {
            k.kind == StoredKeyKind::HybridX25519Mlkem768
                && k.fingerprint == secret.envelope.recipient_fingerprint
        })
        .ok_or_else(|| "Decryption key for this sealed secret is not in keystore".to_string())?;
    let x_sk = key
        .x25519_secret_b64
        .as_deref()
        .ok_or_else(|| "Missing X25519 secret key".to_string())?;
    let ml_seed = key
        .mlkem768_seed_b64
        .as_deref()
        .ok_or_else(|| "Missing ML-KEM-768 seed".to_string())?;
    let plain_bytes = hybrid_decrypt(x_sk, ml_seed, &secret.envelope)?;
    let plain_text = String::from_utf8(plain_bytes)
        .map_err(|_| "Unsealed secret is not valid UTF-8".to_string())?;
    let summary = SealedSecretSummary {
        id: secret.id.clone(),
        name: secret.name.clone(),
        note: secret.note.clone(),
        algorithm: secret.envelope.algorithm.clone(),
        recipient_fingerprint: secret.envelope.recipient_fingerprint.clone(),
        created_at: secret.created_at.clone(),
        updated_at: secret.updated_at.clone(),
    };
    Ok((summary, plain_text))
}

pub fn delete_secret(id_or_name: &str) -> Result<bool, String> {
    let target = id_or_name.trim();
    let _guard = KEYSTORE_LOCK.lock();
    let path = keystore_path()?;
    let mut ks = load_or_init_unlocked(&path)?;
    let before = ks.secrets.len();
    ks.secrets
        .retain(|s| s.id != target && !s.name.eq_ignore_ascii_case(target));
    let removed = ks.secrets.len() != before;
    if removed {
        save_keystore_file(&path, &ks)?;
    }
    Ok(removed)
}

pub fn active_hybrid_public_bundle() -> Result<HybridPublicBundle, String> {
    let snap = get_keystore_snapshot()?;
    let hyb = snap.identity_bundle.hybrid_encryption_key;
    Ok(HybridPublicBundle {
        version: 1,
        algorithm: "X25519+ML-KEM-768".to_string(),
        fingerprint: hyb.fingerprint,
        x25519_public_b64: hyb.x25519_public_b64.unwrap_or_default(),
        mlkem768_public_b64: hyb.mlkem768_public_b64.unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::test_support::with_home;

    #[test]
    fn keystore_initializes_signs_encrypts_rotates_and_seals_secrets() {
        let tmp = std::env::temp_dir().join(format!("nexus_pqc_ks_{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        with_home(&tmp, || {
            let snap = get_keystore_snapshot().expect("init keystore");
            assert_eq!(snap.keys.len(), 2);
            assert!(snap.identity_bundle.signing_key.is_active_identity);
            assert!(snap.identity_bundle.hybrid_encryption_key.is_active_identity);

            // Sign & verify with active Studio identity
            let msg = b"studio export payload";
            let sig = sign_with_studio_key(msg, "export", None).expect("sign");
            assert!(super::super::pqc::verify_signed_envelope(&sig, msg).unwrap());

            // Seal secret before rotation
            let sealed = seal_secret("GEMINI_BACKUP", "secret-val-123", Some("test"))
                .expect("seal secret");
            assert_eq!(sealed.name, "GEMINI_BACKUP");

            // Rotate active identity; old sealed secret must still unseal!
            let rotated = rotate_active_identity().expect("rotate");
            assert_ne!(rotated.active_dsa_id, snap.active_dsa_id);
            assert_ne!(rotated.active_hybrid_id, snap.active_hybrid_id);
            assert_eq!(rotated.keys.len(), 4);

            let (summary, plaintext) = unseal_secret("GEMINI_BACKUP").expect("unseal after rotate");
            assert_eq!(summary.id, sealed.id);
            assert_eq!(plaintext, "secret-val-123");

            // Encrypt & decrypt with Studio hybrid key
            let env = encrypt_with_studio_key(b"hello pqc", None, Some("ctx")).expect("encrypt");
            let dec = decrypt_with_studio_key(&env).expect("decrypt");
            assert_eq!(dec, b"hello pqc");

            // Delete secret
            assert!(delete_secret(&sealed.id).unwrap());
            assert!(unseal_secret(&sealed.id).is_err());
        });
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
