//! The sing-box profile a phone runs to go out through an exit: a TUN inbound, REALITY first and
//! Hysteria2 beside it under one urltest, and names resolved through the exit at its resolver.
use serde_json::{Value, json};

use crate::Credential;
use crate::published::{Public, Reach};

const TUN_ADDRESSES: [&str; 2] = ["172.18.0.1/30", "fdfe:dcba:9876::1/126"];

fn reality(public: &Public, reach: &Reach, credential: &Credential, port: u16) -> Value {
    json!({
        "type": "vless",
        "tag": "reality",
        "server": reach.address,
        "server_port": port,
        "uuid": credential.uuid,
        "flow": "xtls-rprx-vision",
        "tls": {
            "enabled": true,
            "server_name": public.server_name,
            "utls": {"enabled": true, "fingerprint": "chrome"},
            "reality": {
                "enabled": true,
                "public_key": public.reality_public,
                "short_id": credential.short_id,
            },
        },
    })
}

fn hysteria2(public: &Public, reach: &Reach, credential: &Credential, port: u16) -> Value {
    json!({
        "type": "hysteria2",
        "tag": "hysteria2",
        "server": reach.address,
        "server_port": port,
        "password": credential.password,
        "tls": {
            "enabled": true,
            "server_name": crate::CERTIFICATE_NAME,
            "certificate": public.certificate,
        },
    })
}

pub fn profile(public: &Public, reach: &Reach, credential: &Credential) -> Value {
    let tcp = reach
        .tcp
        .map(|port| reality(public, reach, credential, port));
    let udp = reach
        .udp
        .map(|port| hysteria2(public, reach, credential, port));
    let ways: Vec<Value> = tcp.into_iter().chain(udp).collect();
    let tags: Vec<&Value> = ways.iter().map(|way| &way["tag"]).collect();
    let exit = json!({"type": "urltest", "tag": "exit", "outbounds": tags});
    let outbounds: Vec<Value> = ways.iter().cloned().chain([exit]).collect();
    json!({
        "log": {"level": "warn"},
        "dns": {
            "servers": [
                {"type": "udp", "tag": "exit", "server": public.dns, "detour": "exit"},
                {"type": "local", "tag": "local"},
            ],
            "final": "exit",
        },
        "inbounds": [{
            "type": "tun",
            "tag": "tun",
            "address": TUN_ADDRESSES,
            "auto_route": true,
            "strict_route": true,
        }],
        "outbounds": outbounds,
        "route": {
            "rules": [
                {"action": "sniff"},
                {"protocol": "dns", "action": "hijack-dns"},
            ],
            "final": "exit",
            "auto_detect_interface": true,
            "default_domain_resolver": "local",
        },
    })
}
