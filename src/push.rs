//! Messages for browsers, sent through the push service that each of them uses.
//! They are encrypted so that only the browser can read them (RFC 8291), and
//! signed so that the service knows they come from this server (RFC 8292).

use aes_gcm::{
    Aes128Gcm,
    aead::{Aead, KeyInit},
};
use anyhow::{Context, anyhow, ensure};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD as BASE64};
use hmac::{Hmac, Mac};
use p256::{
    PublicKey, SecretKey,
    ecdsa::{Signature, SigningKey, signature::Signer},
    elliptic_curve::sec1::ToSec1Point,
};
use reqwest::Url;
use serde_json::json;
use sha2::Sha256;

/// How long a signature can be used, in seconds. At most a day is allowed.
const SIGNED_FOR: i64 = 12 * 60 * 60;
/// The size that is announced. Everything has to fit in one record.
const RECORD: u32 = 4096;
/// What fits in one, in bytes.
pub const MAX_TEXT: usize = 3000;

/// A new private key.
pub fn new_key() -> SecretKey {
    loop {
        // Nearly all random numbers are a valid key.
        if let Ok(key) = SecretKey::from_slice(&random::<32>()) {
            return key;
        }
    }
}

pub fn key_to_text(key: &SecretKey) -> String {
    BASE64.encode(key.to_bytes())
}

pub fn key_from_text(text: &str) -> anyhow::Result<SecretKey> {
    let bytes = BASE64.decode(text)?;
    SecretKey::from_slice(&bytes).map_err(|_| anyhow!("the key for push messages is damaged"))
}

/// What browsers need to know to subscribe.
pub fn public_text(key: &SecretKey) -> String {
    BASE64.encode(public_bytes(&key.public_key()))
}

fn public_bytes(key: &PublicKey) -> Vec<u8> {
    key.to_sec1_point(false).as_bytes().to_vec()
}

/// What a browser gave us to encrypt with.
pub struct Receiver {
    key: PublicKey,
    secret: Vec<u8>,
}

impl Receiver {
    /// Padding is accepted, as some browsers add that.
    pub fn new(key: &str, secret: &str) -> anyhow::Result<Self> {
        let decode = |text: &str| BASE64.decode(text.trim_end_matches('='));
        let secret = decode(secret)?;
        ensure!(secret.len() == 16, "the secret has the wrong size");
        let key = PublicKey::from_sec1_bytes(&decode(key)?).map_err(|_| anyhow!("invalid key"))?;
        Ok(Self { key, secret })
    }

    pub fn encrypt(&self, text: &str) -> anyhow::Result<Vec<u8>> {
        self.encrypt_with(text, &new_key(), &random::<16>())
    }

    fn encrypt_with(&self, text: &str, own: &SecretKey, salt: &[u8]) -> anyhow::Result<Vec<u8>> {
        ensure!(text.len() <= MAX_TEXT, "the message is too long");
        let (theirs, ours) = (public_bytes(&self.key), public_bytes(&own.public_key()));
        let shared = own.diffie_hellman(&self.key);
        let input = derive(
            &self.secret,
            shared.raw_secret_bytes(),
            &[b"WebPush: info\0", &theirs[..], &ours].concat(),
        );
        let key = derive(salt, &input, b"Content-Encoding: aes128gcm\0");
        let nonce = derive(salt, &input, b"Content-Encoding: nonce\0");
        let cipher = Aes128Gcm::new_from_slice(&key[..16]).context("wrong size")?;
        // The 2 says that this is the last record.
        let text = [text.as_bytes(), &[2]].concat();
        let nonce = nonce[..12].try_into().context("wrong size")?;
        let encrypted = cipher
            .encrypt(nonce, text.as_slice())
            .map_err(|_| anyhow!("failed to encrypt"))?;
        let size = RECORD.to_be_bytes();
        Ok([salt, &size, &[ours.len() as u8], &ours, &encrypted].concat())
    }
}

