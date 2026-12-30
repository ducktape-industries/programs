//! What an op means to a person, as the program that runs it says: a standalone wasm module in
//! the code blob's [`SECTION`] reads op bytes and answers a [`Description`]. README.md has the
//! module's exports, how [`Value`] gains a kind, and the version rule [`variants`] holds.
use abi::open::{Later, Open};
use borsh::schema::{BorshSchemaContainer, Definition};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

mod of;

pub use of::of;

/// The custom section of a program's code blob that carries the module.
pub const SECTION: &str = "ducktape.describe";

/// The custom section that carries the module saying what an op takes away ([`Description::warning`]).
pub const WARNING_SECTION: &str = "ducktape.warning";

/// An op as a person reads it: what it does, and its parts.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Description {
    /// `Post in #design`
    pub title: String,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(from = "Crossed", into = "Crossed"))]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Field {
    pub label: String,
    #[borsh(serialize_with = "in_first_kinds")]
    pub value: Value,
}

/// A [`Field`] to a view or a host built apart: its value in the first kinds, which every reader
/// knows, and as it is where it holds one added since.
#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename = "Field")]
struct Crossed {
    label: String,
    value: Value,
    #[serde(default)]
    later: Option<Value>,
}

#[cfg(feature = "serde")]
impl From<Field> for Crossed {
    fn from(field: Field) -> Self {
        let (value, later) = field.value.told();
        Self {
            label: field.label,
            value,
            later,
        }
    }
}

#[cfg(feature = "serde")]
impl From<Crossed> for Field {
    fn from(crossed: Crossed) -> Self {
        Self {
            label: crossed.label,
            value: crossed.later.unwrap_or(crossed.value),
        }
    }
}

/// What a module says of an op: its words, and whether it counts, which its program takes from an
/// account with a guard only signed by one (identity's `by_guard`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub description: Description,
    pub counts: bool,
}

impl From<Description> for Said {
    fn from(description: Description) -> Self {
        Self {
            description,
            counts: false,
        }
    }
}

