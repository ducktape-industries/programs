//! How much a spec draws: each element it reaches, once for every way it is reached and every
//! repeated row, held to the size of the text it was read from and of its state, so a drawing is
//! never larger than what was written.
use serde_json::Value;

use crate::catalog::Issue;
use crate::spec::Spec;

/// How deep elements nest, and a state or a patched spec: as deep as serde_json reads a value.
pub const NESTING: usize = 128;

const MANY: &str = "the spec draws more elements than its text and state have room for";
const DEEP: &str = "the spec nests its elements deeper than 128";

/// How many values a value holds, itself included, or none where it nests deeper than `depth`.
pub(crate) fn values(value: &Value, depth: usize) -> Option<usize> {
    let depth = depth.checked_sub(1)?;
    match value {
        Value::Array(items) => {
            (items.iter()).try_fold(1, |sum, item| Some(sum + values(item, depth)?))
        }
        Value::Object(map) => {
            (map.values()).try_fold(1, |sum, item| Some(sum + values(item, depth)?))
        }
        _ => Some(1),
    }
}

struct Walk<'a> {
    spec: &'a Spec,
    state: &'a Value,
    left: usize,
}

impl<'a> Walk<'a> {
    fn step(&mut self) -> Result<(), &'static str> {
        self.left = self.left.checked_sub(1).ok_or(MANY)?;
        Ok(())
    }

    fn element(
        &mut self,
        key: &'a str,
        base: Option<&str>,
        trail: &mut Vec<&'a str>,
    ) -> Result<(), &'static str> {
        self.step()?;
        let Some(element) = self.spec.elements.get(key) else {
            return Ok(());
        };
        if trail.contains(&key) {
            return Ok(());
        }
        if trail.len() == NESTING {
            return Err(DEEP);
        }
        trail.push(key);
        match &element.repeat {
            None => self.children(&element.children, base, trail)?,
            Some(repeat) => {
                let path = repeat.path(base).unwrap_or_default();
                let rows = crate::pointer::get(self.state, &path).and_then(Value::as_array);
                for row in 0..rows.map_or(0, Vec::len) {
                    self.step()?;
                    self.children(&element.children, Some(&format!("{path}/{row}")), trail)?;
                }
            }
        }
        trail.pop();
        Ok(())
    }

    fn children(
        &mut self,
        children: &'a [String],
        base: Option<&str>,
        trail: &mut Vec<&'a str>,
    ) -> Result<(), &'static str> {
        for child in children {
            self.element(child, base, trail)?;
        }
        Ok(())
    }
}

/// Why a spec does not draw over this state, or nothing where it does.
pub fn overrun(spec: &Spec, state: &Value) -> Option<Issue> {
    let root = spec.root.as_deref()?;
    let held = values(state, usize::MAX).unwrap_or(0);
    let mut walk = Walk {
        spec,
        state,
        left: spec.bytes + held,
    };
    let refused = walk.element(root, None, &mut Vec::new()).err()?;
    Some(Issue {
        element: root.to_owned(),
        message: refused.to_owned(),
    })
}
