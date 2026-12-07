use super::routes::ConsoleResult;
use axum::Json;
use serde_json::json;

// ─────────────────────────────────────────────
// Post-Quantum Cryptography (PQC) Studio Endpoints
// ─────────────────────────────────────────────

pub(crate) async fn get_pqc_status() -> ConsoleResult {
    let tls = crate::crypto::tls::tls_posture();
    let res = tokio::task::spawn_blocking(crate::crypto::keystore::get_keystore_snapshot).await;
    match res {
        Ok(Ok(keystore)) => ConsoleResult::json(json!({
            "ok": true,
            "tls": tls,
            "keystore": keystore,
            "standards": {
                "kem": ["ML-KEM-512", "ML-KEM-768", "ML-KEM-1024"],
                "dsa": ["ML-DSA-44", "ML-DSA-65", "ML-DSA-87"],
                "hybrid": "X25519+ML-KEM-768+HKDF-SHA256+AES-256-GCM",
                "hashes": ["SHA3-256", "SHA3-512", "SHA-256"],
            }
        })),
        Ok(Err(e)) => ConsoleResult::err(e),
        Err(e) => ConsoleResult::err(format!("PQC status task failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PqcHashBody {
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) algorithm: Option<String>,
}

pub(crate) async fn post_pqc_hash(Json(body): Json<PqcHashBody>) -> ConsoleResult {
    let bytes = body.text.as_bytes();
    let sha3_256 = crate::crypto::pqc::sha3_256_hex(bytes);
    let sha3_512 = crate::crypto::pqc::sha3_512_hex(bytes);
    let sha256 = crate::crypto::pqc::sha256_hex(bytes);
    let selected = body
        .algorithm
        .as_deref()
        .and_then(crate::crypto::pqc::HashAlgorithm::parse)
        .unwrap_or(crate::crypto::pqc::HashAlgorithm::Sha3_256);

    ConsoleResult::json(json!({
        "ok": true,
        "algorithm": selected.as_str(),
        "digest": crate::crypto::pqc::hash_hex(selected, bytes),
        "sha3_256": sha3_256,
        "sha3_512": sha3_512,
        "sha256": sha256,
        "inputBytes": bytes.len(),
    }))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PqcKeyGenBody {
    #[serde(default)]
    pub(crate) algorithm: Option<String>,
    #[serde(default)]
    pub(crate) label: Option<String>,
    #[serde(default)]
    pub(crate) set_active: Option<bool>,
    #[serde(default)]
    pub(crate) ephemeral: Option<bool>,
}

pub(crate) async fn post_pqc_key_generate(Json(body): Json<PqcKeyGenBody>) -> ConsoleResult {
    let alg_raw = body
        .algorithm
        .unwrap_or_else(|| "hybrid-x25519-mlkem768".to_string());
    let Some(kind) = crate::crypto::keystore::StoredKeyKind::parse(&alg_raw) else {
        return ConsoleResult::err(format!("Unsupported PQC algorithm '{alg_raw}'"));
    };

    if body.ephemeral.unwrap_or(false) {
        let res = tokio::task::spawn_blocking(move || match kind {
            crate::crypto::keystore::StoredKeyKind::HybridX25519Mlkem768 => {
                crate::crypto::pqc::generate_hybrid_keypair().map(|kp| json!({ "ok": true, "ephemeral": true, "hybrid": kp }))
            }
            crate::crypto::keystore::StoredKeyKind::MlKem512
            | crate::crypto::keystore::StoredKeyKind::MlKem768
            | crate::crypto::keystore::StoredKeyKind::MlKem1024 => {
                let alg = match kind {
                    crate::crypto::keystore::StoredKeyKind::MlKem512 => crate::crypto::pqc::KemAlgorithm::MlKem512,
                    crate::crypto::keystore::StoredKeyKind::MlKem768 => crate::crypto::pqc::KemAlgorithm::MlKem768,
                    _ => crate::crypto::pqc::KemAlgorithm::MlKem1024,
                };
                crate::crypto::pqc::generate_kem_keypair(alg).map(|kp| json!({ "ok": true, "ephemeral": true, "kem": kp }))
            }
            crate::crypto::keystore::StoredKeyKind::MlDsa44
            | crate::crypto::keystore::StoredKeyKind::MlDsa65
            | crate::crypto::keystore::StoredKeyKind::MlDsa87 => {
                let alg = match kind {
                    crate::crypto::keystore::StoredKeyKind::MlDsa44 => crate::crypto::pqc::DsaAlgorithm::MlDsa44,
                    crate::crypto::keystore::StoredKeyKind::MlDsa65 => crate::crypto::pqc::DsaAlgorithm::MlDsa65,
                    _ => crate::crypto::pqc::DsaAlgorithm::MlDsa87,
                };
                crate::crypto::pqc::generate_dsa_keypair(alg).map(|kp| json!({ "ok": true, "ephemeral": true, "dsa": kp }))
            }
        })
        .await;
        return match res {
            Ok(Ok(val)) => ConsoleResult::json(val),
            Ok(Err(e)) => ConsoleResult::err(e),
            Err(e) => ConsoleResult::err(format!("Key generation failed: {e}")),
        };
    }

    let label = body.label;
    let set_active = body.set_active.unwrap_or(false);
    let res = tokio::task::spawn_blocking(move || {
        crate::crypto::keystore::generate_stored_key(kind, label.as_deref(), set_active)
    })
    .await;
    match res {
        Ok(Ok(key)) => ConsoleResult::json(json!({ "ok": true, "ephemeral": false, "key": key })),
        Ok(Err(e)) => ConsoleResult::err(e),
        Err(e) => ConsoleResult::err(format!("Key generation failed: {e}")),
    }
}

pub(crate) async fn post_pqc_key_rotate() -> ConsoleResult {
    let res = tokio::task::spawn_blocking(crate::crypto::keystore::rotate_active_identity).await;
    match res {
        Ok(Ok(keystore)) => ConsoleResult::json(json!({ "ok": true, "keystore": keystore })),
        Ok(Err(e)) => ConsoleResult::err(e),
        Err(e) => ConsoleResult::err(format!("Key rotation failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PqcKemEncapsulateBody {
    #[serde(default)]
    pub(crate) algorithm: Option<String>,
    pub(crate) encapsulation_key: String,
}

pub(crate) async fn post_pqc_kem_encapsulate(Json(body): Json<PqcKemEncapsulateBody>) -> ConsoleResult {
    let alg = body
        .algorithm
        .as_deref()
        .and_then(crate::crypto::pqc::KemAlgorithm::parse)
        .unwrap_or(crate::crypto::pqc::KemAlgorithm::MlKem768);
    let ek = body.encapsulation_key;
    let res = tokio::task::spawn_blocking(move || crate::crypto::pqc::kem_encapsulate(alg, &ek)).await;
    match res {
        Ok(Ok(out)) => ConsoleResult::json(json!({ "ok": true, "result": out })),
        Ok(Err(e)) => ConsoleResult::err(e),
        Err(e) => ConsoleResult::err(format!("ML-KEM encapsulate failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PqcKemDecapsulateBody {
    #[serde(default)]
    pub(crate) algorithm: Option<String>,
    #[serde(default)]
    pub(crate) key_id: Option<String>,
    #[serde(default)]
    pub(crate) seed: Option<String>,
    pub(crate) ciphertext: String,
}

pub(crate) async fn post_pqc_kem_decapsulate(Json(body): Json<PqcKemDecapsulateBody>) -> ConsoleResult {
    let alg = body
        .algorithm
        .as_deref()
        .and_then(crate::crypto::pqc::KemAlgorithm::parse)
        .unwrap_or(crate::crypto::pqc::KemAlgorithm::MlKem768);
    let ct = body.ciphertext;
    let key_id = body.key_id;
    let seed = body.seed;
    let res = tokio::task::spawn_blocking(move || {
        if let Some(kid) = key_id.as_deref().filter(|s| !s.trim().is_empty()) {
            crate::crypto::keystore::decapsulate_with_stored_kem(kid, &ct)
        } else if let Some(s) = seed.as_deref().filter(|s| !s.trim().is_empty()) {
            crate::crypto::pqc::kem_decapsulate(alg, s, &ct)
        } else {
            Err("Provide either 'keyId' from keystore or explicit 'seed'.".to_string())
        }
    })
    .await;
    match res {
        Ok(Ok(shared_secret_b64)) => ConsoleResult::json(json!({
            "ok": true,
            "algorithm": alg.as_str(),
            "sharedSecretB64": shared_secret_b64,
        })),
        Ok(Err(e)) => ConsoleResult::err(e),
        Err(e) => ConsoleResult::err(format!("ML-KEM decapsulate failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PqcHybridEncryptBody {
    pub(crate) plaintext: String,
    #[serde(default)]
    pub(crate) public_bundle: Option<String>,
    #[serde(default)]
    pub(crate) key_id: Option<String>,
    #[serde(default)]
    pub(crate) aad: Option<String>,
}

pub(crate) async fn post_pqc_hybrid_encrypt(Json(body): Json<PqcHybridEncryptBody>) -> ConsoleResult {
    let pt = body.plaintext;
    let bundle = body.public_bundle.filter(|s| !s.trim().is_empty());
    let key_id = body.key_id.filter(|s| !s.trim().is_empty());
    let aad = body.aad;
    let res = tokio::task::spawn_blocking(move || {
        if let Some(b) = bundle {
            crate::crypto::pqc::hybrid_encrypt_bundle(&b, pt.as_bytes(), aad.as_deref())
        } else {
            crate::crypto::keystore::encrypt_with_studio_key(
                pt.as_bytes(),
                key_id.as_deref(),
                aad.as_deref(),
            )
        }
    })
    .await;
    match res {
        Ok(Ok(envelope)) => ConsoleResult::json(json!({ "ok": true, "envelope": envelope })),
        Ok(Err(e)) => ConsoleResult::err(e),
        Err(e) => ConsoleResult::err(format!("Hybrid encryption failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PqcHybridDecryptBody {
    pub(crate) envelope: serde_json::Value,
    #[serde(default)]
    pub(crate) x25519_secret_b64: Option<String>,
    #[serde(default)]
    pub(crate) mlkem768_seed_b64: Option<String>,
}

pub(crate) async fn post_pqc_hybrid_decrypt(Json(body): Json<PqcHybridDecryptBody>) -> ConsoleResult {
    let envelope: crate::crypto::pqc::HybridEnvelopeV1 = match body.envelope {
        serde_json::Value::String(s) => match serde_json::from_str(&s) {
            Ok(v) => v,
            Err(e) => return ConsoleResult::err(format!("Invalid HybridEnvelopeV1 JSON: {e}")),
        },
        other => match serde_json::from_value(other) {
            Ok(v) => v,
            Err(e) => return ConsoleResult::err(format!("Invalid HybridEnvelopeV1 payload: {e}")),
        },
    };
    let x_sk = body.x25519_secret_b64.filter(|s| !s.trim().is_empty());
    let ml_seed = body.mlkem768_seed_b64.filter(|s| !s.trim().is_empty());
    let res = tokio::task::spawn_blocking(move || {
        let plain_bytes = match (x_sk, ml_seed) {
            (Some(x), Some(m)) => crate::crypto::pqc::hybrid_decrypt(&x, &m, &envelope)?,
            _ => crate::crypto::keystore::decrypt_with_studio_key(&envelope)?,
        };
        let utf8 = String::from_utf8(plain_bytes).map_err(|_| {
            "Decrypted payload is binary (not valid UTF-8 text)".to_string()
        })?;
        Ok::<_, String>((utf8, envelope.recipient_fingerprint, envelope.aad))
    })
    .await;
    match res {
        Ok(Ok((plaintext, recipient_fingerprint, aad))) => ConsoleResult::json(json!({
            "ok": true,
            "plaintext": plaintext,
            "recipientFingerprint": recipient_fingerprint,
            "aad": aad,
        })),
        Ok(Err(e)) => ConsoleResult::err(e),
        Err(e) => ConsoleResult::err(format!("Hybrid decryption failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PqcDsaSignBody {
    pub(crate) message: String,
    #[serde(default)]
    pub(crate) context: Option<String>,
    #[serde(default)]
    pub(crate) key_id: Option<String>,
}

pub(crate) async fn post_pqc_dsa_sign(Json(body): Json<PqcDsaSignBody>) -> ConsoleResult {
    let msg = body.message;
    let ctx = body
        .context
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "nexus-studio-v1".to_string());
    let key_id = body.key_id.filter(|s| !s.trim().is_empty());
    let res = tokio::task::spawn_blocking(move || {
        crate::crypto::keystore::sign_with_studio_key(msg.as_bytes(), &ctx, key_id.as_deref())
    })
    .await;
    match res {
        Ok(Ok(envelope)) => ConsoleResult::json(json!({ "ok": true, "envelope": envelope })),
        Ok(Err(e)) => ConsoleResult::err(e),
        Err(e) => ConsoleResult::err(format!("ML-DSA signing failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PqcDsaVerifyBody {
    pub(crate) message: String,
    #[serde(default)]
    pub(crate) envelope: Option<serde_json::Value>,
    #[serde(default)]
    pub(crate) algorithm: Option<String>,
    #[serde(default)]
    pub(crate) verifying_key: Option<String>,
    #[serde(default)]
    pub(crate) signature: Option<String>,
    #[serde(default)]
    pub(crate) context: Option<String>,
}

pub(crate) async fn post_pqc_dsa_verify(Json(body): Json<PqcDsaVerifyBody>) -> ConsoleResult {
    let msg = body.message;
    let env_val = body.envelope;
    let alg_opt = body.algorithm;
    let vk_opt = body.verifying_key;
    let sig_opt = body.signature;
    let ctx_opt = body.context;
    let res = tokio::task::spawn_blocking(move || {
        if let Some(ev) = env_val {
            let env: crate::crypto::pqc::SignedEnvelopeV1 = match ev {
                serde_json::Value::String(s) => serde_json::from_str(&s)
                    .map_err(|e| format!("Invalid SignedEnvelopeV1 JSON: {e}"))?,
                other => serde_json::from_value(other)
                    .map_err(|e| format!("Invalid SignedEnvelopeV1 payload: {e}"))?,
            };
            let valid = crate::crypto::pqc::verify_signed_envelope(&env, msg.as_bytes())?;
            Ok::<_, String>(json!({
                "ok": true,
                "valid": valid,
                "algorithm": env.algorithm,
                "keyFingerprint": env.key_fingerprint,
                "context": env.context,
                "messageSha3_256": env.message_sha3_256,
            }))
        } else {
            let vk = vk_opt
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "Provide 'envelope' or ('verifyingKey' + 'signature')".to_string())?;
            let sig = sig_opt
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "Provide 'signature'".to_string())?;
            let alg = alg_opt
                .as_deref()
                .and_then(crate::crypto::pqc::DsaAlgorithm::parse)
                .unwrap_or(crate::crypto::pqc::DsaAlgorithm::MlDsa65);
            let ctx = ctx_opt
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "nexus-studio-v1".to_string());
            let valid =
                crate::crypto::pqc::dsa_verify(alg, &vk, msg.as_bytes(), &sig, &ctx)?;
            Ok(json!({
                "ok": true,
                "valid": valid,
                "algorithm": alg,
                "context": ctx,
                "messageSha3_256": crate::crypto::pqc::sha3_256_hex(msg.as_bytes()),
            }))
        }
    })
    .await;
    match res {
        Ok(Ok(val)) => ConsoleResult::json(val),
        Ok(Err(e)) => ConsoleResult::err(e),
        Err(e) => ConsoleResult::err(format!("ML-DSA verification failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PqcVaultSealBody {
    pub(crate) name: String,
    pub(crate) value: String,
    #[serde(default)]
    pub(crate) note: Option<String>,
}

pub(crate) async fn post_pqc_vault_seal(Json(body): Json<PqcVaultSealBody>) -> ConsoleResult {
    let res = tokio::task::spawn_blocking(move || {
        crate::crypto::keystore::seal_secret(&body.name, &body.value, body.note.as_deref())
    })
    .await;
    match res {
        Ok(Ok(secret)) => ConsoleResult::json(json!({ "ok": true, "secret": secret })),
        Ok(Err(e)) => ConsoleResult::err(e),
        Err(e) => ConsoleResult::err(format!("Failed to seal secret: {e}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PqcVaultUnsealBody {
    pub(crate) target: String,
}

pub(crate) async fn post_pqc_vault_unseal(Json(body): Json<PqcVaultUnsealBody>) -> ConsoleResult {
    let res = tokio::task::spawn_blocking(move || crate::crypto::keystore::unseal_secret(&body.target))
        .await;
    match res {
        Ok(Ok((secret, value))) => ConsoleResult::json(json!({
            "ok": true,
            "secret": secret,
            "value": value,
        })),
        Ok(Err(e)) => ConsoleResult::err(e),
        Err(e) => ConsoleResult::err(format!("Failed to unseal secret: {e}")),
    }
}

pub(crate) async fn delete_pqc_vault_secret(axum::extract::Path(id): axum::extract::Path<String>) -> ConsoleResult {
    let res = tokio::task::spawn_blocking(move || crate::crypto::keystore::delete_secret(&id)).await;
    match res {
        Ok(Ok(deleted)) => ConsoleResult::json(json!({ "ok": deleted, "deleted": deleted })),
        Ok(Err(e)) => ConsoleResult::err(e),
        Err(e) => ConsoleResult::err(format!("Failed to delete sealed secret: {e}")),
    }
}

