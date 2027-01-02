//! What the fake node says over `/v1`: core's own messages, and how a view's reads become them.
pub use abi::Receipt;
pub use abi::chain::{Body, FRAME_NAMESPACE, Frame, Preconfirm, QUERY_NAMESPACE, Tip};
pub use node_wire::*;

use abi::BlobId;
use program::abi;

pub fn framed(kind: &str, body: &[u8]) -> Vec<u8> {
    let mut framed = format!("{kind} {}\0", body.len()).into_bytes();
    framed.extend_from_slice(body);
    framed
}

pub fn blob_id(framed: &[u8]) -> BlobId {
    use sha2::Digest as _;
    BlobId::Sha256(sha2::Sha256::digest(framed).into())
}

pub fn finalized(block: &view_wire::methods::Block) -> Finalized {
    Finalized {
        height: block.height,
        id: block.id,
        parent: block.parent,
        time: block.time,
        epoch: block.epoch,
        proposer: block.proposer.clone(),
        txs: block.txs.iter().map(tx).collect(),
    }
}

pub fn tx(tx: &view_wire::methods::Tx) -> Tx {
    Tx {
        hash: tx.hash,
        signer: tx.signer.clone(),
        anchor: Tip {
            height: tx.anchor.height,
            id: tx.anchor.id,
        },
        target: tx.target.clone(),
        size: tx.size,
        payload: tx.payload.clone(),
        receipt: tx.receipt.as_ref().map(receipt),
    }
}

pub fn receipt(receipt: &view_wire::methods::Receipt) -> Receipt {
    use view_wire::methods::Outcome;
    Receipt {
        program: receipt.program.clone(),
        outcome: match &receipt.outcome {
            Outcome::Applied { output } => abi::Outcome::Applied {
                output: output.clone(),
            },
            Outcome::Rejected(refusal) => {
                abi::Outcome::Rejected(abi::Refusal::new(&refusal.code, &refusal.message))
            }
        },
        events: receipt.events.clone(),
        nested: receipt.nested.iter().map(self::receipt).collect(),
    }
}

pub fn facts_page(page: view_wire::methods::FactsPage) -> FactsPage {
    let facts = |block: view_wire::methods::Facts| Facts {
        height: block.height,
        id: block.id,
        parent: block.parent,
        time: block.time,
        epoch: block.epoch,
        proposer: block.proposer,
        txs: block.txs,
    };
    FactsPage {
        blocks: page.blocks.into_iter().map(facts).collect(),
        listed_from: page.listed_from,
    }
}

pub fn tx_page(page: view_wire::methods::TxPage) -> TxPage {
    let summary = |tx: view_wire::methods::TxSummary| TxSummary {
        height: tx.height,
        position: tx.position,
        time: tx.time,
        hash: tx.hash,
        signer: tx.signer,
        anchor: Tip {
            height: tx.anchor.height,
            id: tx.anchor.id,
        },
        target: tx.target,
        size: tx.size,
        applied: tx.applied,
    };
    TxPage {
        txs: page.txs.into_iter().map(summary).collect(),
        next: page.next.map(|place| TxPlace {
            height: place.height,
            position: place.position,
        }),
    }
}
