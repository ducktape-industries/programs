use crate::*;
use serde::{Deserialize, Serialize};

pub(crate) mod bin;
mod filled;
mod read;
mod variants;
mod write;
pub(crate) use write::SPARSE;

mod budget {
    use std::cell::RefCell;

    use super::MAX_DEPTH;

    thread_local! {
        static OPEN: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
        static FAILED: RefCell<Option<Vec<u32>>> = const { RefCell::new(None) };
    }

    pub(super) struct Node(());

    impl Node {
        pub(super) fn enter() -> Result<Self, &'static str> {
            OPEN.with_borrow_mut(|open| {
                if open.len() > MAX_DEPTH {
                    return Err("a tree deeper than the host renders");
                }
                match open.last_mut() {
                    Some(opened) => *opened += 1,
                    None => FAILED.set(None),
                }
                open.push(0);
                Ok(Self(()))
            })
        }

        pub(super) fn failed<E: serde::de::Error>(&self, error: E) -> E {
            let outermost = OPEN.with_borrow(|open| {
                FAILED.with_borrow_mut(|failed| {
                    if failed.is_none() {
                        let path = open[..open.len() - 1].iter().map(|opened| opened - 1);
                        *failed = Some(path.collect());
                    }
                });
                open.len() == 1
            });
            match outermost {
                true => E::custom(format_args!(
                    "node at {:?}: {error}",
                    FAILED.take().unwrap_or_default()
                )),
                false => error,
            }
        }
    }

    impl Drop for Node {
        fn drop(&mut self) {
            OPEN.with_borrow_mut(|open| open.pop());
        }
    }
}

impl Serialize for Node {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        variants::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let node = budget::Node::enter().map_err(serde::de::Error::custom)?;
        Node::deserialize(deserializer).or_else(|error| match fell(&error) {
            Some(what) => Ok(Node::Unknown { what }),
            None => Err(node.failed(error)),
        })
    }
}

pub(crate) fn bounded_vec<'de, D, T>(
    deserializer: D,
    limit: usize,
    message: &'static str,
) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Values<T>(usize, &'static str, std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Values<T> {
        type Value = Vec<T>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str(self.1)
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            if seq.size_hint().is_some_and(|len| len > self.0) {
                return Err(serde::de::Error::custom(self.1));
            }
            let mut values = Vec::new();
            while let Some(value) = seq.next_element()? {
                if values.len() == self.0 {
                    return Err(serde::de::Error::custom(self.1));
                }
                values.push(value);
            }
            Ok(values)
        }
    }
    deserializer.deserialize_seq(Values(limit, message, std::marker::PhantomData))
}

/// The bytes a wire value crosses as: see [`write`] for the encoding.
pub fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    let mut bytes = Vec::new();
    value
        .serialize(write::Writer::new(&mut bytes))
        .expect("wire types are plain data");
    bytes
}

/// The bytes of a value whose serde is not the wire's own: a view's state,
/// whatever it derives or writes by hand. It is written with its field
/// names, so the build that reads it back may have added a field, and a
/// `Serialize` that refuses (a custom error) is an answer, not a panic
/// inside the view.
pub fn try_encode<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    value
        .serialize(&mut rmp_serde::Serializer::new(&mut bytes).with_struct_map())
        .map_err(|error| error.to_string())?;
    Ok(bytes)
}

macro_rules! sparse {
    ($type:ident) => {
        impl serde::Serialize for $type {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                struct Fields<'a>(&'a $type);
                impl serde::Serialize for Fields<'_> {
                    fn serialize<S: serde::Serializer>(
                        &self,
                        serializer: S,
                    ) -> Result<S::Ok, S::Error> {
                        $type::serialize(self.0, serializer)
                    }
                }
                serializer.serialize_newtype_struct($crate::codec::SPARSE, &Fields(self))
            }
        }
        impl<'de> serde::Deserialize<'de> for $type {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                $type::deserialize(deserializer)
            }
        }
    };
}
pub(crate) use sparse;

