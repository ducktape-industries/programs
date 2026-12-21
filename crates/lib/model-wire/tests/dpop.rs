use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use model_wire::dpop::{self, Key};
use p256::ecdsa::signature::Verifier as _;
use p256::ecdsa::{Signature, SigningKey};

fn read(part: &str) -> serde_json::Value {
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).unwrap()).unwrap()
}

#[test]
fn a_key_names_its_public_point_and_keeps_its_secret() {
    let key = Key::from_secret(&[7u8; 32]).unwrap();
    let point = SigningKey::from_slice(&[7u8; 32])
        .unwrap()
        .verifying_key()
        .to_sec1_point(false);
    assert_eq!((key.kty.as_str(), key.crv.as_str()), ("EC", "P-256"));
    assert_eq!(key.x, URL_SAFE_NO_PAD.encode(point.x().unwrap()));
    assert_eq!(key.y, URL_SAFE_NO_PAD.encode(point.y().unwrap()));
    assert_eq!(URL_SAFE_NO_PAD.decode(&key.d).unwrap(), [7u8; 32]);
    assert!(Key::from_secret(&[0u8; 32]).is_err());
}

#[test]
fn a_proof_is_signed_by_the_key_for_the_token_address_and_shows_only_its_public_half() {
    let key = Key::from_secret(&[7u8; 32]).unwrap();
    let token = "https://oauth2.googleapis.com/token";
    let proven = dpop::proof(&key, token, "one", 1_800_000_000, Some("n")).unwrap();
    let parts: Vec<&str> = proven.split('.').collect();
    let public = serde_json::json!({ "kty": "EC", "crv": "P-256", "x": key.x, "y": key.y });
    let header = serde_json::json!({ "typ": "dpop+jwt", "alg": "ES256", "jwk": public });
    assert_eq!(read(parts[0]), header);
    let claims = serde_json::json!({ "jti": "one", "htm": "POST", "htu": token, "iat": 1_800_000_000u64, "nonce": "n" });
    assert_eq!(read(parts[1]), claims);
    let signature = Signature::from_slice(&URL_SAFE_NO_PAD.decode(parts[2]).unwrap()).unwrap();
    let signed = format!("{}.{}", parts[0], parts[1]);
    let signer = SigningKey::from_slice(&[7u8; 32]).unwrap();
    assert!(
        signer
            .verifying_key()
            .verify(signed.as_bytes(), &signature)
            .is_ok()
    );
    let unnonced = dpop::proof(&key, token, "two", 1, None).unwrap();
    let unnonced: Vec<&str> = unnonced.split('.').collect();
    assert_eq!(read(unnonced[1]).get("nonce"), None);
}

#[test]
fn only_a_dpop_token_type_binds_the_access_token() {
    assert!(dpop::binds_access(Some("DPoP")));
    assert!(dpop::binds_access(Some("dpop")));
    assert!(!dpop::binds_access(Some("Bearer")));
    assert!(!dpop::binds_access(None));
}

#[test]
fn an_id_is_the_unpadded_url_safe_sha256_of_its_text() {
    assert_eq!(
        dpop::id_of("abc"),
        "ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0"
    );
}
