//! The sing-box server config an exit runs: VLESS with REALITY on its TCP listen port, Hysteria2
//! on its UDP one, one user per admitted phone, everything out direct except SMTP, refused.
use serde_json::{Value, json};

pub const SMTP: [u16; 3] = [25, 465, 587];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Admitted {
    pub name: String,
    pub credential: exit::Credential,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handshake {
    pub server: String,
    pub port: u16,
}

#[derive(Debug, Clone)]
pub struct Server<'a> {
    pub reality_private: &'a str,
    pub handshake: &'a Handshake,
    pub tcp: Option<u16>,
    pub udp: Option<u16>,
    pub certificate: &'a [String],
    pub key: &'a [String],
    pub admitted: &'a [Admitted],
}

fn vless(server: &Server, port: u16) -> Value {
    let users: Vec<Value> = (server.admitted.iter())
        .map(|admitted| {
            json!({
                "name": admitted.name,
                "uuid": admitted.credential.uuid,
                "flow": "xtls-rprx-vision",
            })
        })
        .collect();
    let short_ids: Vec<&str> = (server.admitted.iter())
        .map(|admitted| admitted.credential.short_id.as_str())
        .collect();
    json!({
        "type": "vless",
        "tag": "vless",
        "listen": "::",
        "listen_port": port,
        "users": users,
        "tls": {
            "enabled": true,
            "server_name": server.handshake.server,
            "reality": {
                "enabled": true,
                "handshake": {
                    "server": server.handshake.server,
                    "server_port": server.handshake.port,
                },
                "private_key": server.reality_private,
                "short_id": short_ids,
            },
        },
    })
}

fn hysteria2(server: &Server, port: u16) -> Value {
    let users: Vec<Value> = (server.admitted.iter())
        .map(|admitted| json!({"name": admitted.name, "password": admitted.credential.password}))
        .collect();
    json!({
        "type": "hysteria2",
        "tag": "hysteria2",
        "listen": "::",
        "listen_port": port,
        "users": users,
        "tls": {
            "enabled": true,
            "server_name": crate::cert::NAME,
            "certificate": server.certificate,
            "key": server.key,
        },
    })
}

pub fn config(server: &Server) -> Value {
    let tcp = server.tcp.map(|port| vless(server, port));
    let udp = server.udp.map(|port| hysteria2(server, port));
    let inbounds: Vec<Value> = tcp.into_iter().chain(udp).collect();
    json!({
        "log": {"level": "warn"},
        "inbounds": inbounds,
        "outbounds": [{"type": "direct", "tag": "direct"}],
        "route": {
            "rules": [{"port": SMTP, "action": "reject"}],
            "final": "direct",
        },
    })
}
