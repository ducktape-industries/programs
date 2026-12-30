//! An op that carries another program's op as bytes (a request for a signature, a vote, a booking)
//! may hold that op as JSON. The codec says where it was given something else for a field declared
//! as bytes. There, one text beside it that names a program that runs, or a role one fills, says
//! whose op it is, and that program's live schema writes it. In a reply such bytes are read as the
//! op they are, beside the reply.
use std::collections::{BTreeMap, BTreeSet};

use ::program::ends::When;
use ::program::{Ctx, Error, QueryCtx, invalid, is_id};
use borsh_json::Fault;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::interface::{op_name, written};
use crate::schema::{Interface, Keeps, code_of, ends_in, running, schema_in, schema_of};

// how the codec words a field declared as bytes
const BYTES: &str = "bytes as hex";

/// An op found inside another: where, whose it is and which.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Inner {
    pub at: String,
    pub program: String,
    pub op: Option<String>,
}

pub(super) struct Packed {
    pub op: Value,
    pub inner: Vec<Inner>,
}

pub(super) fn packed(ctx: &dyn Keeps, op: &Value, fault: &Fault) -> Result<Packed, Error> {
    let mut packed = Packed {
        op: op.clone(),
        inner: Vec::new(),
    };
    for at in given_for_bytes(fault) {
        let steps = steps(at);
        let Some((field, beside)) = steps.split_last() else {
            continue;
        };
        let Some(beside) = object_at(&mut packed.op, beside) else {
            continue;
        };
        let Some(given) = beside.get(field.as_str()).cloned() else {
            continue;
        };
        // {"utf8": ..} and {"hex": ..} say bytes, not an op
        let says_bytes = ["utf8", "hex"].iter().any(|form| given.get(form).is_some());
        let whole = given.is_object() && !says_bytes;
        let named = |said: &str| named_by(ctx.query_ctx(), said);
        let Some(program) = whose(beside, field, named) else {
            if whole {
                return Err(invalid(format!(
                    "{at} takes an op, and what stands beside it does not say whose: name there the one program it goes to, or the role that program fills, or give the op's bytes as hex, which network_encode writes"
                )));
            }
            continue;
        };
        let inner = match written(ctx, &program, &given) {
            Ok(inner) => inner,
            Err(refused) if whole => {
                let message = format!("{at} is an op of {program}, and {}", refused.message);
                return Err(Error { message, ..refused });
            }
            Err(_) => continue,
        };
        beside.insert(field.clone(), json!(abi::hex(&inner.bytes)));
        packed.inner.push(Inner {
            at: at.to_owned(),
            program,
            op: op_name(&given),
        });
        let deeper = inner.inner.into_iter().map(|deeper| Inner {
            at: format!("{at}: {}", deeper.at),
            ..deeper
        });
        packed.inner.extend(deeper);
    }
    Ok(packed)
}

/// The same JSON with each op's bytes in it read as the op they are; bytes that are none stay.
pub(super) fn unpacked(ctx: &dyn Keeps, value: Value) -> Value {
    match value {
        Value::Array(items) => {
            let items = items.into_iter().map(|item| unpacked(ctx, item));
            Value::Array(items.collect())
        }
        Value::Object(mut fields) => {
            let names: Vec<String> = fields.keys().cloned().collect();
            for name in names {
                if let Some(op) = op_of(ctx, &fields, &name) {
                    fields.insert(name, op);
                }
            }
            let fields = fields.into_iter();
            Value::Object(
                fields
                    .map(|(name, value)| (name, unpacked(ctx, value)))
                    .collect(),
            )
        }
        value => value,
    }
}

/// JSON to copy: each object says its plain fields before the ones that nest, so the braces of the
/// op it carries close last. A model that copies one closes them early and leaves out what follows.
pub(super) fn to_copy(value: &Value) -> String {
    match value {
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(to_copy).collect();
            format!("[{}]", items.join(","))
        }
        Value::Object(fields) => {
            let mut fields: Vec<(&String, &Value)> = fields.iter().collect();
            fields.sort_by_key(|(_, value)| value.is_object() | value.is_array());
            let fields = fields.into_iter();
            let fields: Vec<String> = fields
                .map(|(name, value)| format!("{}:{}", json!(name), to_copy(value)))
                .collect();
            format!("{{{}}}", fields.join(","))
        }
        plain => plain.to_string(),
    }
}

fn op_of(ctx: &dyn Keeps, beside: &Map<String, Value>, field: &str) -> Option<Value> {
    let bytes = design::unhex(beside.get(field)?.as_str()?).filter(|bytes| !bytes.is_empty())?;
    let program = whose(beside, field, |said| named_by(ctx.query_ctx(), said))?;
    schema_of(ctx, &program).ok()?.decode_op(&bytes).ok()
}

