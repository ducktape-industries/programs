//! What a reader built before the wire grew makes of it, over every method's declared shape: each
//! struct one field longer, and at each place a variant can stand, one this build does not know.
use std::collections::BTreeSet;

use borsh::BorshSchema;
use borsh::schema::{Declaration, Definition, Fields};
use view_wire::methods::{self, Field, Method, ProgramDescribe, Value};

use super::schema::Definitions;

const LATER: u8 = 0x7f;

const BEYOND_BORSH: &[(&str, &[u8])] = &[
    ("CatalogCode", &[0xa0]),
    ("Creatable", &[0xc0]),
    ("Field", &[0xa0]),
    ("FiledNotice", &[0xc0]),
    ("PartRead", &[0x00]),
    ("ReadPlace", &[0x93, 0x90, 0x90, 0x90]),
    ("Session", &[0x90]),
    ("Session", &[0xc0]),
    ("SlotRow", &[0xc0]),
    ("SlotRow", &[0x90]),
    ("SlotRow", &[0xc0]),
    ("SlotRow", &[0xa0]),
    ("SpotlightRow", &[0xa0]),
    ("WordsWanted", &[0x90]),
];

const ALWAYS_IN_FIRST_KINDS: &str = "Description.1/Field.1/Value";

fn header(short: u8, wide: u8, len: usize) -> Vec<u8> {
    match u8::try_from(len) {
        Ok(len) if len < 16 => vec![short | len],
        _ => [vec![wide], (len as u16).to_be_bytes().to_vec()].concat(),
    }
}

fn list(values: &[Vec<u8>]) -> Vec<u8> {
    [header(0x90, 0xdc, values.len()), values.concat()].concat()
}

struct Shapes<'a> {
    definitions: &'a Definitions,
    longer: bool,
}

struct Unknown {
    at: String,
    bytes: Vec<u8>,
    listed: bool,
}

