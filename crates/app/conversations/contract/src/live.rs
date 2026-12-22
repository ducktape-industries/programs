use sha2::{Digest, Sha256};

pub fn typing_room(root_key: &str) -> String {
    format!(
        "typing/{}",
        program::abi::hex(&Sha256::digest(root_key.as_bytes()))
    )
}