/// A [`Said`] as the module's `tell` answers it.
#[derive(BorshSerialize, BorshDeserialize)]
struct Told {
    title: String,
    fields: Vec<Open<ToldField>>,
    counts: Later<bool>,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct ToldField {
    label: String,
    value: Value,
    later: Option<Open<Value>>,
}

/// What a value is, so a reader shows it as that. It may gain kinds at its end, each saying in
/// `in_first_kinds` how a reader that does not know it shows it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Value {
    Text(String),
    /// an identity account number
    Account(u64),
    /// a public key, which may belong to an account
    Key(Vec<u8>),
    /// a program by name
    Program(String),
    /// a digest: a blob id, a commit
    Hash(Vec<u8>),
    /// `value / 10^decimals`
    Amount {
        value: u128,
        decimals: u8,
    },
    /// milliseconds since the epoch
    Time(u64),
    /// bytes too long to carry: their length and [`Value::bytes`]' preview
    Bytes {
        len: u64,
        preview: Vec<u8>,
    },
    List(#[borsh(deserialize_with = "shallow")] Vec<Value>),
    /// an op another program runs, and which one
    Op {
        to: To,
        op: Vec<u8>,
    },
    /// Something a program keeps, at `path` in its links: a room, a page. `said` is what the op
    /// alone says of it, for a reader who is not told its name.
    Item {
        program: String,
        path: Vec<String>,
        said: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum To {
    Program(String),
    /// the program bound to the role
    Role(String),
}

impl Value {
    /// How many bytes a description carries whole: a key's or a digest's.
    pub const WHOLE_BYTES: usize = 32;

    fn told(self) -> (Value, Option<Value>) {
        let first = self.in_first_kinds();
        let later = (first != self).then_some(self);
        (first, later)
    }

    fn in_first_kinds(&self) -> Value {
        match self {
            Value::Text(_)
            | Value::Account(_)
            | Value::Key(_)
            | Value::Program(_)
            | Value::Hash(_)
            | Value::Amount { .. }
            | Value::Time(_)
            | Value::Bytes { .. } => self.clone(),
            Value::List(items) => Value::List(items.iter().map(Value::in_first_kinds).collect()),
            Value::Op { op, .. } => Value::bytes(op),
            Value::Item { said, .. } => Value::text(said),
        }
    }

    // Bytes as their length and a preview: all of them up to `WHOLE_BYTES`,
    // else the first 8 and the last 2 (what `design::preview` shows).
    pub fn bytes(bytes: &[u8]) -> Value {
        let preview = match bytes.len() {
            0..=Self::WHOLE_BYTES => bytes.to_vec(),
            len => [&bytes[..8], &bytes[len - 2..]].concat(),
        };
        Value::Bytes {
            len: bytes.len() as u64,
            preview,
        }
    }

    fn plain(self) -> Value {
        match self {
            Value::Op { op, .. } => Value::bytes(&op),
            Value::List(items) => Value::List(items.into_iter().map(Value::plain).collect()),
            value => value,
        }
    }

    pub fn text(text: impl Into<String>) -> Value {
        Value::Text(text.into())
    }

    /// A plain count (an index, a size): an [`Value::Amount`] with no
    /// decimals, which is how a reader shows an integer.
    pub fn count(n: u64) -> Value {
        Value::Amount {
            value: u128::from(n),
            decimals: 0,
        }
    }
}

fn in_first_kinds<W: std::io::Write>(value: &Value, writer: &mut W) -> std::io::Result<()> {
    value.in_first_kinds().serialize(writer)
}

impl From<&str> for Value {
    fn from(text: &str) -> Value {
        Value::text(text)
    }
}

impl From<String> for Value {
    fn from(text: String) -> Value {
        Value::Text(text)
    }
}

/// A line of a [`Description::warning`]: its words, and among them the accounts, keys and programs
/// an app shows by the names it knows them by.
#[macro_export]
macro_rules! say {
    ($($part:expr),+ $(,)?) => {
        vec![$($crate::Value::from($part)),+]
    };
}

/// Where in a sentence of a pack an account, a key or a program stands, which an app draws by the name it
/// knows it by.
pub const DRAWN: &str = "\u{fffc}";

/// The line `sentence` is, with `drawn` where it has [`DRAWN`].
pub fn around(sentence: String, drawn: &[Value]) -> Vec<Value> {
    let mut line = Vec::new();
    for (at, words) in sentence.split(DRAWN).enumerate() {
        if at > 0 {
            line.extend_from_slice(drawn);
        }
        if !words.is_empty() {
            line.push(Value::text(words));
        }
    }
    line
}

/// How many characters of one part of a line whoever shows a [`Description`] shows at least. Of a longer part it may show
/// the beginning and `…`.
pub const SHOWN: usize = 160;

/// A line whose words are cut into parts that an app shows whole. It sets them one after the other, with nothing between.
fn whole(line: Vec<Value>) -> Value {
    let parts = line.into_iter().flat_map(|part| match part {
        Value::Text(words) => {
            let letters: Vec<char> = words.chars().collect();
            let pieces = letters.chunks(SHOWN);
            pieces
                .map(|piece| Value::Text(piece.iter().collect()))
                .collect()
        }
        drawn => vec![drawn],
    });
    Value::List(parts.collect())
}

pub fn field(label: &str, value: Value) -> Field {
    Field {
        label: label.into(),
        value,
    }
}

/// How deep a [`Value::List`] may nest. Decoding refuses deeper, so an
/// untrusted answer cannot recurse the reader's stack away.
pub const MAX_DEPTH: u32 = 4;

std::thread_local! {
    static DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

struct Deeper;

impl Deeper {
    fn enter() -> std::io::Result<Self> {
        DEPTH.with(|depth| {
            if depth.get() >= MAX_DEPTH {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "a description nests too deep",
                ));
            }
            depth.set(depth.get() + 1);
            Ok(Deeper)
        })
    }
}

impl Drop for Deeper {
    fn drop(&mut self) {
        DEPTH.with(|depth| depth.set(depth.get() - 1));
    }
}

fn shallow<R: std::io::Read>(reader: &mut R) -> std::io::Result<Vec<Value>> {
    let _deeper = Deeper::enter()?;
    Vec::<Value>::deserialize_reader(reader)
}

impl Description {
    /// What an op takes away or opens, said in each language by its tag, `en` among them: the first line is
    /// what happens, the others what follows from it ([`say!`]). An op that takes nothing away
    /// answers the empty description.
    pub fn warning<'a>(said: impl IntoIterator<Item = (&'a str, Vec<Vec<Value>>)>) -> Description {
        let lines = |lines: Vec<Vec<Value>>| Value::List(lines.into_iter().map(whole).collect());
        Description {
            title: String::new(),
            fields: said
                .into_iter()
                .map(|(language, said)| field(language, lines(said)))
                .collect(),
        }
    }

