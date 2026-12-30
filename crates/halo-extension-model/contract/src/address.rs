//! Where a call of an account goes: always to the account's own server, whoever wrote the rest of the
//! address, since the account's key goes with it.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const SCHEMES: [(&str, u16); 2] = [("https://", 443), ("http://", 80)];

enum Host {
    Named,
    At(IpAddr),
}

struct Server<'a> {
    scheme: &'static str,
    host: &'a str,
    is: Host,
    port: Option<u16>,
}

/// What a host is. None where it is none, or an IP address written as only some read it, like `127.1`,
/// `2130706433` or `0x7f.0.0.1`: whoever makes the call would reach an address nothing here saw.
fn read(host: &str) -> Option<Host> {
    let bracketed = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'));
    if let Some(host) = bracketed {
        return Some(Host::At(host.parse::<Ipv6Addr>().ok()?.into()));
    }
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_');
    if host.is_empty() || !host.bytes().all(plain) {
        return None;
    }
    if ends_in_a_number(host) {
        return Some(Host::At(host.parse::<Ipv4Addr>().ok()?.into()));
    }
    Some(Host::Named)
}

fn ends_in_a_number(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host);
    let last = host.rsplit('.').next().unwrap_or_default();
    let hex = last.strip_prefix("0x").or_else(|| last.strip_prefix("0X"));
    match hex {
        Some(hex) => hex.bytes().all(|byte| byte.is_ascii_hexdigit()),
        None => !last.is_empty() && last.bytes().all(|byte| byte.is_ascii_digit()),
    }
}

fn port_of(port: &str) -> Option<u16> {
    let is_a_number = port.bytes().all(|byte| byte.is_ascii_digit());
    let port = is_a_number.then(|| port.parse().ok()).flatten();
    port.filter(|port| *port != 0)
}

fn server(address: &str) -> Option<Server<'_>> {
    let (scheme, usual) = SCHEMES
        .into_iter()
        .find(|(scheme, _)| address.starts_with(scheme))?;
    let rest = &address[scheme.len()..];
    let server = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
    let (host, port) = match server.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, Some(port_of(port)?)),
        _ => (server, None),
    };
    Some(Server {
        scheme,
        host,
        is: read(host)?,
        port: port.filter(|port| *port != usual),
    })
}

/// The server of an address, like `https://api.example.com:8443`. None where the address names a user,
/// no host, a port that is no number, or another scheme.
pub fn origin(address: &str) -> Option<String> {
    let server = server(address)?;
    let host = server.host.to_ascii_lowercase();
    let port = server.port;
    let port = port.map_or_else(String::new, |port| format!(":{port}"));
    Some(format!("{}{host}{port}", server.scheme))
}

/// Whether an address is of a server outside the computer that calls it. One inside is reached by its
/// loopback IP address alone, as core opens it (`loopback`), and is that computer's owner's to say.
pub fn is_outside(address: &str) -> bool {
    server(address).is_some_and(|server| match server.is {
        Host::Named => true,
        Host::At(ip) => !ip.to_canonical().is_loopback(),
    })
}

pub fn same_server(one: &str, other: &str) -> bool {
    let server = origin(one);
    server.is_some() && server == origin(other)
}

/// The address of a path under an account's base, or from the root of its server.
pub fn under(base: &str, path: &str) -> Result<String, String> {
    joined(base, base.trim_end_matches('/'), path)
}

pub fn at_the_root(base: &str, path: &str) -> Result<String, String> {
    let server = origin(base).unwrap_or_default();
    joined(base, &server, path)
}

fn joined(base: &str, start: &str, path: &str) -> Result<String, String> {
    let whole = format!("{start}{path}");
    let is_a_path = path.starts_with('/') && path.bytes().all(|byte| byte.is_ascii_graphic());
    match is_a_path && !steps_elsewhere(path) && same_server(base, &whole) {
        true => Ok(whole),
        false => Err(format!("{path} is no path on {base}, so nothing was sent")),
    }
}

