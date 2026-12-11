use crate::api::{Result, internal};
use aes_gcm::{
    AeadCore, Nonce,
    aead::{Aead, Payload},
};

pub fn seal(key: &aes_gcm::Aes256Gcm, context: &str, bytes: &[u8]) -> Result<String> {
    let n = aes_gcm::Aes256Gcm::generate_nonce(&mut rand::rngs::OsRng);
    let data = key
        .encrypt(
            &n,
            Payload {
                msg: bytes,
                aad: context.as_bytes(),
            },
        )
        .map_err(|_| internal())?;
    Ok(hex::encode([n.as_slice(), data.as_slice()].concat()))
}
pub fn open(key: &aes_gcm::Aes256Gcm, context: &str, encoded: &str) -> Result<Vec<u8>> {
    let bytes = hex::decode(encoded).map_err(|_| internal())?;
    if bytes.len() < 12 {
        return Err(internal());
    }
    key.decrypt(
        Nonce::from_slice(&bytes[..12]),
        Payload {
            msg: &bytes[12..],
            aad: context.as_bytes(),
        },
    )
    .map_err(|_| internal())
}