/// The one op of another program that `payload`, an op of `program`, carries beside whose it is, with
/// its bytes: what the work of an op that goes on after its answer ends with. A program none of whose
/// ops go on is not asked for its shapes.
pub(crate) fn carried(ctx: &Ctx, program: &str, payload: &[u8]) -> Option<(String, Vec<u8>)> {
    let code = code_of(ctx, program).ok()?;
    let ends = ends_in(ctx, program, code).ok()?;
    if !ends.values().any(|when| *when == When::Later) {
        return None;
    }
    let op = schema_in(ctx, program, code)
        .ok()?
        .decode_op(payload)
        .ok()?;
    let fields = op.as_object()?.values().next()?.as_object()?;
    let mut held = Held::default();
    let mut ops = fields.iter().filter_map(|(name, bytes)| {
        let (program, _) = held.op(ctx, fields, name)?;
        Some((program, design::unhex(bytes.as_str()?)?))
    });
    let one = ops.next()?;
    ops.next().is_none().then_some(one)
}

/// Each op a reply holds as bytes, read as the op it is: whoever reads what they are asked to sign,
/// a vote or a booking sees what it does. The reply itself stays as its program shapes it.
pub(super) fn held(ctx: &QueryCtx, reply: &Value) -> Vec<Value> {
    let mut found = Vec::new();
    Held::default().read(ctx, "reply", reply, &mut found);
    found
}

// a page may hold many rows of few programs, so what each is asked of is read once
#[derive(Default)]
struct Held {
    programs: Option<BTreeSet<String>>,
    shapes: BTreeMap<String, Option<Interface>>,
}

impl Held {
    fn read(&mut self, ctx: &QueryCtx, at: &str, value: &Value, found: &mut Vec<Value>) {
        match value {
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    self.read(ctx, &format!("{at}[{index}]"), item, found);
                }
            }
            Value::Object(fields) => {
                for (name, value) in fields {
                    let at = format!("{at}.{name}");
                    match self.op(ctx, fields, name) {
                        Some((program, op)) => {
                            let op = unpacked(ctx, op);
                            found.push(json!({ "at": at, "program": program, "op": op }));
                        }
                        None => self.read(ctx, &at, value, found),
                    }
                }
            }
            _ => {}
        }
    }

    fn op(
        &mut self,
        ctx: &QueryCtx,
        beside: &Map<String, Value>,
        field: &str,
    ) -> Option<(String, Value)> {
        let bytes = design::unhex(beside.get(field)?.as_str()?)?;
        // one byte may be anything, and an op of one says only its name
        if bytes.len() < 2 {
            return None;
        }
        let program = whose(beside, field, |said| self.named(ctx, said))?;
        let shape = self
            .shapes
            .entry(program.clone())
            .or_insert_with(|| schema_of(ctx, &program).ok());
        let op = shape.as_ref()?.decode_op(&bytes).ok()?;
        Some((program, op))
    }

    fn named(&mut self, ctx: &QueryCtx, said: &str) -> Option<String> {
        if let Ok(program) = ctx.env().role(said) {
            return Some(program.clone());
        }
        if !is_id(said) {
            return None;
        }
        let programs = self.programs.get_or_insert_with(|| {
            let running = running(ctx).unwrap_or_default().into_iter();
            running.map(|entry| entry.program).collect()
        });
        programs.contains(said).then(|| said.to_owned())
    }
}

fn given_for_bytes(fault: &Fault) -> Vec<&str> {
    match fault {
        Fault::Several(faults) => faults.iter().flat_map(given_for_bytes).collect(),
        Fault::Mismatch { at, expected, .. } if expected.starts_with(BYTES) => vec![at],
        _ => Vec::new(),
    }
}

// the codec's `op.ask_from.target.ops[0].payload`, past its root
fn steps(at: &str) -> Vec<String> {
    let dotted = at.replace('[', ".").replace(']', "");
    dotted.split('.').skip(1).map(str::to_owned).collect()
}

fn object_at<'v>(op: &'v mut Value, steps: &[String]) -> Option<&'v mut Map<String, Value>> {
    let mut held = op;
    for step in steps {
        held = match held {
            Value::Object(fields) => fields.get_mut(step)?,
            Value::Array(items) => items.get_mut(step.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    held.as_object_mut()
}

fn whose(
    beside: &Map<String, Value>,
    field: &str,
    mut named_by: impl FnMut(&str) -> Option<String>,
) -> Option<String> {
    let mut named = beside
        .iter()
        .filter(|(name, _)| *name != field)
        .filter_map(|(_, said)| named_by(said.as_str()?));
    let program = named.next()?;
    named.all(|other| other == program).then_some(program)
}

fn named_by(ctx: &QueryCtx, said: &str) -> Option<String> {
    if let Ok(program) = ctx.env().role(said) {
        return Some(program.clone());
    }
    code_of(ctx, said).is_ok().then(|| said.to_owned())
}
