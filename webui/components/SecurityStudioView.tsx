"use client";

import { useCallback, useEffect, useId, useState } from "react";
import {
  ShieldCheck,
  Lock,
  Unlock,
  FileSignature,
  CheckCircle2,
  XCircle,
  KeyRound,
  RefreshCw,
  Copy,
  Download,
  Eye,
  EyeOff,
  Trash2,
  Plus,
  Hash,
  GlobeLock,
  Sparkles,
  AlertTriangle,
} from "lucide-react";
import { api } from "@/lib/api";
import { pushToast } from "@/lib/store";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import type {
  HybridEnvelopeWire,
  PqcHashResultWire,
  PqcKeyMetadataWire,
  PqcStatusWire,
  SignedEnvelopeWire,
} from "@/types/wire";

type SecurityTab = "protect" | "sign" | "vault" | "posture";

const KEY_ALG_OPTIONS = [
  { value: "hybrid-x25519-mlkem768", label: "Hybrid X25519 + ML-KEM-768 (Encryption)" },
  { value: "ml-dsa-65", label: "ML-DSA-65 · NIST Cat 3 (Signatures)" },
  { value: "ml-dsa-44", label: "ML-DSA-44 · NIST Cat 2 (Fast Signatures)" },
  { value: "ml-dsa-87", label: "ML-DSA-87 · NIST Cat 5 (High Security)" },
  { value: "ml-kem-768", label: "ML-KEM-768 · NIST Cat 3 (KEM)" },
  { value: "ml-kem-512", label: "ML-KEM-512 · NIST Cat 1 (KEM)" },
  { value: "ml-kem-1024", label: "ML-KEM-1024 · NIST Cat 5 (KEM)" },
];