// Reads what `encode` wrote, from this build or a later one (the growing
// below). The reader works over the slice itself: a string or a `bin` is lent
// from `bytes` and copied once, into the value that keeps it.
//
// GROWING. The two sides of the wire are built at different times, so a later
// build of this crate only appends: a field at its struct's end, with
// `#[serde(default)]`; a variant at its enum's end. Nothing leaves from between:
// a field or a variant crosses as its place in the declaration, whatever borsh
// discriminant it has, so one nobody uses any more stays declared where it is.
// A method can go whole, its name kept in [`methods::GONE`], or in
// [`methods::former`] where another does its work. This reader is what
// lets a build grow: it steps over the fields past the ones it knows, fills one it was not
// sent with its default, and where it meets a variant it does not know, loses
// as little as the types allow:
//
// - a field with a default reads as its default;
// - an element of a list read by [`kinds`] is left out of it;
// - a value that cannot be without what was not known is not known itself, so
//   the two rules above are asked again of what holds it.
//
// [`Node`] and [`Event`] end that walk: each stands in `Unknown` for the value
// and says what was not known. A subscription's item that is not known whole is
// passed over ([`decode_item`]), and a reply that is not is an error. A list
// whose places mean something (one answer per question, in order) holds a
// variant only inside an `Option` with a default, never through `kinds`.
//
// A request is the other way round ([`decode_asked`]): what a view asks for
// and this host does not know is refused, never left out, so nothing runs as
// less than was asked. A field added to a request may therefore only refine
// it: a host built before reads past it.
pub fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, String> {
    read_whole(read::Reader::new(bytes)).map_err(|error| error.to_string())
}

/// What [`try_encode`] wrote, read by a build that may have added fields since: a field the bytes
/// lack is read from `defaults`, which that build wrote of its own default.
pub fn decode_filling<'a, T: Deserialize<'a>>(
    bytes: &'a [u8],
    defaults: &'a [u8],
) -> Result<T, String> {
    let mut from = read::Reader::new(bytes);
    let filled = filled::Filled {
        from: &mut from,
        defaults: &mut read::Reader::new(defaults),
    };
    let value = T::deserialize(filled).map_err(|error| error.to_string())?;
    match from.rest() {
        0 => Ok(value),
        _ => Err("trailing MessagePack bytes".into()),
    }
}

pub fn decode_item<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<Option<T>, String> {
    match read_whole(read::Reader::new(bytes)) {
        Err(error) if error.is_unknown() => Ok(None),
        read => read.map(Some).map_err(|error| error.to_string()),
    }
}

pub fn decode_asked<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, String> {
    read_whole(read::Reader::refusing_unknown(bytes)).map_err(|error| error.to_string())
}

fn read_whole<'a, T: Deserialize<'a>>(mut reader: read::Reader<'a>) -> Result<T, read::Error> {
    let value = T::deserialize(&mut reader)?;
    match reader.rest() {
        0 => Ok(value),
        _ => Err(serde::de::Error::custom("trailing MessagePack bytes")),
    }
}

pub(crate) fn kinds<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Known<T>(Option<T>);
    struct Value<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Value<T> {
        type Value = T;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("an element")
        }
        fn visit_newtype_struct<D: serde::Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<T, D::Error> {
            T::deserialize(deserializer)
        }
    }
    impl<'de, T: Deserialize<'de>> Deserialize<'de> for Known<T> {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let value = Value(std::marker::PhantomData);
            match deserializer.deserialize_newtype_struct(KNOWN, value) {
                Err(error) if fell(&error).is_some() => Ok(Self(None)),
                read => read.map(|value| Self(Some(value))),
            }
        }
    }
    let read = Vec::<Known<T>>::deserialize(deserializer)?;
    Ok(read.into_iter().filter_map(|known| known.0).collect())
}

pub(crate) const FALLBACKS: [&str; 2] = ["Node", "Event"];
pub(crate) const FELL: &str = "$view_wire::fell: ";
pub(crate) const KNOWN: &str = "$view_wire::known";

