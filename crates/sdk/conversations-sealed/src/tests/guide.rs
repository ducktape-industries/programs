//! What conversations' guide says of a sealed conversation's bytes is what this crate keeps: its labels
//! stand there as they are, and its worked example comes out here.
use conversations_contract::{Block, SealedPost};
use devices_sealed::{ARCHIVE_LABEL, NONCE, chain_label, share_label};
use mls_keys::computers::Beside;
use mls_member::form;
use mls_view::recovery::Opened;

use super::*;

const GUIDE: &str = include_str!("../../../../app/conversations/README.md");

fn says(what: &str) {
    assert!(
        GUIDE.contains(what),
        "conversations' guide does not say {what}"
    );
}

#[test]
fn the_guide_names_every_label_a_seal_is_bound_by() {
    let name = [9; KEY];
    let labels = [
        chain_label("<devices>", 7),
        account_key_label("<devices>", 7),
        upload_label("<devices>", 7),
        share_label("<devices>", 7, &name).replace(&hex(&name), "<name in hex>"),
        across::label("<room>", 0, 8, 7).replace('8', "<account>"),
    ];
    for label in labels {
        says(&format!("| `{}` |", label.replace('7', "<epoch>")));
    }
    let beside = Beside {
        chain: b"<chain>",
        account: 7,
        program: "<program>",
        archive: &Opened {
            generation: 7,
            epoch: 7,
            key: [0; KEY],
        },
    };
    let named = "computers <chain> devices/<program>/7/7 7";
    let name = mls_member::share_name(named.as_bytes()).unwrap();
    assert_eq!(beside.name().unwrap(), name);
    says("`computers <chain> <devices> <epoch>`");
    says(&format!("`MLS-Exporter(\"{ARCHIVE_LABEL}\", \"\", {KEY})`"));
    says(&format!("`{}`", SealedPost::FORM));
    says(&format!("`{}`", across::there("")));
    let lead = form::write(&[]);
    let (version, mark) = lead.split_last().unwrap();
    let mark: Vec<String> = mark.iter().map(|byte| format!("{byte:02x}")).collect();
    says(&format!(
        "lead with `{}` (`\\xffmls`), then the version, {version}",
        mark.join(" ")
    ));
}

#[test]
fn the_guides_example_comes_out_here() {
    let group = chat::group_id(b"pond", "dm-1-2");
    says(&format!("group id: `{}`", hex(&group)));
    let post = SealedPost {
        message_id: "m1".into(),
        said: vec![Block::paragraph("See you at 9")].into(),
    };
    says(&format!("`{}`", hex(&borsh::to_vec(&post).unwrap())));
    let label = chain_label(&devices_place("ducktape-industries/chat", 1, 0), 4);
    says(&format!("`{label}`"));
    let link = mls_member::kept::seal(&[8; KEY], [9; NONCE], &label, &[7; KEY]).unwrap();
    says(&hex(&link));
}
