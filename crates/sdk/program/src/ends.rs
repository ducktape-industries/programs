//! When each op's work is over: with its answer, or later. A program says it of every op beside its
//! description, its code carries it as the [`SECTION`] section, and natively an op that says "later"
//! must come back with `awaits_contract::Ending`, and one that says "at once" without a later one.
use std::collections::BTreeMap;

use crate::{Error, invalid};

pub const SECTION: &str = "ducktape.ends";

/// When an op's work is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// With its answer.
    AtOnce,
    /// Later than its answer, or with it: awaits brings the end to the caller that asked.
    Later,
}

pub const AT_ONCE: &str = "at_once";
pub const LATER: &str = "later";

impl When {
    pub fn word(self) -> &'static str {
        match self {
            When::AtOnce => AT_ONCE,
            When::Later => LATER,
        }
    }
}

pub fn read(section: &[u8]) -> Result<BTreeMap<String, When>, Error> {
    let unread = || invalid(format!("the {SECTION} section names no op's end on a line"));
    let mut ends = BTreeMap::new();
    for line in str::from_utf8(section).map_err(|_| unread())?.lines() {
        let (op, word) = line.split_once(' ').ok_or_else(unread)?;
        let when = match word {
            AT_ONCE => When::AtOnce,
            LATER => When::Later,
            _ => return Err(unread()),
        };
        let said_twice = ends.insert(op.to_owned(), when).is_some();
        if said_twice {
            return Err(unread());
        }
    }
    Ok(ends)
}

pub fn unsaid(tools: &crate::tools::Tools, ends: &str) -> Result<Vec<&'static str>, Error> {
    let said = read(ends.as_bytes())?;
    let told = tools.ops.iter().filter(|op| !op.description.is_empty());
    let unsaid = told.filter(|op| !said.contains_key(op.variant));
    Ok(unsaid.map(|op| op.variant).collect())
}

pub const fn section<P: crate::Program, const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    bytes.copy_from_slice(P::ENDS.as_bytes());
    bytes
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn variant(op: &impl std::fmt::Debug) -> String {
    let named = format!("{op:?}");
    let is_of_a_name = |c: &char| c.is_alphanumeric() || *c == '_';
    named.chars().take_while(is_of_a_name).collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn hold<P: crate::Program>(op: &str, frame: &crate::ctx::Frame) {
    let ends = read(P::ENDS.as_bytes()).expect("a program's ENDS reads");
    let name = P::NAME;
    match (ends.get(op), frame.ending()) {
        (Some(When::Later), None) => {
            panic!(
                "{name}'s {op} says that it ends later, and this path came back with no `Ending`"
            )
        }
        (Some(When::AtOnce), Some(When::Later)) => {
            panic!(
                "{name}'s {op} says that it ends at once, and this path says its end comes later"
            )
        }
        _ => {}
    }
}

#[macro_export]
macro_rules! export_ends {
    ($program:ty) => {
        #[cfg(target_arch = "wasm32")]
        const _: () = {
            const LEN: usize = <$program as $crate::Program>::ENDS.len();
            #[unsafe(link_section = "ducktape.ends")]
            #[used]
            static ENDS: [u8; LEN] = $crate::ends::section::<$program, LEN>();
        };
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_reads_back_as_it_was_said() {
        let ends = read(b"Open at_once\nMerge later\n").unwrap();
        assert_eq!(ends["Open"], When::AtOnce);
        assert_eq!(ends["Merge"], When::Later);
        assert!(read(b"").unwrap().is_empty());
        for broken in ["Open", "Open soon", "Open later\nOpen later"] {
            assert!(read(broken.as_bytes()).is_err(), "{broken}");
        }
    }

    struct Yard;

    impl crate::Program for Yard {
        const NAME: &'static str = "yard";
        const ENDS: &'static str = "Open at_once\nMerge later\n";
        type Op = ();
        type Query = ();
        type Reply = ();

        fn query(_: &crate::QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    fn holds(op: &str, ending: Option<When>) -> bool {
        let ctx = crate::MockHost::default().exec(crate::MockHost::env("yard"));
        if let Some(when) = ending {
            ctx.note_ending(when);
        }
        let held = std::panic::AssertUnwindSafe(|| hold::<Yard>(op, ctx.frame()));
        std::panic::catch_unwind(held).is_ok()
    }

    #[test]
    fn an_op_comes_back_with_the_end_it_says_it_has() {
        assert!(holds("Open", None));
        assert!(holds("Open", Some(When::AtOnce)));
        assert!(!holds("Open", Some(When::Later)));
        assert!(!holds("Merge", None));
        assert!(holds("Merge", Some(When::AtOnce)));
        assert!(holds("Merge", Some(When::Later)));
    }

    #[derive(Debug)]
    #[allow(dead_code)]
    enum Op {
        Merge { change: u64 },
        Prune,
        Heard(u64),
    }

    #[test]
    fn an_op_is_named_by_its_variant() {
        let named = [Op::Merge { change: 1 }, Op::Prune, Op::Heard(2)].map(|op| variant(&op));
        assert_eq!(named, ["Merge", "Prune", "Heard"]);
    }
}
