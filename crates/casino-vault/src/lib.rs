//! 신분증 번호 암호화.
//!
//! 번호는 AES-256-GCM 으로 잠가 저장하고, 같은 번호를 찾을 때는 잠긴 값을 풀지 않고 HMAC-SHA-256 값을 비교한다.
//! 두 열쇠는 `CASINO_ID_KEY` 하나에서 용도별로 뽑아 쓴다. 이 값을 잃어버리면 저장한 번호를 되살릴 수 없다.

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, Key, KeyInit, Nonce};
use anyhow::{Result, anyhow, bail};
use hmac::{Hmac, Mac};
use sha2::Sha256;

/// 열쇠를 정하지 않은 체험 환경에서 쓰는 값
const DEMO_KEY: &str = "casino-demo-only-identity-key";
const NONCE_LEN: usize = 12;

#[derive(Clone)]
pub struct Vault {
    cipher: Aes256Gcm,
    lookup_key: [u8; 32],
    demo: bool,
}

fn mac(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut m = <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC 은 길이와 관계없이 열쇠를 받는다");
    m.update(data);
    m.finalize().into_bytes().into()
}

impl Vault {
    pub fn new(secret: &str) -> Self {
        let key = mac(secret.as_bytes(), b"casino identity encryption v1");
        let key: &Key<Aes256Gcm> = (&key).into();
        Vault { cipher: Aes256Gcm::new(key), lookup_key: mac(secret.as_bytes(), b"casino identity lookup v1"), demo: secret == DEMO_KEY }
    }

    /// `CASINO_ID_KEY` 에서 열쇠를 읽는다. 없으면 체험용 열쇠를 쓴다
    pub fn from_env() -> Result<Self> {
        match std::env::var("CASINO_ID_KEY") {
            Ok(v) if v.is_empty() => Ok(Self::new(DEMO_KEY)),
            Ok(v) if v.len() < 16 => bail!("CASINO_ID_KEY 는 16자 이상이어야 합니다"),
            Ok(v) => Ok(Self::new(&v)),
            Err(_) => Ok(Self::new(DEMO_KEY)),
        }
    }

    /// 체험용 열쇠를 쓰고 있는지. 실제 고객 정보를 넣기 전에 바꿔야 한다
    pub fn is_demo(&self) -> bool {
        self.demo
    }

    /// 번호를 잠근다. 앞 12바이트는 매번 새로 뽑는 값이라 같은 번호도 저장할 때마다 달라진다
    pub fn seal(&self, plain: &str) -> Result<Vec<u8>> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|e| anyhow!("난수를 만들 수 없습니다: {e}"))?;
        let body =
            self.cipher.encrypt(&Nonce::from(nonce), plain.as_bytes()).map_err(|_| anyhow!("신분증 번호를 암호화하지 못했습니다"))?;
        Ok([nonce.as_slice(), &body].concat())
    }

    /// 잠긴 번호를 푼다. 열쇠가 다르거나 내용이 바뀌었으면 실패한다
    pub fn open(&self, sealed: &[u8]) -> Result<String> {
        let Some((nonce, body)) = sealed.split_at_checked(NONCE_LEN) else { bail!("암호문이 너무 짧습니다") };
        let nonce: [u8; NONCE_LEN] = nonce.try_into()?;
        let plain = self
            .cipher
            .decrypt(&Nonce::from(nonce), body)
            .map_err(|_| anyhow!("신분증 번호를 풀 수 없습니다. CASINO_ID_KEY 가 데이터를 만들 때와 같은지 확인해 주세요"))?;
        Ok(String::from_utf8(plain)?)
    }

    /// 번호로 고객을 찾을 때 쓰는 값. 대소문자와 빈칸을 무시한다
    pub fn lookup(&self, plain: &str) -> String {
        let clean: String = plain.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect();
        mac(&self.lookup_key, clean.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// 화면에 보이는 번호. 앞 두 자리와 끝 두 자리만 남긴다
pub fn mask(plain: &str) -> String {
    let chars: Vec<char> = plain.chars().collect();
    let hide = chars.len().saturating_sub(4);
    chars.iter().enumerate().map(|(i, c)| if i >= 2 && i < 2 + hide { '*' } else { *c }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_tamper() {
        let v = Vault::new("test-secret-0123456789");
        let sealed = v.seal("ZZ1234567").unwrap();
        assert_eq!(v.open(&sealed).unwrap(), "ZZ1234567");
        assert_ne!(sealed, v.seal("ZZ1234567").unwrap(), "저장할 때마다 달라야 한다");
        let mut broken = sealed.clone();
        *broken.last_mut().unwrap() ^= 1;
        assert!(v.open(&broken).is_err());
        assert!(v.open(&sealed[..5]).is_err());
        assert!(Vault::new("another-secret-012345").open(&sealed).is_err());
    }

    #[test]
    fn lookup_ignores_case_and_spaces() {
        let v = Vault::new("test-secret-0123456789");
        assert_eq!(v.lookup("zz 123-4567"), v.lookup("ZZ1234567"));
        assert_ne!(v.lookup("ZZ1234567"), v.lookup("ZZ1234568"));
        assert_ne!(v.lookup("ZZ1234567"), Vault::new("another-secret-012345").lookup("ZZ1234567"));
        assert_eq!(v.lookup("ZZ1234567").len(), 64);
    }

    #[test]
    fn mask_keeps_both_ends() {
        assert_eq!(mask("ZZ1234567"), "ZZ*****67");
        assert_eq!(mask("AB"), "AB");
    }
}
