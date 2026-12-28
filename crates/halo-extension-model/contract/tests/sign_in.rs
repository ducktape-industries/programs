use halo_extension_model_contract::sign_in::{
    Begun, DRAWN, Given, Request, SEALING, plain, request,
};

const GUIDE: &str = include_str!("../../chain/README.md");

const BASEPOINT: [u8; 32] = {
    let mut point = [0x66; 32];
    point[0] = 0x58;
    point
};

#[test]
fn a_begun_sign_in_gives_what_came_back_with_its_own_verifier_state_and_proof() {
    assert!(Begun::new(&[7; DRAWN - 1]).is_err());
    let drawn: Vec<u8> = (0..DRAWN).map(|at| (at / 32) as u8).collect();
    let begun = Begun::new(&drawn).expect("enough drawn bytes");
    let challenge = model_wire::sign_in::challenge(&begun.verifier);
    assert_eq!(begun.challenge(), challenge);
    assert!(
        begun
            .given(15, "anthropic", "claude", "work", "  ")
            .is_err()
    );
    let returned = format!("code#{}", begun.state);
    let given = begun
        .given(15, "anthropic", "claude", "work", &returned)
        .unwrap();
    let Given::Code {
        owner,
        returned: sent,
        state,
        verifier,
        proof,
        ..
    } = given
    else {
        panic!("a plan's sign-in gives what came back");
    };
    assert_eq!(
        (owner, sent, state, verifier, proof),
        (15, returned, begun.state, begun.verifier, [3; 32])
    );
}

#[test]
fn a_request_is_sealed_to_the_node_named_and_refused_for_a_short_draw_or_key() {
    let given = Given::Key {
        owner: 15,
        provider: "anthropic".into(),
        way: "anthropic-key".into(),
        name: "work".into(),
        key: "sk-ant-example".into(),
    };
    let program = "ducktape-industries/model";
    assert!(request(program, &BASEPOINT, &given, &[3; SEALING - 1]).is_err());
    assert!(request(program, &[1; 31], &given, &[3; SEALING]).is_err());
    let sealed = request(program, &BASEPOINT, &given, &[3; SEALING]).unwrap();
    let Request { sealed } = abi::decode(&sealed).expect("a request reads as one");
    assert!(!sealed.is_empty());
    assert!(!sealed.windows(14).any(|window| window == b"sk-ant-example"));
}

#[test]
fn the_guide_shows_a_client_the_bytes_it_seals_and_the_challenge_it_asks_with() {
    let given = Given::Key {
        owner: 15,
        provider: "openai".into(),
        way: "openai-key".into(),
        name: "openai-key-15-1".into(),
        key: "sk-example".into(),
    };
    let sealed = abi::hex(&plain("ducktape-industries/model", &given));
    assert!(GUIDE.contains(&format!("`{sealed}`")), "{sealed}");
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let challenge = model_wire::sign_in::challenge(verifier);
    assert!(GUIDE.contains(verifier) && GUIDE.contains(&challenge));
}
