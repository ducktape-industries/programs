//! RFC 9449 proofs of possession, as Google's token endpoint asks them of a Google AI Ultra plan's
//! grant: the P-256 key its sign-in makes and keeps beside the grant, and the ES256 proof each
//! token request carries, named by the hash of the code it trades or of a refresh's own seed.
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use p256::ecdsa::{Signature, SigningKey, signature::Signer as _};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest as _, Sha256};

pub const HEADER: &str = "dpop";
pub const NONCE_HEADER: &str = "dpop-nonce";
pub const NONCE_ASKED: &str = "use_dpop_nonce";
pub const BOUND_TOKEN_TYPE: &str = "DPoP";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    pub kty: String,
    pub crv: String,
    pub x: String,
    pub y: String,
    pub d: String,
}

impl Key {
    pub fn from_secret(secret: &[u8; 32]) -> Result<Key, String> {
        let signer = SigningKey::from_slice(secret).map_err(|error| error.to_string())?;
        let point = signer.verifying_key().to_sec1_point(false);
        let (Some(x), Some(y)) = (point.x(), point.y()) else {
            return Err("the key's public point is the identity".to_owned());
        };
        Ok(Key {
            kty: "EC".to_owned(),
            crv: "P-256".to_owned(),
            x: URL_SAFE_NO_PAD.encode(x),
            y: URL_SAFE_NO_PAD.encode(y),
            d: URL_SAFE_NO_PAD.encode(secret),
        })
    }
}

pub fn binds_access(token_type: Option<&str>) -> bool {
    token_type.is_some_and(|kind| kind.eq_ignore_ascii_case(BOUND_TOKEN_TYPE))
}

pub fn id_of(text: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(text.as_bytes()))
}

pub fn proof(
    key: &Key,
    url: &str,
    id: &str,
    at_seconds: u64,
    nonce: Option<&str>,
) -> Result<String, String> {
    let public = json!({ "kty": key.kty, "crv": key.crv, "x": key.x, "y": key.y });
    let header = json!({ "typ": "dpop+jwt", "alg": "ES256", "jwk": public });
    let mut claims = json!({ "jti": id, "htm": "POST", "htu": url, "iat": at_seconds });
    if let Some(nonce) = nonce {
        claims["nonce"] = json!(nonce);
    }
    let header = URL_SAFE_NO_PAD.encode(header.to_string());
    let claims = URL_SAFE_NO_PAD.encode(claims.to_string());
    let signed = format!("{header}.{claims}");
    let secret = URL_SAFE_NO_PAD
        .decode(&key.d)
        .map_err(|error| error.to_string())?;
    let signer = SigningKey::from_slice(&secret).map_err(|error| error.to_string())?;
    let signature: Signature = signer.sign(signed.as_bytes());
    let signature = URL_SAFE_NO_PAD.encode(signature.to_bytes());
    Ok(format!("{signed}.{signature}"))
}
