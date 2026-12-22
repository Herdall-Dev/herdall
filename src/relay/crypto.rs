use anyhow::{anyhow, bail, ensure, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::agreement::{self, EphemeralPrivateKey, UnparsedPublicKey, ECDH_P256};
use ring::hkdf::{KeyType, Salt, HKDF_SHA256};
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};
use serde::Serialize;
use sha2::{Digest, Sha256};

pub const FRAME_VERSION_V1: u8 = 0x01;
pub const DIR_C2H: u32 = 1;
pub const DIR_H2C: u32 = 2;
pub const MAX_SAFE_SEQ: u64 = (i64::MAX as u64) - 1;

struct RawKeyLen(usize);

impl KeyType for RawKeyLen {
    fn len(&self) -> usize {
        self.0
    }
}

pub fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let rng = SystemRandom::new();
    let mut out = [0u8; N];
    rng.fill(&mut out)
        .map_err(|_| anyhow!("CSPRNG fill failed"))?;
    Ok(out)
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    let out = h.finalize();
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&out);
    arr
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let k = hmac::Key::new(hmac::HMAC_SHA256, key);
    let tag = hmac::sign(&k, data);
    let mut out = [0u8; 32];
    out.copy_from_slice(tag.as_ref());
    out
}

pub fn verify_hmac_sha256(key: &[u8], data: &[u8], expected: &[u8]) -> bool {
    let k = hmac::Key::new(hmac::HMAC_SHA256, key);
    hmac::verify(&k, data, expected).is_ok()
}

pub fn hkdf_sha256(ikm: &[u8], salt: &[u8], info: &[u8], len: usize) -> Result<Vec<u8>> {
    let s = Salt::new(HKDF_SHA256, salt);
    let prk = s.extract(ikm);
    let info_slices = [info];
    let okm = prk
        .expand(&info_slices, RawKeyLen(len))
        .map_err(|_| anyhow!("HKDF-SHA256 expand failed"))?;
    let mut out = vec![0u8; len];
    okm.fill(&mut out)
        .map_err(|_| anyhow!("HKDF-SHA256 fill failed"))?;
    Ok(out)
}

pub fn hkdf_sha256_32(ikm: &[u8], salt: &[u8], info: &[u8]) -> Result<[u8; 32]> {
    let v = hkdf_sha256(ikm, salt, info, 32)?;
    let mut out = [0u8; 32];
    out.copy_from_slice(&v);
    Ok(out)
}

/// Length-prefixed AAD helper: `u16_be(part.len()) || part` concatenated for each part.
pub fn encode_aad(parts: &[&[u8]]) -> Result<Vec<u8>> {
    let total: usize = parts.iter().map(|p| 2 + p.len()).sum();
    let mut buf = Vec::with_capacity(total);
    for p in parts {
        ensure!(
            p.len() <= u16::MAX as usize,
            "AAD part exceeds 65535 bytes ({})",
            p.len()
        );
        buf.extend_from_slice(&(p.len() as u16).to_be_bytes());
        buf.extend_from_slice(p);
    }
    Ok(buf)
}

pub fn aes_256_gcm_encrypt(
    key_32: &[u8; 32],
    nonce_12: &[u8; 12],
    plaintext: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>> {
    let unbound = UnboundKey::new(&AES_256_GCM, key_32)
        .map_err(|_| anyhow!("invalid AES-256-GCM key"))?;
    let key = LessSafeKey::new(unbound);
    let nonce = Nonce::assume_unique_for_key(*nonce_12);
    let mut in_out = plaintext.to_vec();
    key.seal_in_place_append_tag(nonce, Aad::from(aad), &mut in_out)
        .map_err(|_| anyhow!("AES-256-GCM encryption failed"))?;
    Ok(in_out)
}

pub fn aes_256_gcm_decrypt(
    key_32: &[u8; 32],
    nonce_12: &[u8; 12],
    ciphertext_and_tag: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>> {
    ensure!(
        ciphertext_and_tag.len() >= 16,
        "ciphertext shorter than GCM tag"
    );
    let unbound = UnboundKey::new(&AES_256_GCM, key_32)
        .map_err(|_| anyhow!("invalid AES-256-GCM key"))?;
    let key = LessSafeKey::new(unbound);
    let nonce = Nonce::assume_unique_for_key(*nonce_12);
    let mut in_out = ciphertext_and_tag.to_vec();
    let plain = key
        .open_in_place(nonce, Aad::from(aad), &mut in_out)
        .map_err(|_| anyhow!("AES-256-GCM authentication failed"))?;
    Ok(plain.to_vec())
}

// ---------------------------------------------------------------------------
// Room Identity, Gate Key, Client Tickets & Revocation Proofs
// ---------------------------------------------------------------------------

pub fn derive_room_id(host_secret: &str) -> String {
    let input = format!("herdall-room-v1|{host_secret}");
    URL_SAFE_NO_PAD.encode(sha256(input.as_bytes()))
}

pub fn derive_room_gate_key(host_secret: &str) -> Result<[u8; 32]> {
    hkdf_sha256_32(host_secret.as_bytes(), b"", b"herdall-relay-gate-v1")
}

#[derive(Serialize)]
struct PairedTicketPayload<'a> {
    v: u8,
    rid: &'a str,
    did: &'a str,
}

#[derive(Serialize)]
struct PairingTicketPayload<'a> {
    v: u8,
    rid: &'a str,
    did: &'a str,
    exp: i64,
}

