//! A box named by its own key: served by that key alone, with nothing registered or assigned.
use super::*;

#[test]
fn a_key_serves_the_box_its_key_names_and_answers_its_calls_with_nothing_registered() {
    let chain = chain();
    let named = box_service(&STRANGER);
    assert!(names_a_key(&named), "{named}");
    serve(&chain, STRANGER, &[named.as_str()]).unwrap();
    assert_eq!(serving(&chain, &named), [STRANGER.to_vec()]);
    ask(&chain, http_request(&named, "/v1/bash", Vec::new()));
    let [row] = assigned(&chain, STRANGER).try_into().unwrap();
    chain.at(2, 0);
    answer(&chain, STRANGER, row.id, Answer::Output(b"ran".to_vec())).unwrap();
    let [ran] = answers(&chain).try_into().unwrap();
    assert_eq!(ran.unwrap(), b"ran");
}

#[test]
fn two_boxes_each_get_only_their_own_calls_and_neither_serves_the_others_name() {
    let chain = chain();
    let other_box = [8u8; 32];
    let mine = box_service(&STRANGER);
    let theirs = box_service(&other_box);
    serve(&chain, STRANGER, &[mine.as_str()]).unwrap();
    serve(&chain, other_box, &[theirs.as_str()]).unwrap();
    let refused = serve(&chain, other_box, &[mine.as_str()]).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(serving(&chain, &mine), [STRANGER.to_vec()]);
    assert_eq!(serving(&chain, &theirs), [other_box.to_vec()]);
    ask(&chain, http_request(&mine, "/v1/bash", Vec::new()));
    ask(&chain, http_request(&theirs, "/v1/bash", Vec::new()));
    assert_eq!(assigned(&chain, STRANGER).len(), 1);
    assert_eq!(assigned(&chain, other_box).len(), 1);
}

#[test]
fn a_serving_row_another_key_holds_under_a_boxs_name_is_never_elected() {
    let chain = chain();
    let named = box_service(&STRANGER);
    let impostor = [8u8; 32];
    let planted = crate::state::SERVING.key(&(named.clone(), impostor.to_vec()));
    chain
        .host(PROGRAM)
        .borrow_mut()
        .state
        .insert(planted, borsh::to_vec(&()).unwrap());
    assert!(serving(&chain, &named).is_empty());
    ask(&chain, http_request(&named, "/v1/bash", Vec::new()));
    let [unserved] = answers(&chain).try_into().unwrap();
    let refused = unserved.unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    assert!(
        refused.message.contains("box with the key"),
        "{}",
        refused.message
    );
    assert!(assigned(&chain, impostor).is_empty());
    serve(&chain, STRANGER, &[named.as_str()]).unwrap();
    assert_eq!(serving(&chain, &named), [STRANGER.to_vec()]);
}

#[test]
fn a_boxs_name_is_never_registered_and_a_near_miss_is_an_ordinary_name() {
    let chain = chain();
    let named = box_service(&STRANGER);
    let register = Op::Register {
        service: named.clone(),
    };
    assert_eq!(
        submit(&chain, OWNER, &register).unwrap_err().code,
        code::INVALID_INPUT
    );
    let short = format!("{BOX}{}", &named[BOX.len() + 1..]);
    assert!(!names_a_key(&short));
    let ordinary = Op::Register { service: short };
    submit(&chain, OWNER, &ordinary).unwrap();
}