    /// Exactly one description, nothing after it, lists at most
    /// [`MAX_DEPTH`] deep.
    pub fn decode(bytes: &[u8]) -> Option<Description> {
        borsh::from_slice(bytes).ok()
    }

    /// The op it carries: whom it goes to, and its bytes. Of several, the first alone, so reading
    /// a description runs one more program at most.
    pub fn carried(&self) -> Option<(&To, &[u8])> {
        self.fields.iter().find_map(|field| match &field.value {
            Value::Op { to, op } => Some((to, op.as_slice())),
            _ => None,
        })
    }

    /// This description with the op of [`Description::carried`] in the words `said` holds for it,
    /// or, where it holds none, as its bytes. No [`Value::Op`] is left in it.
    pub fn unfolded(self, said: Option<Description>) -> Description {
        let Description {
            mut title,
            mut fields,
        } = self;
        let mut each = fields.iter().enumerate();
        let carried = each.find_map(|(at, field)| match &field.value {
            Value::Op {
                to: To::Program(name) | To::Role(name),
                ..
            } => Some((at, name.clone())),
            _ => None,
        });
        if let Some((at, name)) = carried {
            let said = said.unwrap_or_else(|| Description {
                title: name,
                fields: vec![fields[at].clone()],
            });
            title = format!("{title} · {}", said.title);
            fields.splice(at..=at, said.fields);
        }
        let fields = fields.into_iter().map(|Field { label, value }| Field {
            label,
            value: value.plain(),
        });
        Description {
            title,
            fields: fields.collect(),
        }
    }
}

impl Said {
    pub fn told(bytes: &[u8]) -> Option<Said> {
        let told: Told = abi::open::read(bytes)?;
        let fields = told.fields.iter().map(|field| {
            let field = field.read()?;
            let later = field.later.and_then(|value| value.read());
            Some(Field {
                label: field.label,
                value: later.unwrap_or(field.value),
            })
        });
        Some(Said {
            description: Description {
                title: told.title,
                fields: fields.collect::<Option<_>>()?,
            },
            counts: told.counts.0,
        })
    }

    pub fn tell(self) -> Vec<u8> {
        let Description { title, fields } = self.description;
        let fields = fields.into_iter().map(|field| {
            let (value, later) = field.value.told();
            Open::from(ToldField {
                label: field.label,
                value,
                later: later.map(Open::from),
            })
        });
        abi::encode(&Told {
            title,
            fields: fields.collect(),
            counts: Later(self.counts),
        })
    }

    fn first(bytes: &[u8]) -> Option<Said> {
        Description::decode(bytes).map(Said::from)
    }
}

/// Reads what an export of the module answered.
pub type Read = fn(&[u8]) -> Option<Said>;

pub const ANSWERS: [(&str, Read); 2] = [("tell", Said::told), ("describe", Said::first)];

/// Reads an op a program takes by a trait, which is none of its own [`export!`]'s first argument names.
pub type ByTrait = fn(&[u8]) -> Option<Description>;

pub fn answer<T: BorshDeserialize>(
    op: &[u8],
    describe: fn(&T) -> Description,
    counts: fn(&T) -> bool,
    by_trait: ByTrait,
    written: fn(Said) -> Vec<u8>,
) -> Option<Vec<u8>> {
    let said = match borsh::from_slice::<T>(op) {
        Ok(op) => Said {
            description: describe(&op),
            counts: counts(&op),
        },
        Err(_) => by_trait(op)?.into(),
    };
    Some(written(said))
}

/// The module's exports, for [`export!`].
#[doc(hidden)]
pub mod exports {
    use super::*;

    pub fn alloc(len: u32) -> u32 {
        let mut buffer = Vec::<u8>::with_capacity(len as usize);
        let ptr = buffer.as_mut_ptr();
        std::mem::forget(buffer);
        ptr as usize as u32
    }

    pub fn takes_none(_: &[u8]) -> Option<Description> {
        None
    }

    pub fn none_counts<T>(_: &T) -> bool {
        false
    }

    pub fn first(said: Said) -> Vec<u8> {
        abi::encode(&said.description)
    }