pub fn mint_device_ticket(
    room_gate_key: &[u8; 32],
    room_id: &str,
    device_id: &str,
) -> Result<String> {
    let json = serde_json::to_vec(&PairedTicketPayload {
        v: 1,
        rid: room_id,
        did: device_id,
    })?;
    let payload_b64 = URL_SAFE_NO_PAD.encode(json);
    let sig = hmac_sha256(room_gate_key, payload_b64.as_bytes());
    let sig_b64 = URL_SAFE_NO_PAD.encode(sig);
    Ok(format!("{payload_b64}.{sig_b64}"))
}

pub fn mint_pairing_ticket(
    room_gate_key: &[u8; 32],
    room_id: &str,
    expires_at_sec: i64,
) -> Result<String> {
    let json = serde_json::to_vec(&PairingTicketPayload {
        v: 1,
        rid: room_id,
        did: "pair",
        exp: expires_at_sec,
    })?;
    let payload_b64 = URL_SAFE_NO_PAD.encode(json);
    let sig = hmac_sha256(room_gate_key, payload_b64.as_bytes());
    let sig_b64 = URL_SAFE_NO_PAD.encode(sig);
    Ok(format!("{payload_b64}.{sig_b64}"))
}

pub fn compute_revocation_proof(
    e2ee_key_32: &[u8; 32],
    room_id: &str,
    device_id: &str,
) -> String {
    let input = format!("herdall-revoked-v1|{room_id}|{device_id}");
    URL_SAFE_NO_PAD.encode(hmac_sha256(e2ee_key_32, input.as_bytes()))
}

pub fn decode_b64url_32(b64: &str) -> Result<[u8; 32]> {
    let bytes = URL_SAFE_NO_PAD
        .decode(b64.trim())
        .context("invalid base64url")?;
    ensure!(bytes.len() == 32, "expected 32 bytes, got {}", bytes.len());
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Ok(out)
}

pub fn decode_b64url_12(b64: &str) -> Result<[u8; 12]> {
    let bytes = URL_SAFE_NO_PAD
        .decode(b64.trim())
        .context("invalid base64url")?;
    ensure!(bytes.len() == 12, "expected 12 bytes, got {}", bytes.len());
    let mut out = [0u8; 12];
    out.copy_from_slice(&bytes);
    Ok(out)
}

pub fn decode_b64url_65_p256_pub(b64: &str) -> Result<[u8; 65]> {
    let bytes = URL_SAFE_NO_PAD
        .decode(b64.trim())
        .context("invalid base64url")?;
    ensure!(
        bytes.len() == 65 && bytes[0] == 0x04,
        "expected 65-byte uncompressed SEC1 P-256 public key"
    );
    let mut out = [0u8; 65];
    out.copy_from_slice(&bytes);
    Ok(out)
}

// ---------------------------------------------------------------------------
// 1-RTT Forward-Secret Session Handshake & Directional Framed Cipher
// ---------------------------------------------------------------------------

pub struct EphemeralP256 {
    private_key: EphemeralPrivateKey,
    pub public_key_65: [u8; 65],
}

impl EphemeralP256 {
    pub fn generate() -> Result<Self> {
        let rng = SystemRandom::new();
        let private_key = EphemeralPrivateKey::generate(&ECDH_P256, &rng)
            .map_err(|_| anyhow!("P-256 key generation failed"))?;
        let pub_bytes = private_key
            .compute_public_key()
            .map_err(|_| anyhow!("P-256 public key derivation failed"))?;
        ensure!(
            pub_bytes.as_ref().len() == 65 && pub_bytes.as_ref()[0] == 0x04,
            "unexpected P-256 public key format"
        );
        let mut public_key_65 = [0u8; 65];
        public_key_65.copy_from_slice(pub_bytes.as_ref());
        Ok(Self {
            private_key,
            public_key_65,
        })
    }

