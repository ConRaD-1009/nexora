//! 加载实例级 OIDC 签名材料，生成客户端验签所需的 JWKS 和成对主体标识。

use crate::db;
use crate::db::Pool;
use aes_gcm::Aes256Gcm;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use openssl::{
    hash::MessageDigest,
    pkey::{PKey, Private},
    rsa::Rsa,
    sign::Signer,
};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io;

const RSA_CONTEXT: &str = "authdock:oidc:rs256";
const SUB_CONTEXT: &str = "authdock:oidc:subject";
pub struct Keys {
    rsa: PKey<Private>,
    subject_key: PKey<Private>,
    kid: String,
    pub jwks: Value,
}

impl Keys {
    /// 读取首装时确定的 Issuer，供部署参数未显式提供地址时复用。
    pub async fn stored_issuer(db: &Pool) -> sqlx::Result<Option<String>> {
        db::query_scalar("SELECT issuer FROM authdock_signing WHERE id=1")
            .fetch_optional(db)
            .await
    }

    /// 首装生成签名材料，后续启动解密原材料，并拒绝隐式更换 Issuer。
    pub async fn load(db: &Pool, key: &Aes256Gcm, issuer: &str) -> io::Result<Self> {
        let row: Option<(String, String, String)> =
            db::query_as("SELECT issuer,private_key,subject_key FROM authdock_signing WHERE id=1")
                .fetch_optional(db)
                .await
                .map_err(io::Error::other)?;
        let (rsa, subject_key) = match row {
            Some((stored, rsa, sub)) => {
                if stored != issuer {
                    return Err(io::Error::other(
                        "NEXORA_ORIGIN differs from the stored AuthDock issuer",
                    ));
                }
                let rsa = crate::secrets::open(key, RSA_CONTEXT, &rsa)
                    .map_err(|_| io::Error::other("Cannot decrypt AuthDock signing key"))?;
                let sub = crate::secrets::open(key, SUB_CONTEXT, &sub)
                    .map_err(|_| io::Error::other("Cannot decrypt AuthDock subject key"))?;
                (
                    PKey::private_key_from_der(&rsa).map_err(io::Error::other)?,
                    PKey::hmac(&sub).map_err(io::Error::other)?,
                )
            }
            None => {
                let rsa =
                    tokio::task::spawn_blocking(|| Rsa::generate(2048).and_then(PKey::from_rsa))
                        .await
                        .map_err(io::Error::other)?
                        .map_err(io::Error::other)?;
                let mut sub = [0u8; 32];
                openssl::rand::rand_bytes(&mut sub).map_err(io::Error::other)?;
                let der = rsa.private_key_to_der().map_err(io::Error::other)?;
                let sealed_rsa = crate::secrets::seal(key, RSA_CONTEXT, &der)
                    .map_err(|_| io::Error::other("Cannot seal AuthDock signing key"))?;
                let sealed_sub = crate::secrets::seal(key, SUB_CONTEXT, &sub)
                    .map_err(|_| io::Error::other("Cannot seal AuthDock subject key"))?;
                db::query("INSERT INTO authdock_signing VALUES(1,?,?,?)")
                    .bind(issuer)
                    .bind(sealed_rsa)
                    .bind(sealed_sub)
                    .execute(db)
                    .await
                    .map_err(io::Error::other)?;
                (rsa, PKey::hmac(&sub).map_err(io::Error::other)?)
            }
        };
        let kid = URL_SAFE_NO_PAD.encode(Sha256::digest(
            rsa.public_key_to_der().map_err(io::Error::other)?,
        ));
        let public = rsa.rsa().map_err(io::Error::other)?;
        let jwks = json!({"keys":[{"kty":"RSA","use":"sig","alg":"RS256","kid":kid,
            "n":URL_SAFE_NO_PAD.encode(public.n().to_vec()),
            "e":URL_SAFE_NO_PAD.encode(public.e().to_vec())}]});
        Ok(Self {
            rsa,
            subject_key,
            kid,
            jwks,
        })
    }

    /// 以回调主机和账户 ID 生成稳定主体标识，减少不同应用之间关联账号的可能。
    pub fn subject(&self, sector: &str, user: i64) -> crate::api::Result<String> {
        let mut signer = Signer::new(MessageDigest::sha256(), &self.subject_key)
            .map_err(|_| crate::api::internal())?;
        signer
            .update(sector.as_bytes())
            .map_err(|_| crate::api::internal())?;
        signer.update(&[0]).map_err(|_| crate::api::internal())?;
        signer
            .update(&user.to_be_bytes())
            .map_err(|_| crate::api::internal())?;
        Ok(URL_SAFE_NO_PAD.encode(signer.sign_to_vec().map_err(|_| crate::api::internal())?))
    }

    /// 用当前 RSA 私钥签发包含密钥标识的 RS256 JWT。
    pub fn sign(&self, claims: &impl Serialize) -> crate::api::Result<String> {
        use crate::api::internal;
        let head = json!({"typ":"JWT","alg":"RS256","kid":self.kid});
        let encode = |value: &Value| {
            serde_json::to_vec(value)
                .map(|bytes| URL_SAFE_NO_PAD.encode(bytes))
                .map_err(|_| internal())
        };
        let input = format!(
            "{}.{}",
            encode(&head)?,
            encode(&serde_json::to_value(claims).map_err(|_| internal())?)?
        );
        let mut signer = Signer::new(MessageDigest::sha256(), &self.rsa).map_err(|_| internal())?;
        signer.update(input.as_bytes()).map_err(|_| internal())?;
        let sig = URL_SAFE_NO_PAD.encode(signer.sign_to_vec().map_err(|_| internal())?);
        Ok(format!("{input}.{sig}"))
    }
}