/// Whether a path holds a step such as `..`, which whoever makes the call would follow out of where the
/// path says it is, however the step is written.
fn steps_elsewhere(path: &str) -> bool {
    let path = path.split(['?', '#']).next().unwrap_or_default();
    path.split(['/', '\\']).any(|part| {
        let part = part.to_ascii_lowercase().replace("%2e", ".");
        matches!(part.as_str(), "." | "..")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Grant, HOLDS_A_KEY, Kind, needs};

    #[test]
    fn a_server_is_told_whatever_stands_after_it() {
        let server = |address: &str| origin(address).unwrap();
        assert_eq!(
            server("https://API.example.com/v1/"),
            "https://api.example.com"
        );
        assert_eq!(
            server("https://api.example.com:443"),
            "https://api.example.com"
        );
        assert_eq!(server("http://127.0.0.1:9009?a=b"), "http://127.0.0.1:9009");
        assert_eq!(server("http://[::1]:8080/v1"), "http://[::1]:8080");
        assert_eq!(server("http://[::1]/v1"), "http://[::1]");
        assert!(!same_server(
            "https://api.example.com",
            "http://api.example.com"
        ));
        assert!(!same_server(
            "http://127.0.0.1:9009",
            "http://127.0.0.1:9010"
        ));
        for none in [
            "api.example.com",
            "ftp://api.example.com",
            "https://",
            "https://api.example.com@evil.example/x",
            "https://user:secret@api.example.com",
            "https://api.example.com:port",
            "https://api.example.com:0",
            "https://api.example.com:+443",
            "https://api.example .com",
            "http://[::1%25lo]:8080",
        ] {
            assert_eq!(origin(none), None, "{none}");
        }
    }

    #[test]
    fn an_account_needs_the_way_to_its_server_and_a_place_for_what_it_holds() {
        let (outside, inside) = ("https://api.example.com", "http://127.0.0.1:9009");
        for kind in [Kind::Key, Kind::Grant] {
            assert_eq!(needs(outside, kind), HOLDS_A_KEY);
            assert_eq!(needs(inside, kind), [Grant::Loopback, Grant::Secrets]);
        }
        assert_eq!(needs(outside, Kind::None), [Grant::Http]);
        assert_eq!(needs(inside, Kind::None), [Grant::Loopback]);
    }

    #[test]
    fn a_server_inside_a_computer_is_told_however_its_address_is_written() {
        for outside in [
            "https://api.example.com/v1",
            "http://127.0.0.1.example.com",
            "https://203.0.113.7:8443",
            "https://[2001:db8::7]/v1",
        ] {
            assert!(is_outside(outside), "{outside}");
        }
        for inside in [
            "http://127.0.0.1:9009",
            "http://127.8.8.8/v1",
            "http://[::1]:8080",
            "http://[::ffff:7f00:1]:8080",
            "http://[::ffff:127.0.0.1]:8080",
        ] {
            assert!(origin(inside).is_some() && !is_outside(inside), "{inside}");
        }
        for otherwise in [
            "http://127.1:9009",
            "http://127.0.0.1.:9009",
            "http://2130706433",
            "http://0x7f000001",
            "http://0177.0.0.1",
            "http://user@127.0.0.1",
        ] {
            assert_eq!(origin(otherwise), None, "{otherwise}");
            assert!(!is_outside(otherwise), "{otherwise}");
        }
    }

    #[test]
    fn no_path_takes_a_call_to_another_server() {
        let base = "https://api.example.com/v1/";
        assert_eq!(
            under(base, "/messages?beta=true").unwrap(),
            "https://api.example.com/v1/messages?beta=true"
        );
        assert_eq!(
            at_the_root("https://chat.example/backend/codex", "/backend/usage").unwrap(),
            "https://chat.example/backend/usage"
        );
        for path in [
            "",
            "@evil.example/x",
            ".evil.example/x",
            ":8443/x",
            "https://evil.example/x",
            "/a b",
            "/a\r\nhost: evil.example",
        ] {
            assert!(under(base, path).is_err(), "{path}");
            assert!(
                at_the_root("https://api.example.com", path).is_err(),
                "{path}"
            );
        }
    }

    #[test]
    fn no_path_steps_out_of_the_one_it_says() {
        let base = "https://api.example.com/v1";
        for path in [
            "/models/../files/x",
            "/models/..",
            "/models/./x",
            "/models/..?a=b",
            "/models/..#a",
            "/models/%2e%2E/files",
            "/models/.%2e/files",
            "/models/..\\files",
        ] {
            assert!(under(base, path).is_err(), "{path}");
            assert!(at_the_root(base, path).is_err(), "{path}");
        }
        for path in [
            "/models/gemini-3.5-pro",
            "/models/..x",
            "/models?next=../x",
            "/models/a...b",
        ] {
            assert!(under(base, path).is_ok(), "{path}");
        }
    }
}
