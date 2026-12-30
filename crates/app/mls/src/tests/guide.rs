//! The worked values of the guide (`## The bytes`), which were computed by another implementation.
use abi::hex;
use seal::account::{At, Opening, RANDOM, earlier, seal};
use seal::seal_bytes;
use sha2::{Digest as _, Sha256};

use super::*;

const FIRST: [u8; 32] = [7; 32];
const SECOND: [u8; 32] = [8; 32];

#[test]
fn a_client_written_from_the_guide_seals_the_same_bytes() {
    let guide = include_str!("../../README.md");
    let public = Opening::of(&FIRST).sealing_key();
    let at = At {
        network: b"pond",
        account: 15,
        version: 1,
        label: b"greeting",
    };
    let copy = seal(&public, &at, b"See you at 9", [3; RANDOM]).unwrap();
    let under = earlier(&SECOND);
    let bound_to = secret_bound_to(b"pond", 15, 1, Under::Version(2));
    let nonce = [2; NONCE];
    let sealed = seal_bytes(&under, &nonce, &bound_to, &FIRST).unwrap();
    let values = [
        hex(&Sha256::digest(&public)),
        hex(&at.info()),
        hex(&Sha256::digest(&copy)),
        hex(&under),
        hex(&bound_to),
        hex(&[nonce.as_slice(), &sealed].concat()),
        hex(&words_bound_to(b"pond", 15, 1)),
    ];
    for value in values {
        assert!(guide.contains(&format!("`{value}`")), "{value}");
    }
}
