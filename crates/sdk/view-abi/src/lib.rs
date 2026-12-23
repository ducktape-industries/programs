//! A view is a plain core wasm module: one import, `ducktape_view.panicked(ptr, len)`, and the
//! exports `README.md` lists; bytes cross through the view's own memory, a `u64` naming where they
//! are ([`pack`]). [`WASM_FEATURES`] and `README.md` say which wasm it may hold.

pub const WASM_FEATURES: [&str; 5] = [
    "sign-extension",
    "saturating-float-to-int",
    "multi-value",
    "bulk-memory",
    "reference-types",
];

/// The module the view's one import lives in.
pub const IMPORT_MODULE: &str = "ducktape_view";

pub fn pack(ptr: u32, len: u32) -> u64 {
    (u64::from(ptr) << 32) | u64::from(len)
}

pub fn unpack(packed: u64) -> (u32, u32) {
    ((packed >> 32) as u32, packed as u32)
}

/// `0` and the bytes, or `1` and the refusal sentence.
pub fn encode_result(result: Result<Vec<u8>, String>) -> Vec<u8> {
    let (tag, body) = match result {
        Ok(bytes) => (0, bytes),
        Err(sentence) => (1, sentence.into_bytes()),
    };
    let mut out = Vec::with_capacity(body.len() + 1);
    out.push(tag);
    out.extend_from_slice(&body);
    out
}

/// `None` is an answer no view built on this crate writes.
pub fn decode_result(bytes: &[u8]) -> Option<Result<Vec<u8>, String>> {
    let (tag, body) = bytes.split_first()?;
    match tag {
        0 => Some(Ok(body.to_vec())),
        1 => Some(Err(String::from_utf8_lossy(body).into_owned())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_round_trip() {
        assert_eq!(unpack(pack(0xdead_beef, 7)), (0xdead_beef, 7));
        for result in [
            Ok(vec![1, 0, 2]),
            Ok(Vec::new()),
            Err("not yet".to_string()),
        ] {
            assert_eq!(decode_result(&encode_result(result.clone())), Some(result));
        }
        assert_eq!(decode_result(&[]), None);
        assert_eq!(decode_result(&[2, 0]), None);
    }
}