enum Body<'a> {
    Fields(Vec<&'a Declaration>),
    Wrapped(&'a Declaration),
    Nothing,
}

impl<'a> Shapes<'a> {
    fn body(&self, of: &str) -> Option<Body<'a>> {
        let Definition::Struct { fields } = self.definitions.get(of)? else {
            return None;
        };
        Some(match fields {
            Fields::NamedFields(fields) => {
                Body::Fields(fields.iter().map(|(_, field)| field).collect())
            }
            Fields::UnnamedFields(fields) => match &fields[..] {
                [wrapped] => Body::Wrapped(wrapped),
                fields => Body::Fields(fields.iter().collect()),
            },
            Fields::Empty => Body::Nothing,
        })
    }

    fn fields(&self, of: &str, mut values: Vec<Vec<u8>>) -> Vec<u8> {
        if self.longer {
            let beyond = BEYOND_BORSH.iter().filter(|(name, _)| *name == of);
            values.extend(beyond.map(|(_, plain)| plain.to_vec()));
            values.push(vec![0xc3]);
        }
        list(&values)
    }

    fn variant(&self, index: usize, carried: &str, value: Vec<u8>) -> Vec<u8> {
        let carries_nothing = carried == "()" || matches!(self.body(carried), Some(Body::Nothing));
        match carries_nothing {
            true => vec![index as u8],
            false => [vec![0x81, index as u8], value].concat(),
        }
    }

    fn plain(&self, of: &str) -> Vec<u8> {
        match of {
            "()" => return vec![0xc0],
            "bool" => return vec![0xc2],
            "u128" => return [vec![0xc4, 16], vec![0; 16]].concat(),
            "f32" => return vec![0xca, 0, 0, 0, 0],
            "f64" => return vec![0xcb, 0, 0, 0, 0, 0, 0, 0, 0],
            "String" => return vec![0xa0],
            _ if of.starts_with("Option<") => return vec![0xc0],
            _ if of.contains("Map<") => return vec![0x80],
            _ => {}
        }
        match &self.definitions[of] {
            Definition::Primitive(_) => vec![0],
            Definition::Sequence {
                length_range,
                elements,
                ..
            } if elements == "u8" => {
                let least = *length_range.start() as usize;
                [vec![0xc4, least as u8], vec![0; least]].concat()
            }
            Definition::Sequence {
                length_range,
                elements,
                ..
            } => {
                let least: Vec<_> = (0..*length_range.start())
                    .map(|_| self.plain(elements))
                    .collect();
                list(&least)
            }
            Definition::Tuple { elements } => {
                let values: Vec<_> = elements.iter().map(|value| self.plain(value)).collect();
                list(&values)
            }
            Definition::Enum { variants, .. } => {
                let (_, _, carried) = &variants[0];
                self.variant(0, carried, self.plain(carried))
            }
            Definition::Struct { .. } => match self.body(of).expect("a struct has a body") {
                Body::Fields(fields) => {
                    self.fields(of, fields.iter().map(|value| self.plain(value)).collect())
                }
                Body::Wrapped(wrapped) => self.plain(wrapped),
                Body::Nothing => vec![0x90],
            },
        }
    }

    fn unknown(&self, of: &str, open: &mut Vec<Declaration>) -> Vec<Unknown> {
        let scalar = of == "String" || of.contains("Map<") || !self.definitions.contains_key(of);
        if scalar || open.iter().any(|opened| opened == of) {
            return Vec::new();
        }
        open.push(of.to_owned());
        let found = match &self.definitions[of] {
            Definition::Primitive(_) => Vec::new(),
            Definition::Sequence { elements, .. } => {
                let known = self.plain(elements);
                let mut found = self.unknown(elements, open);
                for unknown in &mut found {
                    let value = std::mem::take(&mut unknown.bytes);
                    unknown.bytes = list(&[known.clone(), value, known.clone()]);
                    unknown.listed = true;
                }
                found
            }
            Definition::Tuple { elements } => self.in_fields(of, &elements.iter().collect(), open),
            Definition::Enum { variants, .. } if of.starts_with("Option<") => {
                self.unknown(&variants[1].2, open)
            }
            Definition::Enum { variants, .. } => self.in_variants(of, variants, open),
            Definition::Struct { .. } => match self.body(of).expect("a struct has a body") {
                Body::Fields(fields) => self.in_fields(of, &fields, open),
                Body::Wrapped(wrapped) => self.unknown(wrapped, open),
                Body::Nothing => Vec::new(),
            },
        };
        open.pop();
        found
    }

    fn in_fields(
        &self,
        of: &str,
        fields: &Vec<&Declaration>,
        open: &mut Vec<Declaration>,
    ) -> Vec<Unknown> {
        let plain: Vec<Vec<u8>> = fields.iter().map(|field| self.plain(field)).collect();
        let mut found = Vec::new();
        for (at, field) in fields.iter().enumerate() {
            for unknown in self.unknown(field, open) {
                let mut values = plain.clone();
                values[at] = unknown.bytes;
                found.push(Unknown {
                    at: format!("{of}.{at}/{}", unknown.at),
                    bytes: self.fields(of, values),
                    listed: unknown.listed,
                });
            }
        }
        found
    }

    fn in_variants(
        &self,
        of: &str,
        variants: &[(i64, String, Declaration)],
        open: &mut Vec<Declaration>,
    ) -> Vec<Unknown> {
        let result = of.starts_with("Result<");
        let own = |bytes: Vec<u8>| Unknown {
            at: of.to_owned(),
            bytes,
            listed: false,
        };
        let mut found = match result {
            true => Vec::new(),
            false => vec![own(vec![LATER]), own(vec![0x81, LATER, 0x91, 0xc0])],
        };
        for (at, (_, name, carried)) in variants.iter().enumerate() {
            for unknown in self.unknown(carried, open) {
                found.push(Unknown {
                    at: format!("{of}::{name}/{}", unknown.at),
                    bytes: self.variant(at, carried, unknown.bytes),
                    listed: unknown.listed,
                });
            }
        }
        found
    }
}

