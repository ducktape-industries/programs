//! The protocol version a program's code runs since. Each host op the code can ask, and an upgrade it
//! does anything in, leaves the version it began at in the module's data, where the linker keeps it
//! only while the code that asks is kept; pack writes the newest as [`SECTION`] where some lack it.
use abi::began::{LATER, began};
use abi::{CryptoOp, HostOp};

pub const SECTION: &str = "ducktape.since";

const MARK: [u8; 16] = *b"9f3c1a7e5b2d4806";
const VERSION_HEX: usize = 16;
const MARKED: usize = MARK.len() + VERSION_HEX;

const _: () = {
    let mut index = 0;
    while index < LATER.len() {
        let kind = LATER[index].kind;
        assert!(
            asked_by_code(kind) || met_at_run_time(kind),
            "a later tag is of a kind `since` neither marks nor rules a run-time value"
        );
        index += 1;
    }
};

const fn asked_by_code(kind: &str) -> bool {
    matches!(kind.as_bytes(), b"HostOp" | b"CryptoOp")
}

const fn met_at_run_time(kind: &str) -> bool {
    let signed_with = matches!(kind.as_bytes(), b"Scheme");
    let sent_by_a_node = matches!(
        kind.as_bytes(),
        b"carrier::Act"
            | b"halo::Act"
            | b"valset::Act"
            | b"sessions::Act"
            | b"programs::Act"
            | b"reads::Op"
            | b"Capability"
    );
    let read_as_a_word_this_build_lacks = matches!(kind.as_bytes(), b"Capability");
    signed_with || sent_by_a_node || read_as_a_word_this_build_lacks
}

pub(crate) struct Ask(HostOp);

impl Ask {
    pub(crate) fn since<const BEGAN: u64>(op: HostOp) -> Ask {
        debug_assert_eq!(began_of(&op), BEGAN, "{op:?}");
        leave::<BEGAN>();
        Ask(op)
    }

    pub(crate) fn op(self) -> HostOp {
        self.0
    }
}

fn began_of(op: &HostOp) -> u64 {
    let op_tag = abi::encode(op)[0];
    let asks = began("HostOp", op_tag);
    match op {
        HostOp::Crypto(crypto) => asks.max(crypto_began(crypto)),
        _ => asks,
    }
}

fn crypto_began(op: &CryptoOp) -> u64 {
    began("CryptoOp", abi::encode(op)[0])
}

pub(crate) const fn newest(one: u64, other: u64) -> u64 {
    if one > other { one } else { other }
}

macro_rules! ask {
    (HostOp::Crypto(CryptoOp::$name:ident $($rest:tt)*)) => {
        $crate::since::Ask::since::<{
            $crate::since::newest(
                abi::began::began_named("HostOp", "Crypto"),
                abi::began::began_named("CryptoOp", stringify!($name)),
            )
        }>(HostOp::Crypto(CryptoOp::$name $($rest)*))
    };
    (HostOp::$name:ident $($rest:tt)*) => {
        $crate::since::Ask::since::<{ abi::began::began_named("HostOp", stringify!($name)) }>(
            HostOp::$name $($rest)*
        )
    };
}
pub(crate) use ask;

struct Mark<const VERSION: u64>;

impl<const VERSION: u64> Mark<VERSION> {
    const BYTES: [u8; MARKED] = marked(VERSION);
}

pub const fn marked(version: u64) -> [u8; MARKED] {
    let mut bytes = [0; MARKED];
    let mut index = 0;
    while index < MARK.len() {
        bytes[index] = MARK[index];
        index += 1;
    }
    let mut digit = 0;
    while digit < VERSION_HEX {
        let nibble = (version >> (4 * (VERSION_HEX - 1 - digit))) as usize & 0xf;
        bytes[MARK.len() + digit] = b"0123456789abcdef"[nibble];
        digit += 1;
    }
    bytes
}

pub(crate) fn leave<const VERSION: u64>() {
    let mark: &'static [u8; MARKED] = const { &Mark::<VERSION>::BYTES };
    core::hint::black_box(mark);
}

pub fn of(code: &[u8]) -> Option<u64> {
    code.windows(MARKED)
        .filter_map(|window| {
            let version = window.strip_prefix(&MARK)?;
            let digits = core::str::from_utf8(version).ok()?;
            u64::from_str_radix(digits, 16).ok()
        })
        .max()
}

#[cfg(test)]
mod tests {
    use abi::began::FIRST;

    use super::*;

    #[test]
    fn code_needs_the_newest_version_it_is_marked_with() {
        assert_eq!(of(b"no mark"), None);
        assert_eq!(of(&marked(FIRST)), Some(FIRST));
        let code = [
            &b"data"[..],
            &marked(4),
            b"more",
            &Mark::<12>::BYTES,
            &marked(7)[..MARKED - 1],
        ]
        .concat();
        assert_eq!(of(&code), Some(12));
    }

    #[test]
    fn every_ask_the_sdk_makes_names_the_version_its_op_began_at() {
        let get = ask!(HostOp::Get(vec![1]));
        assert_eq!(began_of(&get.op()), FIRST);
        let hash = ask!(HostOp::Crypto(CryptoOp::Sha256(vec![1])));
        assert_eq!(began_of(&hash.op()), FIRST);
    }

    #[test]
    #[should_panic(expected = "Get")]
    fn an_ask_that_names_another_version_is_refused_by_the_first_test_that_makes_it() {
        Ask::since::<{ FIRST + 1 }>(HostOp::Get(vec![1]));
    }
}
