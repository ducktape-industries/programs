use halo_extension_model_contract::sign_in::{Bound, RANDOM, bound_to, sealed_key};

const SEED: [u8; 32] = [7; 32];
const PROGRAM: &str = "ducktape-industries/model";

fn node() -> [u8; 32] {
    ed25519_dalek::SigningKey::from_bytes(&SEED)
        .verifying_key()
        .to_bytes()
}

#[test]
fn a_key_opens_on_its_node_alone_and_says_whose_it_is() {
    let bound = bound_to(15, "anthropic");
    assert_eq!(bound, "15/anthropic");
    let sealed = sealed_key(
        PROGRAM,
        &node(),
        bound.clone(),
        " sk-ant-1 \n",
        &[3; RANDOM],
    )
    .unwrap();
    assert!(!sealed.windows(8).any(|window| window == b"sk-ant-1"));
    let opened = delivery::open_as_node(&SEED, &sealed).unwrap();
    let (program, bytes): (String, Vec<u8>) = abi::decode(&opened).unwrap();
    assert_eq!(program, PROGRAM);
    let key: Bound = abi::decode(&bytes).unwrap();
    assert_eq!((key.bound_to, key.value), (bound, b"sk-ant-1".to_vec()));
    assert!(delivery::open_as_node(&[8; 32], &sealed).is_err());
}

#[test]
fn a_key_is_sealed_to_no_node_that_is_no_key_and_with_no_short_draw() {
    let sealed = |node: &[u8], random: &[u8]| {
        sealed_key(PROGRAM, node, bound_to(15, "openai"), "sk", random)
    };
    assert!(sealed(&node(), &[3; RANDOM - 1]).is_err());
    assert!(sealed(&node()[1..], &[3; RANDOM]).is_err());
    assert!(sealed(&[0; 32], &[3; RANDOM]).is_err());
}