    pub fn agree(self, peer_pub_65: &[u8; 65]) -> Result<[u8; 32]> {
        let peer = UnparsedPublicKey::new(&ECDH_P256, peer_pub_65);
        agreement::agree_ephemeral(self.private_key, &peer, |shared_secret| {
            ensure!(
                shared_secret.len() == 32,
                "unexpected P-256 shared secret length {}",
                shared_secret.len()
            );
            let mut out = [0u8; 32];
            out.copy_from_slice(shared_secret);
            Ok(out)
        })
        .map_err(|_| anyhow!("P-256 ECDH agreement failed"))?
    }
}

pub fn compute_c_mac(
    e2ee_key_32: &[u8; 32],
    room_id: &str,
    device_id: &str,
    c_nonce_32: &[u8; 32],
    c_pub_65: &[u8; 65],
) -> Result<[u8; 32]> {
    let msg = encode_aad(&[
        b"c2h-init",
        room_id.as_bytes(),
        device_id.as_bytes(),
        c_nonce_32,
        c_pub_65,
    ])?;
    Ok(hmac_sha256(e2ee_key_32, &msg))
}

pub fn compute_h_mac(
    e2ee_key_32: &[u8; 32],
    room_id: &str,
    device_id: &str,
    c_nonce_32: &[u8; 32],
    c_pub_65: &[u8; 65],
    h_nonce_32: &[u8; 32],
    h_pub_65: &[u8; 65],
) -> Result<[u8; 32]> {
    let msg = encode_aad(&[
        b"h2c-init",
        room_id.as_bytes(),
        device_id.as_bytes(),
        c_nonce_32,
        c_pub_65,
        h_nonce_32,
        h_pub_65,
    ])?;
    Ok(hmac_sha256(e2ee_key_32, &msg))
}

#[derive(Debug, Clone)]
pub struct SessionKeys {
    pub session_id: [u8; 32],
    pub key_c2h: [u8; 32],
    pub key_h2c: [u8; 32],
}

pub fn derive_session_keys(
    e2ee_key_32: &[u8; 32],
    ecdh_ss_32: &[u8; 32],
    room_id: &str,
    device_id: &str,
    c_nonce_32: &[u8; 32],
    h_nonce_32: &[u8; 32],
) -> Result<SessionKeys> {
    let mut salt = [0u8; 64];
    salt[..32].copy_from_slice(c_nonce_32);
    salt[32..].copy_from_slice(h_nonce_32);
    let session_id = sha256(&salt);

    let mut ikm = [0u8; 64];
    ikm[..32].copy_from_slice(e2ee_key_32);
    ikm[32..].copy_from_slice(ecdh_ss_32);

    let info_c2h = encode_aad(&[
        b"herdall-sess-v1",
        room_id.as_bytes(),
        device_id.as_bytes(),
        b"c2h",
    ])?;
    let info_h2c = encode_aad(&[
        b"herdall-sess-v1",
        room_id.as_bytes(),
        device_id.as_bytes(),
        b"h2c",
    ])?;

    let key_c2h = hkdf_sha256_32(&ikm, &salt, &info_c2h)?;
    let key_h2c = hkdf_sha256_32(&ikm, &salt, &info_h2c)?;
    Ok(SessionKeys {
        session_id,
        key_c2h,
        key_h2c,
    })
}

pub struct HostHandshakeOutput {
    pub h_nonce_b64: String,
    pub h_pub_b64: String,
    pub h_mac_b64: String,
    pub cipher: SessionCipher,
}

