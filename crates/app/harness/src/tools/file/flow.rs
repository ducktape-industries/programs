//! Scoped branching and finite list iteration over the existing file-tool sends.
use std::collections::BTreeSet;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::{Checked, Keeps, Schemas, filled, ident, references, step_checked};

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Step {
    If(Branch),
    Each(Each),
    Send(Box<super::Step>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Branch {
    #[serde(rename = "if")]
    condition: Value,
    #[serde(rename = "then")]
    yes: Vec<Step>,
    #[serde(default, rename = "else")]
    no: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Each {
    each: Value,
    #[serde(rename = "as")]
    item: String,
    #[serde(rename = "do")]
    body: Vec<Step>,
}

pub(super) type Block = Arc<[Node]>;

#[derive(Clone)]
pub(super) enum Node {
    Send(usize),
    If(Value, Block, Block),
    Each(Value, String, Block),
}

pub(super) fn checked(
    ctx: &dyn Keeps,
    steps: Vec<Step>,
    known: &mut BTreeSet<String>,
    schemas: &mut Schemas,
    leaves: &mut Vec<Checked>,
    terminal: bool,
) -> Result<Block, String> {
    let last = steps.len();
    let mut nodes = Vec::new();
    for (index, step) in steps.into_iter().enumerate() {
        let terminal = terminal && index + 1 == last;
        let node = match step {
            Step::Send(step) => {
                let at = leaves.len();
                leaves.push(step_checked(ctx, at + 1, terminal, *step, known, schemas)?);
                Node::Send(at)
            }
            Step::If(branch) => {
                references(&branch.condition, known)?;
                let yes = checked(
                    ctx,
                    branch.yes,
                    &mut known.clone(),
                    schemas,
                    leaves,
                    terminal,
                )?;
                let no = checked(
                    ctx,
                    branch.no,
                    &mut known.clone(),
                    schemas,
                    leaves,
                    terminal,
                )?;
                Node::If(branch.condition, yes, no)
            }
            Step::Each(each) => {
                references(&each.each, known)?;
                let mut local = known.clone();
                let fresh = ident(&each.item) && local.insert(each.item.clone());
                if !fresh {
                    return Err("each: `as` must be a fresh binding name".to_owned());
                }
                let body = checked(ctx, each.body, &mut local, schemas, leaves, false)?;
                Node::Each(each.each, each.item, body)
            }
        };
        nodes.push(node);
    }
    Ok(nodes.into())
}

enum Task {
    Block(Block, usize),
    Restore(BTreeSet<String>),
    Each {
        items: std::vec::IntoIter<Value>,
        item: String,
        body: Block,
        outer: BTreeSet<String>,
    },
}

pub(super) struct Cursor(Vec<Task>);

impl Cursor {
    pub(super) fn new(block: Block) -> Self {
        Self(vec![Task::Block(block, 0)])
    }

    pub(super) fn next(
        &mut self,
        bound: &mut Map<String, Value>,
        absent: &BTreeSet<String>,
    ) -> Result<Option<usize>, String> {
        while let Some(task) = self.0.pop() {
            match task {
                Task::Restore(outer) => bound.retain(|name, _| outer.contains(name)),
                Task::Block(block, at) => {
                    let Some(node) = block.get(at).cloned() else {
                        continue;
                    };
                    self.0.push(Task::Block(block, at + 1));
                    match node {
                        Node::Send(index) => return Ok(Some(index)),
                        Node::If(condition, yes, no) => {
                            let condition = filled(&condition, bound, absent)?;
                            let condition = condition.as_bool().ok_or("if: expected a boolean")?;
                            self.0.push(Task::Restore(bound.keys().cloned().collect()));
                            self.0
                                .push(Task::Block(if condition { yes } else { no }, 0));
                        }
                        Node::Each(items, item, body) => {
                            let Value::Array(items) = filled(&items, bound, absent)? else {
                                return Err("each: expected an array".to_owned());
                            };
                            self.0.push(Task::Each {
                                items: items.into_iter(),
                                item,
                                body,
                                outer: bound.keys().cloned().collect(),
                            });
                        }
                    }
                }
                Task::Each {
                    mut items,
                    item,
                    body,
                    outer,
                } => {
                    bound.retain(|name, _| outer.contains(name));
                    if let Some(value) = items.next() {
                        bound.insert(item.clone(), value);
                        let block = Task::Block(body.clone(), 0);
                        self.0.push(Task::Each {
                            items,
                            item,
                            body,
                            outer,
                        });
                        self.0.push(block);
                    }
                }
            }
        }
        Ok(None)
    }
}
