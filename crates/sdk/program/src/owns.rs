//! What a program keeps for owners of their own: a line for each table whose rows ownership guards, carried by the
//! program's code as the [`SECTION`] section. Whoever shows what a policy governs, or offers a default for what comes,
//! reads there which kinds this network's programs keep and what a person calls them.
use crate::{Error, Program, invalid};

pub const SECTION: &str = "ducktape.owns";

const FIELD: u8 = b'\t';
const LINE: u8 = b'\n';

/// One table of owned rows, as the program's code states it (`store::Map::owned`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Owns {
    /// The name a default is set for and a record is kept under.
    pub kind: &'static str,
    /// What the key of every such row begins with.
    pub table: &'static str,
    /// What a person calls many of them, by the language's tag, English first.
    pub called: &'static [(&'static str, &'static str)],
}

/// [`Owns`] as read out of a program's code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stated {
    pub kind: String,
    pub table: String,
    pub called: Vec<(String, String)>,
}

pub fn read(section: &[u8]) -> Result<Vec<Stated>, Error> {
    let unread = || {
        invalid(format!(
            "the {SECTION} section names no owned table on a line"
        ))
    };
    let mut stated = Vec::new();
    for line in str::from_utf8(section).map_err(|_| unread())?.lines() {
        let mut fields = line.split(char::from(FIELD)).map(str::to_owned);
        let mut next = || fields.next();
        let (kind, table) = next().zip(next()).ok_or_else(unread)?;
        let mut called = Vec::new();
        while let Some(language) = next() {
            called.push((language, next().ok_or_else(unread)?));
        }
        stated.push(Stated {
            kind,
            table,
            called,
        });
    }
    Ok(stated)
}

pub const fn length(owns: &[Owns]) -> usize {
    let (mut length, mut row) = (0, 0);
    while row < owns.len() {
        let Owns {
            kind,
            table,
            called,
        } = owns[row];
        length += kind.len() + table.len() + 2;
        let mut word = 0;
        while word < called.len() {
            length += called[word].0.len() + called[word].1.len() + 2;
            word += 1;
        }
        row += 1;
    }
    length
}

const fn put<const N: usize>(bytes: &mut [u8; N], from: usize, field: &str) -> usize {
    let (field, mut at) = (field.as_bytes(), 0);
    while at < field.len() {
        assert!(field[at] >= b' ', "no field of a line holds what ends one");
        bytes[from + at] = field[at];
        at += 1;
    }
    bytes[from + at] = FIELD;
    from + at + 1
}

pub const fn section<P: Program, const N: usize>() -> [u8; N] {
    let owns = P::OWNS;
    let (mut bytes, mut at, mut row) = ([0; N], 0, 0);
    while row < owns.len() {
        at = put(&mut bytes, at, owns[row].kind);
        at = put(&mut bytes, at, owns[row].table);
        let mut word = 0;
        while word < owns[row].called.len() {
            at = put(&mut bytes, at, owns[row].called[word].0);
            at = put(&mut bytes, at, owns[row].called[word].1);
            word += 1;
        }
        bytes[at - 1] = LINE;
        row += 1;
    }
    bytes
}

/// A program that claims a row of a kind its code states nowhere fails its test here, since no screen could name that row.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn hold<P: Program>(frame: &crate::ctx::Frame) {
    let name = P::NAME;
    for kind in frame.claimed() {
        let is_stated = P::OWNS.iter().any(|owns| owns.kind == kind);
        assert!(
            is_stated,
            "{name} claims a row as {kind}, which its OWNS leaves out"
        );
    }
}

#[macro_export]
macro_rules! export_owns {
    ($program:ty) => {
        #[cfg(target_arch = "wasm32")]
        const _: () = {
            const LEN: usize = $crate::owns::length(<$program as $crate::Program>::OWNS);
            #[unsafe(link_section = "ducktape.owns")]
            #[used]
            static OWNS: [u8; LEN] = $crate::owns::section::<$program, LEN>();
        };
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MockHost, QueryCtx};

    struct Shop;

    impl Program for Shop {
        const NAME: &'static str = "garage/shop";
        type Op = ();
        type Query = ();
        type Reply = ();

        const OWNS: &'static [Owns] = &[
            Owns {
                kind: "shop.order",
                table: "order/",
                called: &[("en", "Orders"), ("ko", "주문")],
            },
            Owns {
                kind: "shop.shelf",
                table: "shelf",
                called: &[],
            },
        ];

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    #[test]
    fn a_section_reads_back_as_it_was_stated() {
        const LEN: usize = length(Shop::OWNS);
        let section = section::<Shop, LEN>();
        let text = "shop.order\torder/\ten\tOrders\tko\t주문\nshop.shelf\tshelf\n";
        assert_eq!(str::from_utf8(&section).unwrap(), text);
        let [orders, shelf] = read(&section).unwrap().try_into().unwrap();
        assert_eq!(
            (orders.kind.as_str(), orders.table.as_str()),
            ("shop.order", "order/")
        );
        let called = [("en", "Orders"), ("ko", "주문")];
        assert_eq!(
            orders.called,
            called.map(|(tag, words)| (tag.to_owned(), words.to_owned()))
        );
        assert_eq!((shelf.table.as_str(), shelf.called.len()), ("shelf", 0));
        assert_eq!(read(b"").unwrap(), []);
        assert!(read(b"shop.order\n").is_err());
        assert!(read(b"shop.order\torder/\ten\n").is_err());
    }

    fn claims(kind: &str) {
        let ctx = MockHost::default().exec(MockHost::env(Shop::NAME));
        ctx.set_with(b"order/1".to_vec(), b"tyres".to_vec(), Some(kind));
        hold::<Shop>(ctx.frame());
    }

    #[test]
    fn a_row_is_claimed_as_a_kind_the_code_states() {
        claims("shop.order");
    }

    #[test]
    #[should_panic(expected = "garage/shop claims a row as shop.till, which its OWNS leaves out")]
    fn a_kind_the_code_leaves_out_fails_the_test_that_claims_it() {
        claims("shop.till");
    }
}
