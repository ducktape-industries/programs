//! Where a call of an account goes: always to the account's own server, whoever wrote the rest of the address, since
//! the account's key goes with it. An address may leave blank what is each customer's own, a name in braces,
//! `https://{resource}.example.com/v1`, which letters, digits and hyphens fill, so that it leads to no other server.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

const SCHEMES: [(&str, u16); 2] = [("https://", 443), ("http://", 80)];

enum Host {
    Named,
    At(IpAddr),
}

struct Server<'a> {
    scheme: &'static str,
    host: &'a str,
    is: Host,
    port: u16,
    usual: u16,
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
        port: port.unwrap_or(usual),
        usual,
    })
}

/// The server of an address, like `https://api.example.com:8443`. None where the address names a user,
/// no host, a port that is no number, or another scheme.
pub fn origin(address: &str) -> Option<String> {
    let server = server(address)?;
    let host = server.host.to_ascii_lowercase();
    let port = match server.port == server.usual {
        true => String::new(),
        false => format!(":{}", server.port),
    };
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

/// The server inside a computer that an address is of, as that computer's owner names it to halo.
pub fn inside(address: &str) -> Option<String> {
    let server = server(address)?;
    let Host::At(ip) = server.is else {
        return None;
    };
    let ip = ip.to_canonical();
    ip.is_loopback()
        .then(|| SocketAddr::new(ip, server.port).to_string())
}

pub fn same_server(one: &str, other: &str) -> bool {
    let server = origin(one);
    server.is_some() && server == origin(other)
}

fn fills(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-'
}

/// An address with each of its blanks filled by what `with` holds under its name.
pub fn filled(address: &str, with: &[(String, String)]) -> Result<String, String> {
    let mut parts = address.split('{');
    let mut whole = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (blank, rest) = part.split_once('}').unwrap_or((part, ""));
        let given = with.iter().find(|(name, _)| name == blank);
        let given = given.map_or("", |(_, given)| given.trim());
        let leads_nowhere_else = !given.is_empty() && given.bytes().all(fills);
        if !leads_nowhere_else {
            return Err(format!(
                "{address} takes letters, digits and hyphens for {blank}, not \"{given}\""
            ));
        }
        whole.push_str(given);
        whole.push_str(rest);
    }
    Ok(whole)
}

/// Whether an address is on the server that `named` says, whatever fills its blanks.
pub fn is_served_by(named: &str, address: &str) -> bool {
    if same_server(named, address) {
        return true;
    }
    let (server, _) = parted(named);
    origin(address).is_some_and(|said| fits(&server.to_ascii_lowercase(), &said))
}

/// Whether an address is the very one that `named` says, whatever fills its blanks. Two providers may
/// share a server and differ by the path alone.
pub fn is_at(named: &str, address: &str) -> bool {
    let ((_, named_path), (_, path)) = (parted(named), parted(address));
    let same_path = fits(named_path.trim_end_matches('/'), path.trim_end_matches('/'));
    same_path && is_served_by(named, address)
}

/// An address in two: its server, blanks and all, and the path after it.
fn parted(address: &str) -> (&str, &str) {
    let host = address.find("://").map_or(0, |at| at + "://".len());
    let path = address[host..].find('/').map(|at| host + at);
    address.split_at(path.unwrap_or(address.len()))
}