#[derive(Default)]
struct Grown {
    met: usize,
    wrong: BTreeSet<String>,
}

fn definitions<T: BorshSchema>() -> Definitions {
    let mut definitions = Definitions::new();
    T::add_definitions_recursively(&mut definitions);
    definitions
}

impl Grown {
    fn longer<T: BorshSchema>(
        &mut self,
        body: &str,
        reads_as: impl Fn(&[u8]) -> Result<Vec<u8>, String>,
    ) {
        let definitions = definitions::<T>();
        let of = T::declaration();
        let written = |longer| {
            let definitions = &definitions;
            Shapes {
                definitions,
                longer,
            }
            .plain(&of)
        };
        let (known, longer) = (reads_as(&written(false)), reads_as(&written(true)));
        if known.is_err() || known != longer {
            self.wrong.insert(format!(
                "{body}: one field longer reads {longer:?}, not {known:?}"
            ));
        }
    }

    fn unknown<T: BorshSchema>(&mut self, mut each: impl FnMut(&mut Self, Unknown)) {
        let definitions = definitions::<T>();
        let shapes = Shapes {
            definitions: &definitions,
            longer: false,
        };
        for unknown in shapes.unknown(&T::declaration(), &mut Vec::new()) {
            self.met += 1;
            each(self, unknown);
        }
    }
}

impl methods::Listed for Grown {
    fn method<M: Method>(&mut self)
    where
        M::Request: BorshSchema,
        M::Reply: BorshSchema,
    {
        let request = |bytes: &[u8]| M::decode_request(bytes).map(|read| M::encode_request(&read));
        let reply = |bytes: &[u8]| M::decode_reply(bytes).map(|read| M::encode_reply(&read));
        self.longer::<M::Request>(&format!("{}'s request", M::KIND), request);
        self.longer::<M::Reply>(&format!("{}'s reply", M::KIND), reply);
        self.unknown::<M::Request>(|grown, unknown| {
            if request(&unknown.bytes).is_ok() {
                let taken = format!("{}'s request took {}", M::KIND, unknown.at);
                grown.wrong.insert(taken);
            }
        });
        self.unknown::<M::Reply>(|grown, unknown| {
            if unknown.at.contains(ALWAYS_IN_FIRST_KINDS) {
                return;
            }
            let read = M::decode_item(&unknown.bytes);
            let kept = matches!(read, Ok(Some(_)));
            let whole = matches!(read, Ok(None)) && !unknown.listed;
            if !kept && !whole {
                let lost = format!(
                    "{}'s reply lost to {}: {}",
                    M::KIND,
                    unknown.at,
                    unknown.listed
                );
                grown.wrong.insert(lost);
            }
        });
    }
}

#[test]
fn a_reader_built_before_reads_what_every_method_grew_by() {
    let mut grown = Grown::default();
    methods::each_listed(&mut grown);
    methods::former::each_listed(&mut grown);
    assert!(grown.met > 100, "{} places a variant stands", grown.met);
    assert!(grown.wrong.is_empty(), "{:#?}", grown.wrong);
}

#[test]
fn a_fact_of_a_kind_added_later_reads_as_its_value_in_the_first_kinds() {
    let text = |text: &str| [vec![0xa0 | text.len() as u8], text.as_bytes().to_vec()].concat();
    let value = [vec![0x81, 0x00], text("Friday")].concat();
    let unknown = vec![0x81, LATER, 0x91, 0xc0];
    let to_an_unknown = list(&[unknown.clone(), vec![0xc4, 1, 7]]);
    let an_op = [vec![0x81, 0x09], to_an_unknown].concat();
    let due = Field {
        label: "due".into(),
        value: Value::text("Friday"),
    };
    for later in [unknown, an_op] {
        let fact = list(&[text("due"), value.clone(), later]);
        let reply = list(&[text("Move a task"), list(&[fact])]);
        let told = ProgramDescribe::decode_reply(&reply).unwrap().unwrap();
        assert_eq!(told.fields, std::slice::from_ref(&due));
    }
}
