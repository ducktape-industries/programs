//! An exit's settings, kept by its owner in files: the ownership group whose phones it admits, its
//! region, the site REALITY hands strangers to (`host:port`) and the resolver its phones ask.
use serde::Deserialize;

use crate::Handshake;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub group: u64,
    pub region: String,
    pub handshake: Handshake,
    pub dns: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    group: u64,
    region: String,
    handshake: String,
    dns: String,
}

pub fn read(bytes: Vec<u8>) -> Result<Settings, String> {
    let text = String::from_utf8(bytes).map_err(|_| "is not text".to_owned())?;
    parsed(&text)
}

pub fn parsed(text: &str) -> Result<Settings, String> {
    let written: Written = toml::from_str(text).map_err(|error| error.to_string())?;
    let (server, port) = (written.handshake.rsplit_once(':'))
        .ok_or_else(|| format!("handshake {:?} is not host:port", written.handshake))?;
    let port = (port.parse::<u16>())
        .map_err(|_| format!("handshake port {port:?} is not a port number"))?;
    if server.is_empty() {
        return Err(format!("handshake {:?} names no host", written.handshake));
    }
    Ok(Settings {
        group: written.group,
        region: written.region,
        handshake: Handshake {
            server: server.to_owned(),
            port,
        },
        dns: written.dns,
    })
}
