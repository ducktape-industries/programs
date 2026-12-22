pub fn unescaped(body: &[u8]) -> Option<String> {
    quoted(body).ok()
}

pub fn quoted(body: &[u8]) -> Result<String, serde_json::Error> {
    let quoted = [b"\"".as_slice(), body, b"\""].concat();
    serde_json::from_slice(&quoted)
}
