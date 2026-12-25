//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an
//! agent edits rather than build one from the schema.
use crate::{BlobId, Op, Query, Said};

fn sound() -> Vec<BlobId> {
    vec![BlobId::Sha256([0xab; 32])]
}

pub(crate) fn write() -> Op {
    Op::Write {
        sound: sound(),
        tell: None,
    }
}

pub(crate) fn written() -> Op {
    let said = Said::Words("Shall we meet at three?".into());
    Op::Written {
        key: [0xcd; 32],
        said: said.into(),
    }
}

pub(crate) fn lost() -> Op {
    Op::Lost {
        node: vec![7; 32],
        limit: 100,
    }
}

pub(crate) fn hear() -> Op {
    Op::Hear
}

pub(crate) fn computer() -> Op {
    Op::Computer {
        system: "Linux x86_64".into(),
    }
}

pub(crate) fn said() -> Query {
    Query::Said {
        sounds: vec![sound()],
    }
}