pub(crate) fn fell(error: &impl std::fmt::Display) -> Option<String> {
    error.to_string().strip_prefix(FELL).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    struct Refusing;

    impl serde::Serialize for Refusing {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("not while a transfer is open"))
        }
    }

    #[test]
    fn a_views_own_serde_answers_instead_of_panicking() {
        assert_eq!(
            super::try_encode(&Refusing).unwrap_err(),
            "not while a transfer is open"
        );
        assert_eq!(super::try_encode(&7u8).unwrap(), super::encode(&7u8));
    }

    #[test]
    fn a_struct_is_its_fields_and_a_variant_is_its_index() {
        #[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
        enum Kind {
            Plain,
            Pair { left: u8, right: Option<bool> },
            One(String),
        }
        let pair = Kind::Pair {
            left: 7,
            right: None,
        };
        assert_eq!(super::encode(&pair), [0x81, 0x01, 0x92, 0x07, 0xc0]);
        assert_eq!(super::encode(&Kind::Plain), [0x00]);
        assert_eq!(
            super::encode(&Kind::One("a".into())),
            [0x81, 0x02, 0xa1, b'a']
        );
        for kind in [pair, Kind::Plain, Kind::One("a".into())] {
            assert_eq!(super::decode::<Kind>(&super::encode(&kind)).unwrap(), kind);
        }
    }

    #[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
    enum Shade {
        Light,
        Dark,
    }

    #[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
    struct Row {
        name: String,
        shade: Shade,
    }

    #[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
    struct Page {
        #[serde(deserialize_with = "super::kinds")]
        rows: Vec<Row>,
        #[serde(default)]
        shade: Option<Shade>,
        last: u8,
    }

    const LATER: u8 = 0x7f;

    fn row(name: &str, shade: Shade) -> Row {
        let name = name.into();
        Row { name, shade }
    }

    fn page() -> (Page, Vec<u8>, Vec<usize>) {
        let page = Page {
            rows: vec![row("a", Shade::Light), row("b", Shade::Dark)],
            shade: Some(Shade::Dark),
            last: 9,
        };
        let bytes = super::encode(&page);
        let row = |name, shade| [0x92, 0xa1, name, shade];
        let written = [&[0x93, 0x92][..], &row(b'a', 0), &row(b'b', 1), &[1, 9]].concat();
        assert_eq!(bytes, written);
        (page, bytes, vec![5, 9, 10])
    }

    #[test]
    fn a_variant_added_later_costs_the_element_or_the_field_it_is_in_and_no_more() {
        let (_, bytes, shades) = page();
        let read = |at: usize| {
            let mut later = bytes.clone();
            later[at] = LATER;
            super::decode::<Page>(&later).unwrap()
        };
        let [first, second, own] = shades[..] else {
            unreachable!()
        };
        assert_eq!(read(first).rows, [row("b", Shade::Dark)]);
        assert_eq!(read(second).rows, [row("a", Shade::Light)]);
        let without = read(own);
        assert_eq!((without.shade, without.last), (None, 9));
        assert_eq!(without.rows.len(), 2);
    }

    #[test]
    fn a_value_unknown_whole_is_no_item_and_no_reply_and_broken_bytes_are_neither() {
        let mut later = super::encode(&row("a", Shade::Light));
        *later.last_mut().unwrap() = LATER;
        assert_eq!(super::decode_item::<Row>(&later), Ok(None));
        assert!(super::decode::<Row>(&later).is_err());
        let known = super::encode(&row("a", Shade::Dark));
        let read = super::decode_item::<Row>(&known).unwrap();
        assert_eq!(read, Some(row("a", Shade::Dark)));
        assert!(super::decode_item::<Row>(&known[..known.len() - 1]).is_err());
    }

    #[test]
    fn a_request_holding_a_variant_added_later_is_refused_and_a_later_field_is_read_past() {
        let (page, bytes, shades) = page();
        for at in shades {
            let mut later = bytes.clone();
            later[at] = LATER;
            assert!(super::decode_asked::<Page>(&later).is_err());
        }
        let mut longer = bytes;
        longer[0] += 1;
        longer.extend([0x92, 1, 2]);
        assert_eq!(super::decode_asked::<Page>(&longer), Ok(page));
    }

    #[test]
    fn bytes_cross_as_a_bin_however_they_are_declared() {
        assert_eq!(super::encode(&vec![7u8, 200]), [0xc4, 2, 7, 200]);
        assert_eq!(super::encode(&[200u8; 2]), [0xc4, 2, 200, 200]);
        assert_eq!(super::encode(&Vec::<u8>::new()), [0x90]);
        assert_eq!(super::encode(&(200u8, "a")), [0x92, 0xcc, 200, 0xa1, b'a']);
        assert_eq!(super::encode(&vec![200u16]), [0x91, 0xcc, 200]);
        for len in [0usize, 1, 255, 256, 70_000] {
            let bytes: Vec<u8> = (0..len).map(|at| at as u8).collect();
            let list = vec![bytes.clone(), Vec::new()];
            assert_eq!(super::decode(&super::encode(&bytes)), Ok(bytes));
            assert_eq!(super::decode(&super::encode(&list)), Ok(list));
        }
        let digest = [9u8; 32];
        assert_eq!(super::decode(&super::encode(&digest)), Ok(digest));
        let mixed = (200u8, 3u8, String::from("a"));
        assert_eq!(super::decode(&super::encode(&mixed)), Ok(mixed));
        assert!(super::decode::<[u8; 31]>(&super::encode(&digest)).is_err());
    }

    #[test]
    fn a_decode_that_fails_inside_a_node_names_the_node() {
        use crate::{ContainerNode, Node, StyleId};
        let boxed = |children| {
            Node::Container(ContainerNode {
                id: None,
                style: StyleId(0),
                interactivity: Default::default(),
                children,
            })
        };
        let space = super::encode(&Node::Space)[0];
        let tree = boxed(vec![Node::Space, boxed(vec![Node::Space, Node::Space])]);
        let mut bytes = super::encode(&tree);
        let at = bytes
            .windows(3)
            .rposition(|bytes| bytes == [0x92, space, space])
            .expect("the inner container's children")
            + 2;
        bytes[at] = 0x7f;
        let Node::Container(ContainerNode { children, .. }) =
            super::decode::<Node>(&bytes).unwrap()
        else {
            panic!("the root reads")
        };
        assert!(
            matches!(children[1].children()[1], Node::Unknown { .. }),
            "{children:?}"
        );
        bytes[at] = 0xc1;
        let error = super::decode::<Node>(&bytes).unwrap_err();
        assert!(error.starts_with("node at [1, 1]: "), "{error}");
        bytes[at] = space;
        assert_eq!(super::decode::<Node>(&bytes), Ok(tree));
    }

    #[test]
    fn a_map_of_unknown_length_is_counted_as_it_is_written() {
        let features = gpui::FontFeatures(std::sync::Arc::new(vec![
            ("calt".into(), 1),
            ("liga".into(), 0),
        ]));
        let bytes = super::encode(&features);
        assert_eq!(bytes[..5], [0xdf, 0, 0, 0, 2]);
        assert_eq!(
            super::decode::<gpui::FontFeatures>(&bytes).unwrap(),
            features
        );

        struct Unsized;
        impl serde::Serialize for Unsized {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_seq((0..3u8).filter(|_| true))
            }
        }
        assert_eq!(super::encode(&Unsized), [0xdd, 0, 0, 0, 3, 0, 1, 2]);
    }

    #[test]
    #[should_panic(expected = "wire types are plain data")]
    fn a_struct_that_skips_a_field_must_be_sparse() {
        #[derive(serde::Serialize)]
        struct Skips {
            #[serde(skip_serializing_if = "Option::is_none")]
            first: Option<u8>,
            second: u8,
        }
        super::encode(&Skips {
            first: None,
            second: 1,
        });
    }
}