/// The value of the authorization header for a push service.
pub fn authorization(
    key: &SecretKey,
    endpoint: &str,
    contact: Option<&str>,
    now: i64,
) -> anyhow::Result<String> {
    let audience = Url::parse(endpoint)?.origin().ascii_serialization();
    let mut claims = json!({ "aud": audience, "exp": now + SIGNED_FOR });
    if let Some(contact) = contact {
        claims["sub"] = contact.into();
    }
    let header = json!({ "typ": "JWT", "alg": "ES256" });
    let encode = |value: serde_json::Value| BASE64.encode(value.to_string());
    let signed = format!("{}.{}", encode(header), encode(claims));
    let signature: Signature = SigningKey::from(key).sign(signed.as_bytes());
    let signature = BASE64.encode(signature.to_bytes());
    Ok(format!(
        "vapid t={signed}.{signature}, k={}",
        public_text(key)
    ))
}

/// HKDF for at most 32 bytes.
fn derive(salt: &[u8], input: &[u8], info: &[u8]) -> [u8; 32] {
    let mac = |key: &[u8], parts: &[&[u8]]| -> [u8; 32] {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("any length is fine");
        parts.iter().for_each(|part| mac.update(part));
        mac.finalize().into_bytes().into()
    };
    mac(&mac(salt, &[input]), &[info, &[1]])
}

fn random<const SIZE: usize>() -> [u8; SIZE] {
    let mut bytes = [0; SIZE];
    getrandom::fill(&mut bytes).expect("the system has random numbers");
    bytes
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::{VerifyingKey, signature::Verifier};

    use super::*;

    #[test]
    fn encrypts_like_the_specification() {
        // The example of RFC 8291, in section 5 and appendix A.
        let receiver = Receiver::new(
            "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
            "BTBZMqHH6r4Tts7J_aSIgg",
        )
        .unwrap();
        let own = key_from_text("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw").unwrap();
        let salt = BASE64.decode("DGv6ra1nlYgDCS1FRnbzlw").unwrap();
        let text = "When I grow up, I want to be a watermelon";
        assert_eq!(
            BASE64.encode(receiver.encrypt_with(text, &own, &salt).unwrap()),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS\
             6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Q\
             ulcy4a-fN"
        );
        // Each message is encrypted in another way.
        assert_ne!(
            receiver.encrypt(text).unwrap(),
            receiver.encrypt(text).unwrap()
        );
        assert!(receiver.encrypt(&"a".repeat(MAX_TEXT + 1)).is_err());
        assert!(Receiver::new("BCVx", "BTBZMqHH6r4Tts7J_aSIgg").is_err());
    }

    #[test]
    fn signs_for_the_push_service() {
        let key = key_from_text(&key_to_text(&new_key())).unwrap();
        let header = authorization(
            &key,
            "https://push.example.com:8443/send/abc?d=e",
            Some("https://todo.example.com"),
            1000,
        )
        .unwrap();
        let (token, public) = header
            .strip_prefix("vapid t=")
            .and_then(|rest| rest.split_once(", k="))
            .unwrap();
        assert_eq!(public, public_text(&key));
        let (signed, signature) = token.rsplit_once('.').unwrap();
        let signature = Signature::from_slice(&BASE64.decode(signature).unwrap()).unwrap();
        VerifyingKey::from_sec1_bytes(&BASE64.decode(public).unwrap())
            .unwrap()
            .verify(signed.as_bytes(), &signature)
            .unwrap();
        let claims = BASE64.decode(signed.split_once('.').unwrap().1).unwrap();
        let claims: serde_json::Value = serde_json::from_slice(&claims).unwrap();
        let expected = json!({
            "aud": "https://push.example.com:8443",
            "exp": 1000 + SIGNED_FOR,
            "sub": "https://todo.example.com",
        });
        assert_eq!(claims, expected);
    }
}
