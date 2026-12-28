//! R-50 고유식별정보(여권번호) 암호화. 저장은 AES-256-GCM, 검색은 HMAC-SHA256.
use aes_gcm::{aead::Aead, Aes256Gcm, Key, KeyInit, Nonce};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

#[derive(Clone)]
pub struct IdCipher {
    enc: Aes256Gcm,
    mac_key: [u8; 32],
}

fn derive(label: &str, secret: &str) -> [u8; 32] {
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()).expect("HMAC 키 길이 제한 없음");
    m.update(label.as_bytes());
    m.finalize().into_bytes().into()
}

impl IdCipher {
    pub fn new(secret: &str) -> Self {
        let k = derive("cbr/id/enc", secret);
        Self { enc: Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&k)), mac_key: derive("cbr/id/mac", secret) }
    }
    /// nonce(12바이트) || 암호문
    pub fn encrypt(&self, plain: &str, nonce: [u8; 12]) -> Vec<u8> {
        let mut out = nonce.to_vec();
        out.extend(self.enc.encrypt(Nonce::from_slice(&nonce), plain.as_bytes()).expect("짧은 평문 암호화"));
        out
    }
    pub fn decrypt(&self, data: &[u8]) -> Option<String> {
        if data.len() < 12 {
            return None;
        }
        let (n, c) = data.split_at(12);
        String::from_utf8(self.enc.decrypt(Nonce::from_slice(n), c).ok()?).ok()
    }
    pub fn blind_index(&self, plain: &str) -> Vec<u8> {
        let mut m = <Hmac<Sha256> as Mac>::new_from_slice(&self.mac_key).expect("HMAC 키 길이 제한 없음");
        m.update(plain.as_bytes());
        m.finalize().into_bytes().to_vec()
    }
}

pub fn mask_id(plain: &str) -> String {
    let n = plain.chars().count();
    plain.chars().enumerate().map(|(i, c)| if i < 2 || i + 2 >= n { c } else { '*' }).collect()
}

pub fn sha256(data: &[u8]) -> Vec<u8> {
    Sha256::digest(data).to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_and_wrong_key() {
        let c = IdCipher::new("k1");
        let e = c.encrypt("ZZ1234567", [7; 12]);
        assert_eq!(c.decrypt(&e).as_deref(), Some("ZZ1234567"));
        assert_eq!(IdCipher::new("k2").decrypt(&e), None);
        assert_eq!(c.blind_index("ZZ1"), c.blind_index("ZZ1"));
        assert_ne!(c.blind_index("ZZ1"), c.blind_index("ZZ2"));
    }
    #[test]
    fn mask() {
        assert_eq!(mask_id("ZZ1234567"), "ZZ*****67");
    }
}