    /// # Safety
    /// `ptr..ptr + len` is a buffer [`alloc`] handed out, written by the host.
    pub unsafe fn answer<T: BorshDeserialize>(
        ptr: u32,
        len: u32,
        describe: fn(&T) -> Description,
        counts: fn(&T) -> bool,
        by_trait: ByTrait,
        written: fn(Said) -> Vec<u8>,
    ) -> u64 {
        // SAFETY: the caller's contract
        let op = unsafe { std::slice::from_raw_parts(ptr as usize as *const u8, len as usize) };
        match super::answer(op, describe, counts, by_trait, written) {
            Some(answer) => {
                let answer = answer.leak();
                ((answer.as_ptr() as usize as u64) << 32) | answer.len() as u64
            }
            None => 0,
        }
    }
}

/// The module's `alloc`, `tell` and `describe` exports over `describe(&Op) ->
/// Description`, and over a [`ByTrait`] for a program people send ops by a trait, in a wasm build. A program's describe crate holds this one
/// line, and its warning crate the same line over `warning(&Op)`, with `counts = ` the function that says
/// which ops count where any does, so no wasm that has an `alloc` of its own links them.
#[macro_export]
macro_rules! export {
    ($op:ty) => {
        $crate::export!($op, $crate::of::<$op>);
    };
    ($op:ty, $describe:expr) => {
        $crate::export!($op, $describe, $crate::exports::takes_none);
    };
    ($op:ty, $describe:expr, counts = $counts:expr) => {
        $crate::export!(
            $op,
            $describe,
            $crate::exports::takes_none,
            counts = $counts
        );
    };
    ($op:ty, $describe:expr, $by_trait:expr) => {
        $crate::export!(
            $op,
            $describe,
            $by_trait,
            counts = $crate::exports::none_counts
        );
    };
    ($op:ty, $describe:expr, $by_trait:expr, counts = $counts:expr) => {
        #[cfg(target_family = "wasm")]
        const _: () = {
            #[unsafe(export_name = "alloc")]
            extern "C" fn __describe_alloc(len: u32) -> u32 {
                $crate::exports::alloc(len)
            }
            #[unsafe(export_name = "describe")]
            unsafe extern "C" fn __describe_export(ptr: u32, len: u32) -> u64 {
                // SAFETY: the host writes the op into a buffer `alloc` gave it
                unsafe {
                    $crate::exports::answer::<$op>(
                        ptr,
                        len,
                        $describe,
                        $counts,
                        $by_trait,
                        $crate::exports::first,
                    )
                }
            }
            #[unsafe(export_name = "tell")]
            unsafe extern "C" fn __describe_tell(ptr: u32, len: u32) -> u64 {
                // SAFETY: the host writes the op into a buffer `alloc` gave it
                unsafe {
                    $crate::exports::answer::<$op>(
                        ptr,
                        len,
                        $describe,
                        $counts,
                        $by_trait,
                        $crate::Said::tell,
                    )
                }
            }
        };
    };
}

const RETIRED_TAG: &str = "-";

pub fn variants<T: BorshSchema>() -> Vec<String> {
    let schema = BorshSchemaContainer::for_type::<T>();
    let Some(Definition::Enum { variants, .. }) = schema.get_definition(schema.declaration())
    else {
        return Vec::new();
    };
    let mut named: Vec<String> = Vec::new();
    for (tag, name, _) in variants {
        let Ok(at) = usize::try_from(*tag) else {
            continue;
        };
        if named.len() <= at {
            named.resize(at + 1, RETIRED_TAG.to_owned());
        }
        named[at] = name.clone();
    }
    named
}

/// The payload of the custom section `name` of a program's code blob, if it has
/// one. Walks the section headers only; a malformed module has none. Feature-free:
/// a host with no wasm runtime of its own (one that runs the module elsewhere)
/// still reads the section here.
pub fn section<'a>(module: &'a [u8], name: &str) -> Option<&'a [u8]> {
    let mut rest = module.strip_prefix(b"\0asm\x01\0\0\0")?;
    while let Some((&id, after)) = rest.split_first() {
        let (size, after) = read_leb128_u32(after)?;
        let body = after.get(..size)?;
        rest = &after[size..];
        if id == 0 {
            let (len, named) = read_leb128_u32(body)?;
            if named.get(..len)? == name.as_bytes() {
                return Some(&named[len..]);
            }
        }
    }
    None
}

fn read_leb128_u32(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let mut value = 0u32;
    for (index, byte) in bytes.iter().take(5).enumerate() {
        value |= u32::from(byte & 0x7f).checked_shl(7 * index as u32)?;
        if byte & 0x80 == 0 {
            return Some((value as usize, &bytes[index + 1..]));
        }
    }
    None
}

#[cfg(any(feature = "host", test))]
pub mod host;

#[cfg(test)]
mod tests;