export default function SecurityStudioView() {
  const baseId = useId();
  const [activeTab, setActiveTab] = useState<SecurityTab>("protect");
  const [status, setStatus] = useState<PqcStatusWire | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const loadStatus = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await api.pqcStatus();
      setStatus(res);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Could not load PQC status");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    let alive = true;
    api
      .pqcStatus()
      .then((res) => {
        if (alive) {
          setStatus(res);
          setError(null);
        }
      })
      .catch((e: unknown) => {
        if (alive) {
          setError(e instanceof Error ? e.message : "Could not load PQC status");
        }
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, []);

  const copyText = async (text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      pushToast(`Copied ${label} to clipboard`, "success");
    } catch {
      pushToast(`Could not copy ${label}`, "error");
    }
  };

  // ── Tab 1: Protect (Hybrid Encryption & Decryption) ──────────────────────
  const [protectMode, setProtectMode] = useState<"encrypt" | "decrypt">("encrypt");
  const [plaintext, setPlaintext] = useState("");
  const [aad, setAad] = useState("");
  const [recipientChoice, setRecipientChoice] = useState<string>("studio-active");
  const [externalBundle, setExternalBundle] = useState("");
  const [encryptedEnvelope, setEncryptedEnvelope] = useState<HybridEnvelopeWire | null>(null);
  const [decryptInput, setDecryptInput] = useState("");
  const [decryptedResult, setDecryptedResult] = useState<{
    plaintext: string;
    recipientFingerprint: string;
    aad?: string;
  } | null>(null);
  const [protectBusy, setProtectBusy] = useState(false);

  const hybridKeys = (status?.keystore.keys ?? []).filter(
    (k) => k.kind === "hybrid-x25519-mlkem768",
  );

  const handleEncrypt = async () => {
    if (!plaintext.trim()) return;
    setProtectBusy(true);
    setError(null);
    try {
      const res = await api.pqcHybridEncrypt({
        plaintext,
        aad: aad.trim() || undefined,
        keyId:
          recipientChoice !== "studio-active" && recipientChoice !== "external"
            ? recipientChoice
            : undefined,
        publicBundle: recipientChoice === "external" ? externalBundle.trim() : undefined,
      });
      setEncryptedEnvelope(res.envelope);
      pushToast("Sealed payload with X25519 + ML-KEM-768 + AES-256-GCM", "success");
    } catch (e) {
      const msg = e instanceof Error ? e.message : "Encryption failed";
      setError(msg);
      pushToast(msg, "error");
    } finally {
      setProtectBusy(false);
    }
  };

  const handleDecrypt = async () => {
    if (!decryptInput.trim()) return;
    setProtectBusy(true);
    setError(null);
    try {
      const res = await api.pqcHybridDecrypt({ envelope: decryptInput.trim() });
      setDecryptedResult({
        plaintext: res.plaintext,
        recipientFingerprint: res.recipientFingerprint,
        aad: res.aad,
      });
      pushToast("Decrypted and verified hybrid ciphertext", "success");
    } catch (e) {
      const msg = e instanceof Error ? e.message : "Decryption failed";
      setError(msg);
      setDecryptedResult(null);
      pushToast(msg, "error");
    } finally {
      setProtectBusy(false);
    }
  };

  // ── Tab 2: Sign & Verify (ML-DSA FIPS 204) ───────────────────────────────
  const [signMode, setSignMode] = useState<"sign" | "verify">("sign");
  const [signMessage, setSignMessage] = useState("");
  const [signContext, setSignContext] = useState("nexus-studio-v1");
  const [signKeyId, setSignKeyId] = useState<string>("studio-active");
  const [signedEnvelope, setSignedEnvelope] = useState<SignedEnvelopeWire | null>(null);
  const [verifyMessage, setVerifyMessage] = useState("");
  const [verifyEnvelopeInput, setVerifyEnvelopeInput] = useState("");
  const [verifyStatus, setVerifyStatus] = useState<{
    valid: boolean;
    algorithm: string;
    keyFingerprint?: string;
    context?: string;
    messageSha3_256?: string;
  } | null>(null);
  const [signBusy, setSignBusy] = useState(false);

  const dsaKeys = (status?.keystore.keys ?? []).filter((k) => k.kind.startsWith("ml-dsa-"));

  const handleSign = async () => {
    if (!signMessage.trim()) return;
    setSignBusy(true);
    setError(null);
    try {
      const res = await api.pqcDsaSign({
        message: signMessage,
        context: signContext.trim() || "nexus-studio-v1",
        keyId: signKeyId !== "studio-active" ? signKeyId : undefined,
      });
      setSignedEnvelope(res.envelope);
      pushToast(`Signed message with ${res.envelope.algorithm}`, "success");
    } catch (e) {
      const msg = e instanceof Error ? e.message : "Signing failed";
      setError(msg);
      pushToast(msg, "error");
    } finally {
      setSignBusy(false);
    }
  };

  const handleVerify = async () => {
    if (!verifyEnvelopeInput.trim()) return;
    setSignBusy(true);
    setError(null);
    try {
      const res = await api.pqcDsaVerify({
        message: verifyMessage,
        envelope: verifyEnvelopeInput.trim(),
      });
      setVerifyStatus({
        valid: res.valid,
        algorithm: res.algorithm,
        keyFingerprint: res.keyFingerprint,
        context: res.context,
        messageSha3_256: res.messageSha3_256,
      });
      pushToast(
        res.valid ? "ML-DSA signature verified authentic" : "Signature verification FAILED",
        res.valid ? "success" : "error",
      );
    } catch (e) {
      const msg = e instanceof Error ? e.message : "Verification failed";
      setError(msg);
      setVerifyStatus(null);
      pushToast(msg, "error");
    } finally {
      setSignBusy(false);
    }
  };

  // ── Tab 3: Keys & Sealed Secrets Vault ───────────────────────────────────
  const [newKeyAlg, setNewKeyAlg] = useState("hybrid-x25519-mlkem768");
  const [newKeyLabel, setNewKeyLabel] = useState("");
  const [newKeySetActive, setNewKeySetActive] = useState(false);
  const [confirmRotate, setConfirmRotate] = useState(false);
  const [secretName, setSecretName] = useState("");
  const [secretValue, setSecretValue] = useState("");
  const [secretNote, setSecretNote] = useState("");
  const [showSecretInput, setShowSecretInput] = useState(false);
  const [unsealedSecrets, setUnsealedSecrets] = useState<Record<string, string>>({});
  const [vaultBusy, setVaultBusy] = useState(false);

  const handleGenerateKey = async () => {
    setVaultBusy(true);
    setError(null);
    try {
      await api.pqcGenerateKey({
        algorithm: newKeyAlg,
        label: newKeyLabel.trim() || undefined,
        setActive: newKeySetActive,
      });
      setNewKeyLabel("");
      setNewKeySetActive(false);
      await loadStatus();
      pushToast("Generated new PQC key in local keystore", "success");
    } catch (e) {
      const msg = e instanceof Error ? e.message : "Key generation failed";
      setError(msg);
      pushToast(msg, "error");
    } finally {
      setVaultBusy(false);
    }
  };

  const handleRotateIdentity = async () => {
    setVaultBusy(true);
    setError(null);
    try {
      await api.pqcRotateKeys();
      setConfirmRotate(false);
      await loadStatus();
      pushToast("Rotated Studio ML-DSA-65 + Hybrid identities", "success");
    } catch (e) {
      const msg = e instanceof Error ? e.message : "Key rotation failed";
      setError(msg);
      pushToast(msg, "error");
    } finally {
      setVaultBusy(false);
    }
  };

  const handleSealSecret = async () => {
    if (!secretName.trim() || !secretValue.trim()) return;
    setVaultBusy(true);
    setError(null);
    try {
      await api.pqcVaultSeal({
        name: secretName.trim(),
        value: secretValue,
        note: secretNote.trim() || undefined,
      });
      setSecretName("");
      setSecretValue("");
      setSecretNote("");
      await loadStatus();
      pushToast("Secret sealed with Hybrid X25519 + ML-KEM-768", "success");
    } catch (e) {
      const msg = e instanceof Error ? e.message : "Could not seal secret";
      setError(msg);
      pushToast(msg, "error");
    } finally {
      setVaultBusy(false);
    }
  };

  const handleToggleRevealSecret = async (id: string) => {
    if (id in unsealedSecrets) {
      setUnsealedSecrets((prev) => {
        const next = { ...prev };
        delete next[id];
        return next;
      });
      return;
    }
    setVaultBusy(true);
    try {
      const res = await api.pqcVaultUnseal(id);
      setUnsealedSecrets((prev) => ({ ...prev, [id]: res.value }));
    } catch (e) {
      pushToast(e instanceof Error ? e.message : "Failed to unseal secret", "error");
    } finally {
      setVaultBusy(false);
    }
  };

  const handleDeleteSecret = async (id: string, name: string) => {
    setVaultBusy(true);
    try {
      await api.pqcVaultDelete(id);
      setUnsealedSecrets((prev) => {
        const next = { ...prev };
        delete next[id];
        return next;
      });
      await loadStatus();
      pushToast(`Removed sealed secret '${name}'`);
    } catch (e) {
      pushToast(e instanceof Error ? e.message : "Failed to remove secret", "error");
    } finally {
      setVaultBusy(false);
    }
  };

  // ── Tab 4: Hash, ML-KEM Lab & TLS Posture ────────────────────────────────
  const [hashInput, setHashInput] = useState("");
  const [hashResult, setHashResult] = useState<PqcHashResultWire | null>(null);
  const [hashBusy, setHashBusy] = useState(false);
  const [kemAlg, setKemAlg] = useState<"ML-KEM-512" | "ML-KEM-768" | "ML-KEM-1024">("ML-KEM-768");
  const [kemLabBusy, setKemLabBusy] = useState(false);
  const [kemLabResult, setKemLabResult] = useState<{
    algorithm: string;
    fingerprint: string;
    ciphertextBytes: number;
    encapsulatedSecret: string;
    decapsulatedSecret: string;
    matched: boolean;
  } | null>(null);

  const handleComputeHashes = async () => {
    if (!hashInput) return;
    setHashBusy(true);
    try {
      const res = await api.pqcHash(hashInput, "SHA3-256");
      setHashResult(res);
    } catch (e) {
      pushToast(e instanceof Error ? e.message : "Hash failed", "error");
    } finally {
      setHashBusy(false);
    }
  };

  const handleRunKemRoundtrip = async () => {
    setKemLabBusy(true);
    try {
      const kp = await api.pqcGenerateKey({ algorithm: kemAlg, ephemeral: true });
      const kem = kp.kem;
      if (!kem) throw new Error("Missing ephemeral ML-KEM keypair");
      const enc = await api.pqcKemEncapsulate(kem.encapsulationKeyB64, kemAlg);
      const dec = await api.pqcKemDecapsulate({
        algorithm: kemAlg,
        seed: kem.seedB64,
        ciphertext: enc.result.ciphertextB64,
      });
      setKemLabResult({
        algorithm: kemAlg,
        fingerprint: kem.fingerprint,
        ciphertextBytes: enc.result.ciphertextBytes,
        encapsulatedSecret: enc.result.sharedSecretB64,
        decapsulatedSecret: dec.sharedSecretB64,
        matched: enc.result.sharedSecretB64 === dec.sharedSecretB64,
      });
      pushToast(`${kemAlg} encapsulation + decapsulation verified`, "success");
    } catch (e) {
      pushToast(e instanceof Error ? e.message : "ML-KEM test failed", "error");
    } finally {
      setKemLabBusy(false);
    }
  };

  const downloadJson = (data: unknown, filename: string) => {
    const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
    pushToast(`Downloaded ${filename}`, "success");
  };

  const identity = status?.keystore.identityBundle;

  return (
    <div className="flex flex-col h-full text-xs">
      {/* Studio PQC Summary Strip */}
      <div className="border-b border-line bg-surface-2/60 px-3.5 py-2.5 space-y-2 shrink-0">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2 min-w-0">
            <ShieldCheck size={15} strokeWidth={1.5} className="text-live shrink-0" />
            <div className="min-w-0">
              <div className="font-semibold text-fg truncate">Post-Quantum Security Studio</div>
              <div className="text-[11px] text-fg-subtle truncate">
                NIST FIPS 203 (ML-KEM) · FIPS 204 (ML-DSA) · Hybrid X25519
              </div>
            </div>
          </div>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            onClick={() => void loadStatus()}
            disabled={loading}
            aria-label="Refresh PQC security posture"
            title="Refresh PQC status"
          >
            <RefreshCw size={13} className={loading ? "animate-spin text-live" : "text-fg-muted"} />
          </Button>
        </div>

        {/* Live TLS & Identity Quick Indicators */}
        <div className="flex flex-wrap items-center gap-1.5">
          <Badge
            variant="outline"
            className={`text-[10.5px] font-mono gap-1 ${
              status?.tls.postQuantumKexEnabled
                ? "border-live/40 bg-live-soft text-live"
                : "border-attn/40 bg-attn-soft text-attn"
            }`}
          >
            <GlobeLock size={11} />
            {status ? `TLS 1.3 · ${status.tls.preferredKxGroup}` : "Checking TLS…"}
          </Badge>
          {identity && (
            <Badge variant="secondary" className="text-[10.5px] font-mono truncate max-w-full">
              ID · {identity.signingKey.fingerprint}
            </Badge>
          )}
        </div>
      </div>

      {/* Sub-navigation Tabs */}
      <div
        role="tablist"
        aria-label="Post-Quantum Cryptography workflows"
        className="flex items-center gap-1 overflow-x-auto border-b border-line bg-surface-1 px-2.5 pt-1.5 shrink-0 no-scrollbar"
      >
        {(
          [
            { id: "protect", label: "Protect", icon: Lock },
            { id: "sign", label: "Sign & Verify", icon: FileSignature },
            { id: "vault", label: "Keys & Vault", icon: KeyRound },
            { id: "posture", label: "Hash & TLS", icon: Hash },
          ] as const
        ).map((tab) => {
          const Icon = tab.icon;
          const selected = activeTab === tab.id;
          return (
            <button
              key={tab.id}
              id={`${baseId}-tab-${tab.id}`}
              type="button"
              role="tab"
              aria-selected={selected}
              aria-controls={`${baseId}-panel-${tab.id}`}
              onClick={() => setActiveTab(tab.id)}
              className={`flex items-center gap-1.5 shrink-0 px-2.5 py-1.5 text-[11.5px] font-medium whitespace-nowrap border-b-2 transition ${
                selected
                  ? "border-live text-fg bg-surface-2/50 rounded-t"
                  : "border-transparent text-fg-muted hover:text-fg"
              }`}
            >
              <Icon size={12} strokeWidth={1.5} className={selected ? "text-live" : "text-fg-subtle"} />
              <span>{tab.label}</span>
            </button>
          );
        })}
      </div>

      {/* Error feedback (live region) */}
      {error && (
        <div
          role="alert"
          className="mx-3 mt-3 flex items-start gap-2 rounded-lg border border-err/35 bg-err-soft px-3 py-2 text-[11.5px] text-err"
        >
          <AlertTriangle size={14} className="shrink-0 mt-0.5" />
          <span className="flex-1 break-words">{error}</span>
          <button
            type="button"
            onClick={() => setError(null)}
            className="text-[10.5px] underline hover:no-underline"
          >
            Dismiss
          </button>
        </div>
      )}

      {/* Main Scroll Body */}
      <div className="flex-1 overflow-y-auto p-3.5 space-y-4">
        {/* ─── TAB 1: PROTECT (HYBRID ENCRYPTION) ─── */}
        {activeTab === "protect" && (
          <div
            id={`${baseId}-panel-protect`}
            role="tabpanel"
            aria-labelledby={`${baseId}-tab-protect`}
            className="space-y-3.5"
          >
            <div className="rounded-lg border border-line bg-surface-2/60 px-3 py-2 text-[11.5px] text-fg-muted leading-relaxed">
              Combines classical <span className="font-mono text-fg">X25519</span> with{" "}
              <span className="font-mono text-fg">ML-KEM-768</span> + HKDF-SHA256 + AES-256-GCM so payloads stay private against both classical and quantum attacks.
            </div>

            {/* Encrypt / Decrypt switcher */}
            <div className="grid grid-cols-2 gap-1 rounded-lg border border-line bg-surface-2 p-1">
              <button
                type="button"
                onClick={() => setProtectMode("encrypt")}
                className={`flex items-center justify-center gap-1.5 h-7 rounded-md font-medium transition ${
                  protectMode === "encrypt"
                    ? "bg-surface-1 text-fg shadow-sm"
                    : "text-fg-muted hover:text-fg"
                }`}
              >
                <Lock size={12} />
                <span>Encrypt data</span>
              </button>
              <button
                type="button"
                onClick={() => setProtectMode("decrypt")}
                className={`flex items-center justify-center gap-1.5 h-7 rounded-md font-medium transition ${
                  protectMode === "decrypt"
                    ? "bg-surface-1 text-fg shadow-sm"
                    : "text-fg-muted hover:text-fg"
                }`}
              >
                <Unlock size={12} />
                <span>Decrypt envelope</span>
              </button>
            </div>

            {protectMode === "encrypt" ? (
              <div className="space-y-3">
                <div>
                  <label htmlFor={`${baseId}-recipient`} className="block mb-1 font-medium text-fg">
                    Recipient key
                  </label>
                  <select
                    id={`${baseId}-recipient`}
                    value={recipientChoice}
                    onChange={(e) => setRecipientChoice(e.target.value)}
                    className="h-8 w-full rounded-md border border-field-edge bg-surface-2 px-2.5 text-xs text-fg outline-none focus:border-live"
                  >
                    <option value="studio-active">
                      Studio active identity ({identity?.hybridEncryptionKey.fingerprint ?? "loading"})
                    </option>
                    {hybridKeys.map((k) => (
                      <option key={k.id} value={k.id}>
                        {k.label} · {k.fingerprint}
                      </option>
                    ))}
                    <option value="external">External public bundle (paste Base64)</option>
                  </select>
                </div>

                {recipientChoice === "external" && (
                  <div>
                    <label htmlFor={`${baseId}-ext-bundle`} className="block mb-1 font-medium text-fg">
                      Recipient public bundle (Base64)
                    </label>
                    <textarea
                      id={`${baseId}-ext-bundle`}
                      rows={3}
                      value={externalBundle}
                      onChange={(e) => setExternalBundle(e.target.value)}
                      placeholder="Paste colleague's Hybrid Public Bundle…"
                      className="w-full rounded-md border border-field-edge bg-surface-2 p-2.5 font-mono text-[11px] text-fg outline-none focus:border-live"
                    />
                  </div>
                )}

                <div>
                  <div className="flex items-center justify-between mb-1">
                    <label htmlFor={`${baseId}-plaintext`} className="font-medium text-fg">
                      Message or secret to seal
                    </label>
                    <button
                      type="button"
                      onClick={() => {
                        setPlaintext("CONFIDENTIAL: PQC transition rollout key-id=studio-2026");
                        setAad("nexus-release-v1");
                      }}
                      className="flex items-center gap-1 text-[11px] text-live hover:underline"
                    >
                      <Sparkles size={11} />
                      <span>Use sample</span>
                    </button>
                  </div>
                  <textarea
                    id={`${baseId}-plaintext`}
                    rows={4}
                    value={plaintext}
                    onChange={(e) => setPlaintext(e.target.value)}
                    placeholder="Enter text, API credentials, or config to encrypt with hybrid PQC…"
                    className="w-full rounded-md border border-field-edge bg-surface-2 p-2.5 font-mono text-[11.5px] text-fg outline-none focus:border-live"
                  />
                </div>

                <div>
                  <label htmlFor={`${baseId}-aad`} className="block mb-1 font-medium text-fg-muted">
                    Authenticated metadata / AAD (optional)
                  </label>
                  <input
                    id={`${baseId}-aad`}
                    type="text"
                    value={aad}
                    onChange={(e) => setAad(e.target.value)}
                    placeholder="e.g. environment=production"
                    className="h-8 w-full rounded-md border border-field-edge bg-surface-2 px-2.5 font-mono text-[11px] text-fg outline-none focus:border-live"
                  />
                </div>

                <Button
                  type="button"
                  onClick={() => void handleEncrypt()}
                  disabled={protectBusy || !plaintext.trim()}
                  className="w-full gap-1.5"
                >
                  <Lock size={13} />
                  <span>{protectBusy ? "Sealing payload…" : "Encrypt with X25519 + ML-KEM-768"}</span>
                </Button>

                {encryptedEnvelope && (
                  <div className="rounded-lg border border-live/30 bg-surface-2 p-3 space-y-2.5">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-medium text-live flex items-center gap-1.5">
                        <CheckCircle2 size={13} />
                        Sealed Hybrid Envelope
                      </span>
                      <div className="flex items-center gap-1.5">
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          onClick={() =>
                            void copyText(JSON.stringify(encryptedEnvelope, null, 2), "hybrid envelope")
                          }
                          className="h-6 px-2 text-[11px] gap-1"
                        >
                          <Copy size={11} />
                          <span>Copy</span>
                        </Button>
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          onClick={() => downloadJson(encryptedEnvelope, "sealed-payload.pqc.json")}
                          className="h-6 px-2 text-[11px] gap-1"
                        >
                          <Download size={11} />
                          <span>Save</span>
                        </Button>
                        <Button
                          type="button"
                          variant="secondary"
                          size="sm"
                          onClick={() => {
                            setDecryptInput(JSON.stringify(encryptedEnvelope, null, 2));
                            setDecryptedResult(null);
                            setProtectMode("decrypt");
                          }}
                          className="h-6 px-2 text-[11px]"
                        >
                          Test decrypt →
                        </Button>
                      </div>
                    </div>
                    <pre className="max-h-48 overflow-auto rounded border border-line bg-canvas p-2.5 font-mono text-[10.5px] text-fg-muted break-all whitespace-pre-wrap">
                      {JSON.stringify(encryptedEnvelope, null, 2)}
                    </pre>
                  </div>
                )}
              </div>
            ) : (
              <div className="space-y-3">
                <div>
                  <label htmlFor={`${baseId}-decrypt-env`} className="block mb-1 font-medium text-fg">
                    HybridEnvelopeV1 JSON
                  </label>
                  <textarea
                    id={`${baseId}-decrypt-env`}
                    rows={6}
                    value={decryptInput}
                    onChange={(e) => setDecryptInput(e.target.value)}
                    placeholder='Paste JSON envelope {"version":"nexus-pqc-hybrid-v1", ...}'
                    className="w-full rounded-md border border-field-edge bg-surface-2 p-2.5 font-mono text-[11px] text-fg outline-none focus:border-live"
                  />
                </div>

                <Button
                  type="button"
                  onClick={() => void handleDecrypt()}
                  disabled={protectBusy || !decryptInput.trim()}
                  className="w-full gap-1.5"
                >
                  <Unlock size={13} />
                  <span>{protectBusy ? "Decrypting…" : "Decrypt using Studio keystore"}</span>
                </Button>

                {decryptedResult && (
                  <div
                    role="status"
                    aria-live="polite"
                    className="rounded-lg border border-ok/35 bg-surface-2 p-3 space-y-2"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-medium text-ok flex items-center gap-1.5">
                        <CheckCircle2 size={13} />
                        Decrypted & authenticated
                      </span>
                      <div className="flex items-center gap-1.5">
                        <Badge variant="secondary" className="font-mono text-[10px]">
                          Key {decryptedResult.recipientFingerprint}
                        </Badge>
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          onClick={() => void copyText(decryptedResult.plaintext, "decrypted plaintext")}
                          className="h-6 px-2 text-[11px] gap-1"
                        >
                          <Copy size={11} />
                          <span>Copy</span>
                        </Button>
                      </div>
                    </div>
                    {decryptedResult.aad && (
                      <div className="font-mono text-[10.5px] text-fg-subtle">
                        Verified AAD: {decryptedResult.aad}
                      </div>
                    )}
                    <pre className="max-h-48 overflow-auto rounded border border-line bg-canvas p-2.5 font-mono text-[11.5px] text-fg whitespace-pre-wrap break-words">
                      {decryptedResult.plaintext}
                    </pre>
                  </div>
                )}
              </div>
            )}
          </div>
        )}

        {/* ─── TAB 2: SIGN & VERIFY (ML-DSA FIPS 204) ─── */}
        {activeTab === "sign" && (
          <div
            id={`${baseId}-panel-sign`}
            role="tabpanel"
            aria-labelledby={`${baseId}-tab-sign`}
            className="space-y-3.5"
          >
            <div className="rounded-lg border border-line bg-surface-2/60 px-3 py-2 text-[11.5px] text-fg-muted leading-relaxed">
              Sign releases, configs, or session transcripts with <span className="font-mono text-fg">NIST FIPS 204 ML-DSA</span> randomized hedged signatures + <span className="font-mono text-fg">SHA3-256</span>.
            </div>

            <div className="grid grid-cols-2 gap-1 rounded-lg border border-line bg-surface-2 p-1">
              <button
                type="button"
                onClick={() => setSignMode("sign")}
                className={`flex items-center justify-center gap-1.5 h-7 rounded-md font-medium transition ${
                  signMode === "sign" ? "bg-surface-1 text-fg shadow-sm" : "text-fg-muted hover:text-fg"
                }`}
              >
                <FileSignature size={12} />
                <span>Sign message</span>
              </button>
              <button
                type="button"
                onClick={() => setSignMode("verify")}
                className={`flex items-center justify-center gap-1.5 h-7 rounded-md font-medium transition ${
                  signMode === "verify" ? "bg-surface-1 text-fg shadow-sm" : "text-fg-muted hover:text-fg"
                }`}
              >
                <CheckCircle2 size={12} />
                <span>Verify signature</span>
              </button>
            </div>

            {signMode === "sign" ? (
              <div className="space-y-3">
                <div>
                  <label htmlFor={`${baseId}-dsa-key`} className="block mb-1 font-medium text-fg">
                    Signing key
                  </label>
                  <select
                    id={`${baseId}-dsa-key`}
                    value={signKeyId}
                    onChange={(e) => setSignKeyId(e.target.value)}
                    className="h-8 w-full rounded-md border border-field-edge bg-surface-2 px-2.5 text-xs text-fg outline-none focus:border-live"
                  >
                    <option value="studio-active">
                      Studio active signing key ({identity?.signingKey.algorithm ?? "ML-DSA-65"} ·{" "}
                      {identity?.signingKey.fingerprint ?? "loading"})
                    </option>
                    {dsaKeys.map((k) => (
                      <option key={k.id} value={k.id}>
                        {k.label} ({k.algorithm}) · {k.fingerprint}
                      </option>
                    ))}
                  </select>
                </div>

                <div>
                  <div className="flex items-center justify-between mb-1">
                    <label htmlFor={`${baseId}-sign-msg`} className="font-medium text-fg">
                      Message or artifact text
                    </label>
                    <button
                      type="button"
                      onClick={() => setSignMessage("Nexus Studio Release Attestation v1.2 — sha3-verified")}
                      className="flex items-center gap-1 text-[11px] text-live hover:underline"
                    >
                      <Sparkles size={11} />
                      <span>Use sample</span>
                    </button>
                  </div>
                  <textarea
                    id={`${baseId}-sign-msg`}
                    rows={4}
                    value={signMessage}
                    onChange={(e) => setSignMessage(e.target.value)}
                    placeholder="Enter text, release manifest, or JSON payload to sign…"
                    className="w-full rounded-md border border-field-edge bg-surface-2 p-2.5 font-mono text-[11.5px] text-fg outline-none focus:border-live"
                  />
                </div>

                <div>
                  <label htmlFor={`${baseId}-sign-ctx`} className="block mb-1 font-medium text-fg-muted">
                    Domain separation context string
                  </label>
                  <input
                    id={`${baseId}-sign-ctx`}
                    type="text"
                    value={signContext}
                    onChange={(e) => setSignContext(e.target.value)}
                    className="h-8 w-full rounded-md border border-field-edge bg-surface-2 px-2.5 font-mono text-[11px] text-fg outline-none focus:border-live"
                  />
                </div>

                <Button
                  type="button"
                  onClick={() => void handleSign()}
                  disabled={signBusy || !signMessage.trim()}
                  className="w-full gap-1.5"
                >
                  <FileSignature size={13} />
                  <span>{signBusy ? "Signing with ML-DSA…" : "Sign with ML-DSA (FIPS 204)"}</span>
                </Button>

                {signedEnvelope && (
                  <div className="rounded-lg border border-live/30 bg-surface-2 p-3 space-y-2.5">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-medium text-live flex items-center gap-1.5">
                        <CheckCircle2 size={13} />
                        {signedEnvelope.algorithm} Signed Envelope
                      </span>
                      <div className="flex items-center gap-1.5">
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          onClick={() =>
                            void copyText(JSON.stringify(signedEnvelope, null, 2), "signed envelope")
                          }
                          className="h-6 px-2 text-[11px] gap-1"
                        >
                          <Copy size={11} />
                          <span>Copy</span>
                        </Button>
                        <Button
                          type="button"
                          variant="secondary"
                          size="sm"
                          onClick={() => {
                            setVerifyMessage(signMessage);
                            setVerifyEnvelopeInput(JSON.stringify(signedEnvelope, null, 2));
                            setVerifyStatus(null);
                            setSignMode("verify");
                          }}
                          className="h-6 px-2 text-[11px]"
                        >
                          Verify →
                        </Button>
                      </div>
                    </div>
                    <div className="font-mono text-[10.5px] text-fg-subtle break-all">
                      SHA3-256: {signedEnvelope.messageSha3_256}
                    </div>
                    <pre className="max-h-44 overflow-auto rounded border border-line bg-canvas p-2.5 font-mono text-[10.5px] text-fg-muted break-all whitespace-pre-wrap">
                      {JSON.stringify(signedEnvelope, null, 2)}
                    </pre>
                  </div>
                )}
              </div>
            ) : (
              <div className="space-y-3">
                <div>
                  <label htmlFor={`${baseId}-ver-msg`} className="block mb-1 font-medium text-fg">
                    Original message text
                  </label>
                  <textarea
                    id={`${baseId}-ver-msg`}
                    rows={3}
                    value={verifyMessage}
                    onChange={(e) => setVerifyMessage(e.target.value)}
                    placeholder="Paste exact signed message text…"
                    className="w-full rounded-md border border-field-edge bg-surface-2 p-2.5 font-mono text-[11.5px] text-fg outline-none focus:border-live"
                  />
                </div>
                <div>
                  <label htmlFor={`${baseId}-ver-env`} className="block mb-1 font-medium text-fg">
                    SignedEnvelopeV1 JSON
                  </label>
                  <textarea
                    id={`${baseId}-ver-env`}
                    rows={5}
                    value={verifyEnvelopeInput}
                    onChange={(e) => setVerifyEnvelopeInput(e.target.value)}
                    placeholder='Paste JSON {"version":"nexus-pqc-sig-v1", ...}'
                    className="w-full rounded-md border border-field-edge bg-surface-2 p-2.5 font-mono text-[11px] text-fg outline-none focus:border-live"
                  />
                </div>
                <Button
                  type="button"
                  onClick={() => void handleVerify()}
                  disabled={signBusy || !verifyEnvelopeInput.trim()}
                  className="w-full gap-1.5"
                >
                  <CheckCircle2 size={13} />
                  <span>{signBusy ? "Verifying…" : "Verify ML-DSA Signature"}</span>
                </Button>

                {verifyStatus && (
                  <div
                    role="status"
                    aria-live="polite"
                    className={`rounded-lg border p-3 space-y-1.5 ${
                      verifyStatus.valid
                        ? "border-ok/40 bg-surface-2 text-ok"
                        : "border-err/40 bg-err-soft text-err"
                    }`}
                  >
                    <div className="flex items-center gap-2 font-semibold">
                      {verifyStatus.valid ? <CheckCircle2 size={15} /> : <XCircle size={15} />}
                      <span>
                        {verifyStatus.valid
                          ? `Signature VALID (${verifyStatus.algorithm})`
                          : `Signature INVALID (${verifyStatus.algorithm})`}
                      </span>
                    </div>
                    {verifyStatus.keyFingerprint && (
                      <div className="font-mono text-[10.5px] text-fg-muted">
                        Signer fingerprint: {verifyStatus.keyFingerprint} · Context: {verifyStatus.context}
                      </div>
                    )}
                    {verifyStatus.messageSha3_256 && (
                      <div className="font-mono text-[10px] text-fg-subtle break-all">
                        SHA3-256: {verifyStatus.messageSha3_256}
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}
          </div>
        )}

        {/* ─── TAB 3: KEYS & SEALED SECRETS VAULT ─── */}
        {activeTab === "vault" && (
          <div
            id={`${baseId}-panel-vault`}
            role="tabpanel"
            aria-labelledby={`${baseId}-tab-vault`}
            className="space-y-4"
          >
            {/* Keystore Header & Identity Rotation */}
            <section className="rounded-lg border border-line bg-surface-2/60 p-3 space-y-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="min-w-0">
                  <div className="font-semibold text-fg">Studio Local PQC Keystore</div>
                  <div className="font-mono text-[10.5px] text-fg-subtle truncate">
                    {status?.keystore.keystorePath ?? "~/.nexus-cli/pqc_keystore.json"}
                  </div>
                </div>
                {!confirmRotate ? (
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={() => setConfirmRotate(true)}
                    className="h-7 px-2.5 text-[11px] gap-1"
                  >
                    <RefreshCw size={11} />
                    <span>Rotate identity</span>
                  </Button>
                ) : (
                  <div className="flex items-center gap-1.5">
                    <Button
                      type="button"
                      variant="destructive"
                      size="sm"
                      disabled={vaultBusy}
                      onClick={() => void handleRotateIdentity()}
                      className="h-7 px-2.5 text-[11px]"
                    >
                      Confirm rotate
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      onClick={() => setConfirmRotate(false)}
                      className="h-7 px-2 text-[11px]"
                    >
                      Cancel
                    </Button>
                  </div>
                )}
              </div>

              {/* Generate Key Controls */}
              <div className="grid gap-2 pt-1 border-t border-line">
                <div className="grid gap-2 sm:grid-cols-2">
                  <div>
                    <label htmlFor={`${baseId}-key-alg`} className="block mb-1 text-[11px] font-medium text-fg-muted">
                      Algorithm
                    </label>
                    <select
                      id={`${baseId}-key-alg`}
                      value={newKeyAlg}
                      onChange={(e) => setNewKeyAlg(e.target.value)}
                      className="h-8 w-full rounded-md border border-field-edge bg-surface-1 px-2 text-[11.5px] text-fg outline-none focus:border-live"
                    >
                      {KEY_ALG_OPTIONS.map((opt) => (
                        <option key={opt.value} value={opt.value}>
                          {opt.label}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div>
                    <label htmlFor={`${baseId}-key-label`} className="block mb-1 text-[11px] font-medium text-fg-muted">
                      Key label
                    </label>
                    <input
                      id={`${baseId}-key-label`}
                      type="text"
                      value={newKeyLabel}
                      onChange={(e) => setNewKeyLabel(e.target.value)}
                      placeholder="e.g. deploy-signing-2026"
                      className="h-8 w-full rounded-md border border-field-edge bg-surface-1 px-2.5 text-xs text-fg outline-none focus:border-live"
                    />
                  </div>
                </div>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <label htmlFor={`${baseId}-set-active`} className="flex items-center gap-1.5 text-[11px] text-fg-muted cursor-pointer">
                    <input
                      id={`${baseId}-set-active`}
                      type="checkbox"
                      checked={newKeySetActive}
                      onChange={(e) => setNewKeySetActive(e.target.checked)}
                      className="h-3.5 w-3.5 accent-[var(--live)]"
                    />
                    <span>Promote as active Studio identity (if Hybrid/ML-DSA)</span>
                  </label>
                  <Button
                    type="button"
                    size="sm"
                    disabled={vaultBusy}
                    onClick={() => void handleGenerateKey()}
                    className="h-7 px-3 text-[11.5px] gap-1"
                  >
                    <Plus size={12} />
                    <span>Generate key</span>
                  </Button>
                </div>
              </div>
            </section>

            {/* Stored Key List */}
            <section className="space-y-2">
              <div className="flex items-center justify-between">
                <h3 className="text-[11px] font-semibold uppercase tracking-wider text-fg-subtle">
                  Stored keys ({status?.keystore.keys.length ?? 0})
                </h3>
              </div>
              <div className="space-y-1.5">
                {(status?.keystore.keys ?? []).map((k: PqcKeyMetadataWire) => {
                  const shareVal = k.publicBundleB64 || k.publicKeyB64 || "";
                  return (
                    <div
                      key={k.id}
                      className="flex items-center justify-between gap-2 rounded-lg border border-line bg-surface-2/50 px-3 py-2"
                    >
                      <div className="min-w-0">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="font-medium text-fg truncate">{k.label}</span>
                          <Badge variant="outline" className="text-[10px] font-mono">
                            {k.algorithm}
                          </Badge>
                          {k.isActiveIdentity && (
                            <Badge variant="secondary" className="text-[10px] text-live border-live/30">
                              Active
                            </Badge>
                          )}
                        </div>
                        <div className="font-mono text-[10.5px] text-fg-subtle mt-0.5">
                          {k.fingerprint} · {k.id}
                        </div>
                      </div>
                      {shareVal && (
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          onClick={() =>
                            void copyText(
                              shareVal,
                              k.publicBundleB64 ? "public hybrid bundle" : "public key",
                            )
                          }
                          className="h-7 px-2 text-[11px] gap-1 shrink-0"
                        >
                          <Copy size={11} />
                          <span>{k.publicBundleB64 ? "Bundle" : "Public"}</span>
                        </Button>
                      )}
                    </div>
                  );
                })}
              </div>
            </section>

            {/* Sealed Secrets Vault */}
            <section className="rounded-lg border border-line bg-surface-2/40 p-3 space-y-3">
              <div>
                <h3 className="font-semibold text-fg">PQC-Sealed Workspace Secrets</h3>
                <p className="text-[11px] text-fg-subtle">
                  Encrypted at rest using your Studio Hybrid X25519 + ML-KEM-768 key.
                </p>
              </div>

              <div className="grid gap-2">
                <div className="grid gap-2 sm:grid-cols-2">
                  <div>
                    <label htmlFor={`${baseId}-sec-name`} className="block mb-1 text-[11px] text-fg-muted">
                      Secret name
                    </label>
                    <input
                      id={`${baseId}-sec-name`}
                      type="text"
                      value={secretName}
                      onChange={(e) => setSecretName(e.target.value)}
                      placeholder="e.g. DEPLOY_TOKEN"
                      className="h-8 w-full rounded-md border border-field-edge bg-surface-1 px-2.5 font-mono text-xs text-fg outline-none focus:border-live"
                    />
                  </div>
                  <div>
                    <label htmlFor={`${baseId}-sec-note`} className="block mb-1 text-[11px] text-fg-muted">
                      Note (optional)
                    </label>
                    <input
                      id={`${baseId}-sec-note`}
                      type="text"
                      value={secretNote}
                      onChange={(e) => setSecretNote(e.target.value)}
                      placeholder="Staging cluster"
                      className="h-8 w-full rounded-md border border-field-edge bg-surface-1 px-2.5 text-xs text-fg outline-none focus:border-live"
                    />
                  </div>
                </div>

                <div>
                  <label htmlFor={`${baseId}-sec-val`} className="block mb-1 text-[11px] text-fg-muted">
                    Secret value
                  </label>
                  <div className="flex gap-1.5">
                    <input
                      id={`${baseId}-sec-val`}
                      type={showSecretInput ? "text" : "password"}
                      value={secretValue}
                      onChange={(e) => setSecretValue(e.target.value)}
                      placeholder="Paste sensitive token or passphrase…"
                      className="h-8 min-w-0 flex-1 rounded-md border border-field-edge bg-surface-1 px-2.5 font-mono text-xs text-fg outline-none focus:border-live"
                    />
                    <Button
                      type="button"
                      variant="outline"
                      size="icon-sm"
                      onClick={() => setShowSecretInput((v) => !v)}
                      aria-label={showSecretInput ? "Hide secret input" : "Show secret input"}
                    >
                      {showSecretInput ? <EyeOff size={13} /> : <Eye size={13} />}
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      disabled={vaultBusy || !secretName.trim() || !secretValue.trim()}
                      onClick={() => void handleSealSecret()}
                      className="h-8 px-3 gap-1"
                    >
                      <Lock size={12} />
                      <span>Seal</span>
                    </Button>
                  </div>
                </div>
              </div>

              {(status?.keystore.secrets.length ?? 0) > 0 && (
                <div className="space-y-1.5 pt-2 border-t border-line">
                  {status?.keystore.secrets.map((sec) => {
                    const revealed = unsealedSecrets[sec.id];
                    return (
                      <div
                        key={sec.id}
                        className="rounded-md border border-line bg-surface-1 px-2.5 py-2 space-y-1.5"
                      >
                        <div className="flex items-center justify-between gap-2">
                          <div className="min-w-0">
                            <div className="font-mono font-medium text-fg truncate">{sec.name}</div>
                            <div className="text-[10.5px] text-fg-subtle truncate">
                              {sec.note ? `${sec.note} · ` : ""}
                              {sec.recipientFingerprint}
                            </div>
                          </div>
                          <div className="flex items-center gap-1 shrink-0">
                            <Button
                              type="button"
                              variant="outline"
                              size="sm"
                              onClick={() => void handleToggleRevealSecret(sec.id)}
                              className="h-6 px-2 text-[10.5px] gap-1"
                            >
                              {revealed !== undefined ? <EyeOff size={11} /> : <Eye size={11} />}
                              <span>{revealed !== undefined ? "Hide" : "Reveal"}</span>
                            </Button>
                            <Button
                              type="button"
                              variant="ghost"
                              size="icon-sm"
                              aria-label={`Delete secret ${sec.name}`}
                              onClick={() => void handleDeleteSecret(sec.id, sec.name)}
                              className="h-6 w-6 text-fg-subtle hover:text-err"
                            >
                              <Trash2 size={12} />
                            </Button>
                          </div>
                        </div>
                        {revealed !== undefined && (
                          <div className="flex items-center justify-between gap-2 rounded bg-surface-2 px-2 py-1 font-mono text-[11px] text-ok">
                            <span className="truncate select-all">{revealed}</span>
                            <button
                              type="button"
                              onClick={() => void copyText(revealed, sec.name)}
                              className="shrink-0 text-[10.5px] text-fg-muted hover:text-fg"
                            >
                              Copy
                            </button>
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </section>
          </div>
        )}

        {/* ─── TAB 4: HASH & TLS 1.3 POSTURE ─── */}
        {activeTab === "posture" && (
          <div
            id={`${baseId}-panel-posture`}
            role="tabpanel"
            aria-labelledby={`${baseId}-tab-posture`}
            className="space-y-4"
          >
            {/* Quantum-Safe Hashing */}
            <section className="space-y-2.5">
              <div>
                <h3 className="font-semibold text-fg">Quantum-Resistant Cryptographic Digests</h3>
                <p className="text-[11px] text-fg-subtle">
                  Compute NIST FIPS 202 SHA3-256 / SHA3-512 alongside SHA-256 locally in Rust.
                </p>
              </div>
              <label htmlFor={`${baseId}-hash-input`} className="sr-only">
                Input text to hash
              </label>
              <textarea
                id={`${baseId}-hash-input`}
                rows={3}
                value={hashInput}
                onChange={(e) => setHashInput(e.target.value)}
                placeholder="Paste text, config, or public key to compute SHA3-256, SHA3-512, and SHA-256…"
                className="w-full rounded-md border border-field-edge bg-surface-2 p-2.5 font-mono text-[11.5px] text-fg outline-none focus:border-live"
              />
              <Button
                type="button"
                size="sm"
                disabled={hashBusy || !hashInput}
                onClick={() => void handleComputeHashes()}
                className="w-full gap-1.5"
              >
                <Hash size={12} />
                <span>{hashBusy ? "Computing digests…" : "Compute SHA3 & SHA-2 digests"}</span>
              </Button>

              {hashResult && (
                <div className="space-y-2 pt-1">
                  {[
                    { label: "SHA3-256 (FIPS 202 · 256-bit)", value: hashResult.sha3_256 },
                    { label: "SHA3-512 (FIPS 202 · 512-bit)", value: hashResult.sha3_512 },
                    { label: "SHA-256 (FIPS 180-4 · 256-bit)", value: hashResult.sha256 },
                  ].map((item) => (
                    <div
                      key={item.label}
                      className="rounded-md border border-line bg-surface-2 px-2.5 py-2 space-y-1"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-[10.5px] font-medium text-fg-muted">{item.label}</span>
                        <button
                          type="button"
                          onClick={() => void copyText(item.value, item.label)}
                          className="text-[10.5px] text-live hover:underline"
                        >
                          Copy
                        </button>
                      </div>
                      <div className="font-mono text-[10.5px] text-fg break-all select-all">
                        {item.value}
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </section>

            {/* Outbound TLS 1.3 Posture */}
            {status?.tls && (
              <section className="rounded-lg border border-line bg-surface-2/50 p-3 space-y-2">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5 font-semibold text-fg">
                    <GlobeLock size={14} className="text-live" />
                    <span>Outbound Model & Web TLS 1.3 Posture</span>
                  </div>
                  <Badge variant="outline" className="font-mono text-[10px] text-live border-live/35">
                    {status.tls.postQuantumKexEnabled ? "PQC Active" : "Classical"}
                  </Badge>
                </div>

                <dl className="grid grid-cols-1 gap-1.5 text-[11px]">
                  <div className="flex justify-between gap-2">
                    <dt className="text-fg-subtle">Crypto provider</dt>
                    <dd className="font-mono text-fg">{status.tls.provider}</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-fg-subtle">Preferred key exchange</dt>
                    <dd className="font-mono text-live">{status.tls.preferredKxGroup}</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-fg-subtle">TLS versions</dt>
                    <dd className="font-mono text-fg">{status.tls.tlsVersions.join(", ")}</dd>
                  </div>
                </dl>

                <div className="pt-1 border-t border-line">
                  <div className="text-[10.5px] text-fg-subtle mb-1">Key exchange priority order</div>
                  <div className="flex flex-wrap gap-1">
                    {status.tls.supportedKxGroups.map((g, idx) => (
                      <Badge
                        key={g}
                        variant={idx === 0 ? "default" : "secondary"}
                        className="font-mono text-[10px]"
                      >
                        {idx + 1}. {g}
                      </Badge>
                    ))}
                  </div>
                </div>
              </section>
            )}

            {/* FIPS 203 ML-KEM Ephemeral Key Exchange Verification */}
            <section className="rounded-lg border border-line bg-surface-2/50 p-3 space-y-2.5">
              <div>
                <h3 className="font-semibold text-fg">FIPS 203 ML-KEM Exchange Test</h3>
                <p className="text-[11px] text-fg-subtle">
                  Run a fresh ephemeral keygen → encapsulate → decapsulate shared-secret check.
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <label htmlFor={`${baseId}-kem-alg`} className="sr-only">
                  ML-KEM parameter set
                </label>
                <select
                  id={`${baseId}-kem-alg`}
                  value={kemAlg}
                  onChange={(e) => setKemAlg(e.target.value as typeof kemAlg)}
                  className="h-8 min-w-0 flex-1 rounded-md border border-field-edge bg-surface-1 px-2 text-xs text-fg outline-none focus:border-live"
                >
                  <option value="ML-KEM-512">ML-KEM-512 (NIST Cat 1)</option>
                  <option value="ML-KEM-768">ML-KEM-768 (NIST Cat 3)</option>
                  <option value="ML-KEM-1024">ML-KEM-1024 (NIST Cat 5)</option>
                </select>
                <Button
                  type="button"
                  size="sm"
                  disabled={kemLabBusy}
                  onClick={() => void handleRunKemRoundtrip()}
                  className="h-8 px-3 shrink-0"
                >
                  {kemLabBusy ? "Running…" : "Test KEM"}
                </Button>
              </div>

              {kemLabResult && (
                <div
                  role="status"
                  className="rounded-md border border-ok/35 bg-canvas px-2.5 py-2 font-mono text-[10.5px] space-y-1"
                >
                  <div className="flex items-center justify-between text-ok font-semibold">
                    <span>{kemLabResult.algorithm} · {kemLabResult.matched ? "Shared secrets match" : "Mismatch"}</span>
                    <span>{kemLabResult.ciphertextBytes} B ct</span>
                  </div>
                  <div className="text-fg-subtle truncate">
                    Encapsulated: {kemLabResult.encapsulatedSecret}
                  </div>
                  <div className="text-fg-subtle truncate">
                    Decapsulated: {kemLabResult.decapsulatedSecret}
                  </div>
                </div>
              )}
            </section>
          </div>
        )}
      </div>
    </div>
  );
}