/// Verifies client `hs_c`, generates host ephemeral P-256 keypair + nonce, computes `hs_h`,
/// and returns an initialized host-side `SessionCipher` (sends on `h2c`, receives on `c2h`).
pub fn host_accept_handshake(
    e2ee_key_32: &[u8; 32],
    room_id: &str,
    device_id: &str,
    c_nonce_b64: &str,
    c_pub_b64: &str,
    c_mac_b64: &str,
) -> Result<HostHandshakeOutput> {
    let c_nonce = decode_b64url_32(c_nonce_b64)?;
    let c_pub = decode_b64url_65_p256_pub(c_pub_b64)?;
    let c_mac = decode_b64url_32(c_mac_b64)?;

    let c_mac_input = encode_aad(&[
        b"c2h-init",
        room_id.as_bytes(),
        device_id.as_bytes(),
        &c_nonce,
        &c_pub,
    ])?;
    if !verify_hmac_sha256(e2ee_key_32, &c_mac_input, &c_mac) {
        bail!("invalid hs_c MAC");
    }

    let h_nonce = random_bytes::<32>()?;
    let h_ephem = EphemeralP256::generate()?;
    let h_pub = h_ephem.public_key_65;
    let ecdh_ss = h_ephem.agree(&c_pub)?;

    let h_mac = compute_h_mac(
        e2ee_key_32,
        room_id,
        device_id,
        &c_nonce,
        &c_pub,
        &h_nonce,
        &h_pub,
    )?;
    let keys = derive_session_keys(
        e2ee_key_32,
        &ecdh_ss,
        room_id,
        device_id,
        &c_nonce,
        &h_nonce,
    )?;

    Ok(HostHandshakeOutput {
        h_nonce_b64: URL_SAFE_NO_PAD.encode(h_nonce),
        h_pub_b64: URL_SAFE_NO_PAD.encode(h_pub),
        h_mac_b64: URL_SAFE_NO_PAD.encode(h_mac),
        cipher: SessionCipher::new_host(room_id.to_string(), device_id.to_string(), keys),
    })
}

pub struct SessionCipher {
    room_id: String,
    device_id: String,
    session_id: [u8; 32],
    tx_key: [u8; 32],
    rx_key: [u8; 32],
    tx_dir: u32,
    rx_dir: u32,
    tx_dir_str: &'static str,
    rx_dir_str: &'static str,
    tx_seq: u64,
    max_rx_seq: u64,
}

impl SessionCipher {
    pub fn new_host(room_id: String, device_id: String, keys: SessionKeys) -> Self {
        Self {
            room_id,
            device_id,
            session_id: keys.session_id,
            tx_key: keys.key_h2c,
            rx_key: keys.key_c2h,
            tx_dir: DIR_H2C,
            rx_dir: DIR_C2H,
            tx_dir_str: "h2c",
            rx_dir_str: "c2h",
            tx_seq: 0,
            max_rx_seq: 0,
        }
    }

    pub fn new_client(room_id: String, device_id: String, keys: SessionKeys) -> Self {
        Self {
            room_id,
            device_id,
            session_id: keys.session_id,
            tx_key: keys.key_c2h,
            rx_key: keys.key_h2c,
            tx_dir: DIR_C2H,
            rx_dir: DIR_H2C,
            tx_dir_str: "c2h",
            rx_dir_str: "h2c",
            tx_seq: 0,
            max_rx_seq: 0,
        }
    }

    pub fn encrypt_frame_b64(&mut self, plaintext: &[u8]) -> Result<String> {
        ensure!(self.tx_seq < MAX_SAFE_SEQ, "sequence counter exhausted");
        self.tx_seq += 1;
        let seq = self.tx_seq;
        let bin = encrypt_session_frame_raw(
            &self.tx_key,
            &self.session_id,
            &self.room_id,
            &self.device_id,
            self.tx_dir,
            self.tx_dir_str,
            seq,
            plaintext,
        )?;
        Ok(URL_SAFE_NO_PAD.encode(bin))
    }

