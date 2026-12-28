use anyhow::{anyhow, ensure, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use chacha20poly1305::{
    aead::{Aead, Payload},
    KeyInit, XChaCha20Poly1305, XNonce,
};
use hkdf::Hkdf;
use ring::{
    rand::{SecureRandom, SystemRandom},
    signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519},
};
use sha2::{Digest, Sha256};

pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut data = [0; N];
    SystemRandom::new()
        .fill(&mut data)
        .map_err(|_| anyhow!("random_unavailable"))?;
    Ok(data)
}
pub fn id() -> Result<String> {
    Ok(format!("{:032x}", u128::from_be_bytes(random()?)))
}
pub fn enc(data: impl AsRef<[u8]>) -> String {
    B64.encode(data)
}
pub fn dec(s: &str) -> Result<Vec<u8>> {
    B64.decode(s).map_err(|_| anyhow!("invalid_proof"))
}
pub fn key(s: &str) -> Result<[u8; 32]> {
    dec(s)?.try_into().map_err(|_| anyhow!("invalid_proof"))
}
pub fn digest(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn space_id(owner: &str) -> Result<String> {
    Ok(enc(&Sha256::digest(key(owner)?)[..16]))
}
pub fn derive(seed: &[u8], sid: &str, usage: &str) -> [u8; 32] {
    let mut bytes = [0u8; 32];
    Hkdf::<Sha256>::new(Some(sid.as_bytes()), seed)
        .expand(format!("SAG-FOLDER/1/{usage}").as_bytes(), &mut bytes)
        .expect("32-byte HKDF output");
    bytes
}
fn pair(seed: &[u8; 32]) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(seed).expect("32-byte Ed25519 seed")
}
pub fn public(seed: &[u8; 32]) -> String {
    enc(pair(seed).public_key())
}
pub fn signature(seed: &[u8; 32], fields: &[&str]) -> String {
    enc(pair(seed).sign(format!("SAG-FOLDER/1\n{}", fields.join("\n")).as_bytes()))
}
pub fn verify(pk: &str, sig: &str, fields: &[&str]) -> Result<()> {
    UnparsedPublicKey::new(&ED25519, key(pk)?)
        .verify(
            format!("SAG-FOLDER/1\n{}", fields.join("\n")).as_bytes(),
            &dec(sig)?,
        )
        .map_err(|_| anyhow!("invalid_proof"))
}
pub fn seal(key: &[u8; 32], scope: &str, bytes: &[u8]) -> Result<Vec<u8>> {
    let nonce = random::<24>()?;
    let mut out = nonce.to_vec();
    out.extend(
        XChaCha20Poly1305::new(key.into())
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: bytes,
                    aad: scope.as_bytes(),
                },
            )
            .map_err(|_| anyhow!("encrypt_failed"))?,
    );
    Ok(out)
}
pub fn unseal(key: &[u8; 32], scope: &str, data: &[u8]) -> Result<Vec<u8>> {
    ensure!(data.len() >= 40, "invalid_proof");
    XChaCha20Poly1305::new(key.into())
        .decrypt(
            XNonce::from_slice(&data[..24]),
            Payload {
                msg: &data[24..],
                aad: scope.as_bytes(),
            },
        )
        .map_err(|_| anyhow!("invalid_proof"))
}

const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
pub struct Ticket {
    pub iid: String,
    pub proof: [u8; 32],
    pub wrap: [u8; 32],
    pub signing: [u8; 32],
}
impl Ticket {
    pub fn issue(sid: &str) -> Result<(Self, String)> {
        let seed = random::<16>()?;
        let n = u128::from_be_bytes(seed);
        let mut code = String::new();
        for i in 0..26 {
            if matches!(i, 5 | 10 | 15 | 20) {
                code.push('-')
            }
            code.push(ALPHABET[((n >> (5 * (25 - i))) & 31) as usize] as char);
        }
        Ok((Self::from_seed(sid, &seed), code))
    }
    pub fn parse(sid: &str, code: &str) -> Result<Self> {
        let mut n = 0u128;
        let mut count = 0;
        for ch in code
            .bytes()
            .filter(|v| *v != b'-' && !v.is_ascii_whitespace())
        {
            let p = ALPHABET
                .iter()
                .position(|c| *c == ch.to_ascii_uppercase())
                .ok_or_else(|| anyhow!("invalid_invite"))?;
            ensure!(count != 0 || p < 8, "invalid_invite");
            n = (n << 5) | p as u128;
            count += 1;
        }
        ensure!(count == 26, "invalid_invite");
        Ok(Self::from_seed(sid, &n.to_be_bytes()))
    }
    fn from_seed(sid: &str, seed: &[u8]) -> Self {
        Self {
            iid: digest(derive(seed, sid, "invite/id"))[..32].into(),
            proof: derive(seed, sid, "invite/proof"),
            wrap: derive(seed, sid, "invite/wrap"),
            signing: derive(seed, sid, "invite/sign"),
        }
    }
}
