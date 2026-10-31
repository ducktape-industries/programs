use crate::config;
use grammers_tl_types::{self as tl, Deserializable, Identifiable, Serializable};

#[test]
fn login_uses_the_build_time_app_registration() {
    let bytes = config::send_code("+12345".into());
    assert_eq!(
        &bytes[..4],
        tl::functions::auth::SendCode::CONSTRUCTOR_ID.to_le_bytes()
    );
    let request = tl::functions::auth::SendCode::from_bytes(&bytes[4..]).unwrap();
    let expected_id: i32 = option_env!("TELEGRAM_API_ID")
        .unwrap_or("0")
        .parse()
        .unwrap();
    assert_eq!(request.api_id, expected_id);
    assert_eq!(
        request.api_hash,
        option_env!("TELEGRAM_API_HASH").unwrap_or("")
    );
}

#[test]
fn initialization_uses_the_build_time_app_id() {
    let body = tl::functions::help::GetConfig {}.to_bytes();
    let bytes = config::initialize(&body);
    let mut cursor = tl::Cursor::from_slice(&bytes);
    assert_eq!(
        u32::deserialize(&mut cursor).unwrap(),
        tl::functions::InvokeWithLayer::<()>::CONSTRUCTOR_ID
    );
    assert_eq!(i32::deserialize(&mut cursor).unwrap(), tl::LAYER);
    assert_eq!(
        u32::deserialize(&mut cursor).unwrap(),
        tl::functions::InitConnection::<()>::CONSTRUCTOR_ID
    );
    let request = tl::functions::InitConnection::<u32>::deserialize(&mut cursor).unwrap();
    let expected_id: i32 = option_env!("TELEGRAM_API_ID")
        .unwrap_or("0")
        .parse()
        .unwrap();
    assert_eq!(request.api_id, expected_id);
    assert_eq!(
        request.query,
        tl::functions::help::GetConfig::CONSTRUCTOR_ID
    );
}