    pub fn decrypt_frame_b64(&mut self, frame_b64: &str) -> Result<Vec<u8>> {
        let bin = URL_SAFE_NO_PAD
            .decode(frame_b64.trim())
            .context("invalid base64url frame")?;
        let (seq, plaintext) = decrypt_session_frame_raw(
            &self.rx_key,
            &self.session_id,
            &self.room_id,
            &self.device_id,
            self.rx_dir,
            self.rx_dir_str,
            self.max_rx_seq,
            &bin,
        )?;
        self.max_rx_seq = seq;
        Ok(plaintext)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn encrypt_session_frame_raw(
    key_32: &[u8; 32],
    session_id_32: &[u8; 32],
    room_id: &str,
    device_id: &str,
    dir: u32,
    dir_str: &str,
    seq: u64,
    plaintext: &[u8],
) -> Result<Vec<u8>> {
    ensure!((1..=MAX_SAFE_SEQ).contains(&seq), "invalid seq {seq}");
    let seq_be = seq.to_be_bytes();
    let mut nonce = [0u8; 12];
    nonce[..4].copy_from_slice(&dir.to_be_bytes());
    nonce[4..].copy_from_slice(&seq_be);

    let aad = encode_aad(&[
        b"herdall-e2ee-v1",
        session_id_32,
        room_id.as_bytes(),
        device_id.as_bytes(),
        dir_str.as_bytes(),
        &seq_be,
    ])?;
    let ct = aes_256_gcm_encrypt(key_32, &nonce, plaintext, &aad)?;
    let mut out = Vec::with_capacity(1 + 8 + ct.len());
    out.push(FRAME_VERSION_V1);
    out.extend_from_slice(&seq_be);
    out.extend_from_slice(&ct);
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub fn decrypt_session_frame_raw(
    key_32: &[u8; 32],
    session_id_32: &[u8; 32],
    room_id: &str,
    device_id: &str,
    dir: u32,
    dir_str: &str,
    max_rx_seq: u64,
    frame_bytes: &[u8],
) -> Result<(u64, Vec<u8>)> {
    ensure!(frame_bytes.len() >= 1 + 8 + 16, "frame too short");
    ensure!(
        frame_bytes[0] == FRAME_VERSION_V1,
        "unsupported frame version {}",
        frame_bytes[0]
    );
    let mut seq_be = [0u8; 8];
    seq_be.copy_from_slice(&frame_bytes[1..9]);
    let seq = u64::from_be_bytes(seq_be);
    ensure!(
        (1..=MAX_SAFE_SEQ).contains(&seq) && seq > max_rx_seq,
        "replayed or invalid seq {seq} (max_rx={max_rx_seq})"
    );

    let mut nonce = [0u8; 12];
    nonce[..4].copy_from_slice(&dir.to_be_bytes());
    nonce[4..].copy_from_slice(&seq_be);

    let aad = encode_aad(&[
        b"herdall-e2ee-v1",
        session_id_32,
        room_id.as_bytes(),
        device_id.as_bytes(),
        dir_str.as_bytes(),
        &seq_be,
    ])?;
    let pt = aes_256_gcm_decrypt(key_32, &nonce, &frame_bytes[9..], &aad)?;
    Ok((seq, pt))
}

// ---------------------------------------------------------------------------
// Forward-Secret Remote Pairing (P-256 ECDH + Code + TLS Fingerprint)
// ---------------------------------------------------------------------------

pub fn derive_pair_req_key(code: &str, fp_bytes_32: &[u8; 32]) -> Result<[u8; 32]> {
    hkdf_sha256_32(code.trim().as_bytes(), fp_bytes_32, b"herdall-pair-req-v1")
}

pub fn derive_pair_resp_key(
    ecdh_ss_32: &[u8; 32],
    code: &str,
    fp_bytes_32: &[u8; 32],
    c_pub_65: &[u8; 65],
    h_pub_65: &[u8; 65],
) -> Result<[u8; 32]> {
    let code_bytes = code.trim().as_bytes();
    let mut ikm = Vec::with_capacity(32 + code_bytes.len());
    ikm.extend_from_slice(ecdh_ss_32);
    ikm.extend_from_slice(code_bytes);

    let mut salt = Vec::with_capacity(32 + 65 + 65);
    salt.extend_from_slice(fp_bytes_32);
    salt.extend_from_slice(c_pub_65);
    salt.extend_from_slice(h_pub_65);

    hkdf_sha256_32(&ikm, &salt, b"herdall-pair-resp-v1")
}

pub fn decrypt_pair_request(
    code: &str,
    fp_bytes_32: &[u8; 32],
    room_id: &str,
    c_pub_65: &[u8; 65],
    nonce_12: &[u8; 12],
    ct_and_tag: &[u8],
) -> Result<Vec<u8>> {
    let key = derive_pair_req_key(code, fp_bytes_32)?;
    let aad = encode_aad(&[b"herdall-pair-req-v1", room_id.as_bytes(), c_pub_65])?;
    aes_256_gcm_decrypt(&key, nonce_12, ct_and_tag, &aad)
}

pub fn encrypt_pair_request(
    code: &str,
    fp_bytes_32: &[u8; 32],
    room_id: &str,
    c_pub_65: &[u8; 65],
    nonce_12: &[u8; 12],
    plaintext: &[u8],
) -> Result<Vec<u8>> {
    let key = derive_pair_req_key(code, fp_bytes_32)?;
    let aad = encode_aad(&[b"herdall-pair-req-v1", room_id.as_bytes(), c_pub_65])?;
    aes_256_gcm_encrypt(&key, nonce_12, plaintext, &aad)
}

#[allow(clippy::too_many_arguments)]
pub fn encrypt_pair_response(
    ecdh_ss_32: &[u8; 32],
    code: &str,
    fp_bytes_32: &[u8; 32],
    room_id: &str,
    c_pub_65: &[u8; 65],
    h_pub_65: &[u8; 65],
    nonce_12: &[u8; 12],
    plaintext: &[u8],
) -> Result<Vec<u8>> {
    let key = derive_pair_resp_key(ecdh_ss_32, code, fp_bytes_32, c_pub_65, h_pub_65)?;
    let aad = encode_aad(&[
        b"herdall-pair-resp-v1",
        room_id.as_bytes(),
        c_pub_65,
        h_pub_65,
    ])?;
    aes_256_gcm_encrypt(&key, nonce_12, plaintext, &aad)
}

#[allow(clippy::too_many_arguments)]
pub fn decrypt_pair_response(
    ecdh_ss_32: &[u8; 32],
    code: &str,
    fp_bytes_32: &[u8; 32],
    room_id: &str,
    c_pub_65: &[u8; 65],
    h_pub_65: &[u8; 65],
    nonce_12: &[u8; 12],
    ct_and_tag: &[u8],
) -> Result<Vec<u8>> {
    let key = derive_pair_resp_key(ecdh_ss_32, code, fp_bytes_32, c_pub_65, h_pub_65)?;
    let aad = encode_aad(&[
        b"herdall-pair-resp-v1",
        room_id.as_bytes(),
        c_pub_65,
        h_pub_65,
    ])?;
    aes_256_gcm_decrypt(&key, nonce_12, ct_and_tag, &aad)
}

// ---------------------------------------------------------------------------
// Android E2EE FCM Envelope (`data["e"]`)
// ---------------------------------------------------------------------------

pub fn derive_fcm_key(e2ee_key_32: &[u8; 32], device_id: &str) -> Result<[u8; 32]> {
    hkdf_sha256_32(e2ee_key_32, b"herdall-fcm-v1", device_id.as_bytes())
}

pub fn encrypt_fcm_envelope_with_nonce(
    e2ee_key_32: &[u8; 32],
    device_id: &str,
    nonce_12: &[u8; 12],
    plaintext: &[u8],
) -> Result<String> {
    let key = derive_fcm_key(e2ee_key_32, device_id)?;
    let aad = encode_aad(&[b"herdall-fcm-v1", device_id.as_bytes()])?;
    let ct = aes_256_gcm_encrypt(&key, nonce_12, plaintext, &aad)?;
    let mut bin = Vec::with_capacity(1 + 12 + ct.len());
    bin.push(FRAME_VERSION_V1);
    bin.extend_from_slice(nonce_12);
    bin.extend_from_slice(&ct);
    Ok(URL_SAFE_NO_PAD.encode(bin))
}

pub fn encrypt_fcm_envelope(
    e2ee_key_32: &[u8; 32],
    device_id: &str,
    plaintext: &[u8],
) -> Result<String> {
    let nonce = random_bytes::<12>()?;
    encrypt_fcm_envelope_with_nonce(e2ee_key_32, device_id, &nonce, plaintext)
}

pub fn decrypt_fcm_envelope(
    e2ee_key_32: &[u8; 32],
    device_id: &str,
    envelope_b64: &str,
) -> Result<Vec<u8>> {
    let bin = URL_SAFE_NO_PAD
        .decode(envelope_b64.trim())
        .context("invalid base64url FCM envelope")?;
    ensure!(bin.len() >= 1 + 12 + 16, "FCM envelope too short");
    ensure!(
        bin[0] == FRAME_VERSION_V1,
        "unsupported FCM envelope version {}",
        bin[0]
    );
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&bin[1..13]);
    let key = derive_fcm_key(e2ee_key_32, device_id)?;
    let aad = encode_aad(&[b"herdall-fcm-v1", device_id.as_bytes()])?;
    aes_256_gcm_decrypt(&key, &nonce, &bin[13..], &aad)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_p256_ecdh_handshake_and_replay_protection() {
        let host_secret = "test_host_secret_0123456789abcdefghijklmnopqrstuvwxyz";
        let room_id = derive_room_id(host_secret);
        let device_id = "dev_1122334455667788";
        let e2ee_key = [0x42u8; 32];

        // Client initiates hs_c
        let c_nonce = random_bytes::<32>().unwrap();
        let c_ephem = EphemeralP256::generate().unwrap();
        let c_pub = c_ephem.public_key_65;
        let c_mac = compute_c_mac(&e2ee_key, &room_id, device_id, &c_nonce, &c_pub).unwrap();

        // Host accepts hs_c -> emits hs_h + Host SessionCipher
        let host_out = host_accept_handshake(
            &e2ee_key,
            &room_id,
            device_id,
            &URL_SAFE_NO_PAD.encode(c_nonce),
            &URL_SAFE_NO_PAD.encode(c_pub),
            &URL_SAFE_NO_PAD.encode(c_mac),
        )
        .unwrap();
        let mut host_cipher = host_out.cipher;

        // Client verifies hs_h + completes ECDH -> Client SessionCipher
        let h_nonce = decode_b64url_32(&host_out.h_nonce_b64).unwrap();
        let h_pub = decode_b64url_65_p256_pub(&host_out.h_pub_b64).unwrap();
        let h_mac = decode_b64url_32(&host_out.h_mac_b64).unwrap();
        let expected_h_mac =
            compute_h_mac(&e2ee_key, &room_id, device_id, &c_nonce, &c_pub, &h_nonce, &h_pub)
                .unwrap();
        assert_eq!(h_mac, expected_h_mac);

        let ecdh_ss = c_ephem.agree(&h_pub).unwrap();
        let client_keys = derive_session_keys(
            &e2ee_key, &ecdh_ss, &room_id, device_id, &c_nonce, &h_nonce,
        )
        .unwrap();
        let mut client_cipher =
            SessionCipher::new_client(room_id.clone(), device_id.to_string(), client_keys);

        // Bidirectional framing
        let f_c2h = client_cipher.encrypt_frame_b64(br#"{"t":"hello"}"#).unwrap();
        assert_eq!(host_cipher.decrypt_frame_b64(&f_c2h).unwrap(), br#"{"t":"hello"}"#);
        // Replay rejected immediately
        assert!(host_cipher.decrypt_frame_b64(&f_c2h).is_err());

        let f_h2c = host_cipher.encrypt_frame_b64(br#"{"t":"a2ui"}"#).unwrap();
        assert_eq!(client_cipher.decrypt_frame_b64(&f_h2c).unwrap(), br#"{"t":"a2ui"}"#);
        assert!(client_cipher.decrypt_frame_b64(&f_h2c).is_err());
    }

    #[test]
    fn forward_secret_remote_pairing_roundtrip() {
        let code = "AbCdEfGhIjKlMnOpQrStUv";
        let fp = [0xABu8; 32];
        let room_id = derive_room_id("pair_host_secret_0123456789abcdefghijklmnopqrstuvwxyz");

        let c_ephem = EphemeralP256::generate().unwrap();
        let c_pub = c_ephem.public_key_65;
        let req_nonce = random_bytes::<12>().unwrap();
        let req_ct = encrypt_pair_request(
            code,
            &fp,
            &room_id,
            &c_pub,
            &req_nonce,
            br#"{"t":"pair_exchange","code":"AbCdEfGhIjKlMnOpQrStUv"}"#,
        )
        .unwrap();

        let decrypted_req =
            decrypt_pair_request(code, &fp, &room_id, &c_pub, &req_nonce, &req_ct).unwrap();
        assert!(String::from_utf8(decrypted_req).unwrap().contains("pair_exchange"));
        // Wrong code fails GCM tag
        assert!(decrypt_pair_request("wrong", &fp, &room_id, &c_pub, &req_nonce, &req_ct).is_err());

        let h_ephem = EphemeralP256::generate().unwrap();
        let h_pub = h_ephem.public_key_65;
        let h_ss = h_ephem.agree(&c_pub).unwrap();
        let c_ss = c_ephem.agree(&h_pub).unwrap();
        assert_eq!(h_ss, c_ss);

        let resp_nonce = random_bytes::<12>().unwrap();
        let resp_ct = encrypt_pair_response(
            &h_ss,
            code,
            &fp,
            &room_id,
            &c_pub,
            &h_pub,
            &resp_nonce,
            br#"{"device_id":"dev_1"}"#,
        )
        .unwrap();
        let decrypted_resp = decrypt_pair_response(
            &c_ss, code, &fp, &room_id, &c_pub, &h_pub, &resp_nonce, &resp_ct,
        )
        .unwrap();
        assert_eq!(decrypted_resp, br#"{"device_id":"dev_1"}"#);
    }

    #[test]
    fn cross_language_deterministic_crypto_vectors() {
        // Fixed inputs shared verbatim with KMP `RelayEnvelopeCodecTest.kt`!
        let host_secret = "vector_host_secret_0123456789abcdefghijklmnop";
        let room_id = derive_room_id(host_secret);
        let gate_key = derive_room_gate_key(host_secret).unwrap();
        let device_id = "dev_vector01";
        let e2ee_key = [0x11u8; 32];
        let ecdh_ss = [0x22u8; 32];
        let c_nonce = [0x33u8; 32];
        let h_nonce = [0x44u8; 32];
        let mut c_pub = [0x55u8; 65];
        c_pub[0] = 0x04;
        let mut h_pub = [0x66u8; 65];
        h_pub[0] = 0x04;
        let fp = [0x77u8; 32];
        let code = "PAIR_CODE_VECTOR_1234";

        let rev_proof = compute_revocation_proof(&e2ee_key, &room_id, device_id);
        let c_mac = compute_c_mac(&e2ee_key, &room_id, device_id, &c_nonce, &c_pub).unwrap();
        let h_mac =
            compute_h_mac(&e2ee_key, &room_id, device_id, &c_nonce, &c_pub, &h_nonce, &h_pub)
                .unwrap();
        let keys = derive_session_keys(
            &e2ee_key, &ecdh_ss, &room_id, device_id, &c_nonce, &h_nonce,
        )
        .unwrap();

        let frame_c2h = encrypt_session_frame_raw(
            &keys.key_c2h,
            &keys.session_id,
            &room_id,
            device_id,
            DIR_C2H,
            "c2h",
            1,
            br#"{"t":"hello","include_ended":true}"#,
        )
        .unwrap();
        let (seq, pt) = decrypt_session_frame_raw(
            &keys.key_c2h,
            &keys.session_id,
            &room_id,
            device_id,
            DIR_C2H,
            "c2h",
            0,
            &frame_c2h,
        )
        .unwrap();
        assert_eq!(seq, 1);
        assert_eq!(pt, br#"{"t":"hello","include_ended":true}"#);

        let pair_req_nonce = [0x88u8; 12];
        let pair_req_ct = encrypt_pair_request(
            code,
            &fp,
            &room_id,
            &c_pub,
            &pair_req_nonce,
            br#"{"t":"pair_exchange"}"#,
        )
        .unwrap();

        let pair_resp_nonce = [0x99u8; 12];
        let pair_resp_ct = encrypt_pair_response(
            &ecdh_ss,
            code,
            &fp,
            &room_id,
            &c_pub,
            &h_pub,
            &pair_resp_nonce,
            br#"{"device_id":"dev_vector01"}"#,
        )
        .unwrap();

        let fcm_nonce = [0xAAu8; 12];
        let fcm_env = encrypt_fcm_envelope_with_nonce(
            &e2ee_key,
            device_id,
            &fcm_nonce,
            br#"{"title":"Claude","body":"Ready"}"#,
        )
        .unwrap();
        assert_eq!(
            decrypt_fcm_envelope(&e2ee_key, device_id, &fcm_env).unwrap(),
            br#"{"title":"Claude","body":"Ready"}"#
        );

        // Emit vectors when run with --nocapture so KMP tests lock onto exact Rust bytes.
        println!("VEC_ROOM_ID={room_id}");
        println!("VEC_GATE_KEY={}", URL_SAFE_NO_PAD.encode(gate_key));
        println!("VEC_REV_PROOF={rev_proof}");
        println!("VEC_C_MAC={}", URL_SAFE_NO_PAD.encode(c_mac));
        println!("VEC_H_MAC={}", URL_SAFE_NO_PAD.encode(h_mac));
        println!("VEC_SESSION_ID={}", URL_SAFE_NO_PAD.encode(keys.session_id));
        println!("VEC_KEY_C2H={}", URL_SAFE_NO_PAD.encode(keys.key_c2h));
        println!("VEC_KEY_H2C={}", URL_SAFE_NO_PAD.encode(keys.key_h2c));
        println!("VEC_FRAME_C2H={}", URL_SAFE_NO_PAD.encode(&frame_c2h));
        println!("VEC_PAIR_REQ_CT={}", URL_SAFE_NO_PAD.encode(&pair_req_ct));
        println!("VEC_PAIR_RESP_CT={}", URL_SAFE_NO_PAD.encode(&pair_resp_ct));
        println!("VEC_FCM_ENV={fcm_env}");
    }
}