fn fits(named: &str, said: &str) -> bool {
    let Some((before, rest)) = named.split_once('{') else {
        return named == said;
    };
    let (Some((_, after)), Some(said)) = (rest.split_once('}'), said.strip_prefix(before)) else {
        return false;
    };
    let filled = said.bytes().take_while(|byte| fills(*byte)).count();
    filled > 0 && fits(after, &said[filled..])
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
    use crate::{Grant, HOLDS_A_KEY, Kind, takes};
    use abi::open::Open;
    use halo_queue::given::shows_whole;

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

    const LEFT: &str = "https://{resource}.api.example.com/v1/{account}/ai";

    fn with(resource: &str, account: &str) -> Vec<(String, String)> {
        vec![
            ("resource".to_owned(), resource.to_owned()),
            ("account".to_owned(), account.to_owned()),
        ]
    }

    #[test]
    fn a_blank_is_filled_with_what_leads_to_no_other_server() {
        let base = filled(LEFT, &with(" contoso-east ", "023e")).unwrap();
        assert_eq!(base, "https://contoso-east.api.example.com/v1/023e/ai");
        assert_eq!(
            filled("https://a.example", &[]).unwrap(),
            "https://a.example"
        );
        for other in [
            "",
            "evil.example/",
            "a.b",
            "a:1",
            "a@b",
            "a?b",
            "{account}",
            "한글",
        ] {
            assert!(filled(LEFT, &with(other, "023e")).is_err(), "{other}");
            assert!(filled(LEFT, &with("contoso", other)).is_err(), "{other}");
        }
        assert!(filled(LEFT, &with("contoso", "023e")[..1]).is_err());
    }

    #[test]
    fn an_address_is_told_from_the_ones_no_blank_makes() {
        for its_own in [
            "https://contoso-east.api.example.com/v1/023e/ai",
            "https://CONTOSO.api.example.com",
            "https://contoso.api.example.com:443/v2",
        ] {
            assert!(is_served_by(LEFT, its_own), "{its_own}");
        }
        for other in [
            "https://api.example.com/v1",
            "https://.api.example.com/v1",
            "https://a.b.api.example.com/v1",
            "https://contoso.api.example.com.evil.example/v1",
            "https://evil.example/contoso.api.example.com",
            "http://contoso.api.example.com/v1",
            "https://contoso.api.example.com:8443/v1",
        ] {
            assert!(!is_served_by(LEFT, other), "{other}");
        }
        let in_the_path = "https://api.example.com/accounts/{account}/ai";
        assert!(is_served_by(
            in_the_path,
            "https://api.example.com/accounts/023e/ai"
        ));
        assert!(!is_served_by(
            in_the_path,
            "https://evil.example/accounts/023e/ai"
        ));
        assert_eq!(origin(LEFT), None);
    }

    #[test]
    fn two_addresses_on_one_server_are_told_apart_by_their_paths() {
        let (whole, part) = (
            "https://api.example.com/ai",
            "https://api.example.com/ai/go",
        );
        for (named, address) in [
            (whole, whole),
            (part, part),
            (part, "https://API.example.com:443/ai/go/"),
            ("https://api.example.com", "https://api.example.com/"),
            (LEFT, "https://contoso.api.example.com/v1/023e/ai"),
        ] {
            assert!(is_at(named, address), "{named} {address}");
        }
        for (named, address) in [
            (whole, part),
            (part, whole),
            (whole, "https://api.example.com"),
            (whole, "https://evil.example/ai"),
            (LEFT, "https://contoso.api.example.com/v1/023e/other"),
            (LEFT, "https://contoso.api.example.com/v1//ai"),
        ] {
            assert!(!is_at(named, address), "{named} {address}");
        }
    }

    #[test]
    fn an_account_needs_the_way_to_its_server_and_a_place_for_what_it_holds() {
        let (outside, inside) = ("https://api.example.com", "http://127.0.0.1:9009");
        for kind in [Kind::Key, Kind::Grant] {
            assert_eq!(takes(outside, kind).powers, HOLDS_A_KEY);
            let powers = [Grant::Loopback, Grant::Secrets];
            assert_eq!(takes(inside, kind).powers, powers);
        }
        assert_eq!(takes(outside, Kind::None).powers, [Grant::Http]);
        assert_eq!(takes(inside, Kind::None).powers, [Grant::Loopback]);
    }

    #[test]
    fn a_server_inside_a_computer_is_named_as_its_owner_names_it() {
        for (address, named) in [
            ("http://127.0.0.1:9009/v1", "127.0.0.1:9009"),
            ("http://127.8.8.8", "127.8.8.8:80"),
            ("https://127.0.0.1/v1", "127.0.0.1:443"),
            ("http://[::1]:8080", "[::1]:8080"),
            ("http://[::ffff:127.0.0.1]:8080", "127.0.0.1:8080"),
        ] {
            assert_eq!(inside(address).as_deref(), Some(named), "{address}");
            let calls = takes(address, Kind::None);
            shows_whole(&calls).unwrap();
            assert!(calls.calls(named.parse().unwrap()), "{address}");
        }
        for outside in [
            "https://api.example.com/v1",
            "https://203.0.113.7:8443",
            "http://localhost:9009",
        ] {
            assert_eq!(inside(outside), None, "{outside}");
        }
        assert_eq!(
            takes("https://api.example.com", Kind::Key).servers,
            Open::default()
        );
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
            assert!(super::inside(inside).is_some(), "{inside}");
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
