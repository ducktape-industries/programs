//! What files' guide says of a sealed folder's bytes is what this crate keeps: its worked example
//! comes out here, and the labels that reaches no further stand there as they are.
use files_contract::delivery::{Admission, REKEY, Recipient, Request};
use files_contract::sealed::{EPOCH, WRAP};

use super::*;
use crate::asking;

const GUIDE: &str = include_str!("../../../../app/files/README.md");
const FINANCE: Folder = Folder {
    network: b"pond",
    path: "/shared/finance",
};

fn says(what: &str) {
    assert!(GUIDE.contains(what), "files' guide does not say {what}");
}

#[test]
fn the_guides_example_comes_out_here() {
    let (first, second, own) = ([1; 32], [2; 32], [3; 32]);
    let names = FINANCE.name_key(&first).unwrap();
    says(&format!("name key: `{}`", hex(&names)));
    let id = FINANCE.name_id(&names, "budget.csv").unwrap();
    says(&format!("file's id: `{id}`"));
    let name = FINANCE.seal_name(&names, [4; NONCE], &id, "budget.csv");
    says(&format!("`{}`: `{}`", crate::NAME, name.unwrap()));
    let wrap = FINANCE.wrap(&second, [5; NONCE], 1, &id, &own).unwrap();
    says(&format!("`{WRAP}`: `{wrap}`"));
    let chunk = seal::segments::seal(&own, 0, true, b"rent,900").unwrap();
    says(&format!("chunk: `{}`", hex(&chunk)));
    let chain = FINANCE.chain(&second, [6; NONCE], 0, &first).unwrap();
    says(&format!("epoch 0: `{}`", hex(&chain)));
    let folder = FINANCE.name_id(&names, "2027").unwrap();
    says(&format!("`{folder}`"));
    let beside = FINANCE.dir_name_id(&names, &folder).unwrap();
    says(&format!("`{beside}`"));
    let contents = FINANCE.contents_key(&first).unwrap();
    says(&format!("contents key: `{}`", hex(&contents)));
    let row = FINANCE.row_id(&first, b"theme").unwrap();
    says(&format!("`{}`", hex(&row)));
}

#[test]
fn the_guide_names_the_labels_its_example_does_not_reach() {
    let request = Request {
        account: 1,
        folder: FINANCE.path.into(),
        epoch: 0,
        device: Admission {
            signer: vec![1; 32],
            generation: 1,
        },
        recipient: Recipient {
            kind: "ML-KEM-768".into(),
            public_key: Vec::new(),
        },
    };
    let bound = request.context(FINANCE.network);
    let (label, _): (String, Vec<u8>) = {
        let mut left = bound.as_slice();
        borsh::BorshDeserialize::deserialize(&mut left).unwrap()
    };
    says(&format!("text \"{label}\""));
    says(&format!("`MLS-Exporter(\"{FOLDER_KEY}\", \"\", 32)`"));
    says(&format!("`{EPOCH}`"));
    says(&format!("`{}`", std::str::from_utf8(REKEY).unwrap()));
    says(&format!("text \"{}\"", asking::PURPOSE));
    says(&format!("`{}` or `{}`", asking::QUERY, asking::HITS));
}
