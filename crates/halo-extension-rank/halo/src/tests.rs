//! rank's placed code without a halo: what jev is asked, how its scores, refusals and token cap
//! read, how too long an ask is halved, and the ranking.
use abi::open::Later;
use abi::role::halo::http::Response;
use contract::{Asked, Candidate, Service, State, Wire};
use serde_json::{Map, Value, json};

use crate::jev::{Scoring, Unranked, Unscored, head, ranked, refused, scored, too_long};
use crate::taking::{key_in, state_of};

fn item(key: &str, name: &str, text: &str) -> Candidate {
    Candidate {
        key: key.into(),
        name: name.into(),
        text: text.into(),
    }
}

fn three(limit: u32) -> Asked {
    Asked {
        question: "which job ranks the board with jev?".into(),
        limit,
        items: vec![
            item("task/5", "Counter example · done", "live: counter"),
            item("task/448", "board_find: jev picks the jobs", ""),
            item("room \"9\"", "A job with no status", " "),
        ],
        ranker: "jev".into(),
        service: Service {
            wire: Wire::Jev,
            url: "https://jev.example/v1/systemone".into(),
            model: "jev-latest".into(),
            sealed: Vec::new(),
        },
    }
}

fn answered(status: u16, body: &str) -> Response {
    Response {
        status,
        headers: vec![("content-type".into(), "application/json".into())],
        body: body.as_bytes().to_vec(),
    }
}

fn scores(pairs: &[(u64, f64)]) -> Response {
    let answers: Map<String, Value> = pairs
        .iter()
        .map(|(key, p)| (key.to_string(), json!({"type": "noul", "noul": p})))
        .collect();
    let body = json!({"model": "jev-1.14.0", "answers": answers});
    answered(200, &body.to_string())
}

fn keys(asked: &Asked, response: &Response) -> Vec<String> {
    let scores = scored(&asked.items, response).unwrap();
    let found = ranked(asked, scores).found;
    found.iter().map(|one| one.read().unwrap().key).collect()
}

#[test]
fn jev_gets_one_noul_per_item_keyed_by_its_place_with_its_name_and_text_in_the_state() {
    let asked = three(2);
    let sent = super::jev::asked(&asked.question, &asked.items, "jev-latest");
    assert_eq!(sent["model"], "jev-latest");
    assert_eq!(
        sent["state"]["question"],
        "which job ranks the board with jev?"
    );
    assert_eq!(
        sent["state"]["items"],
        json!({
            "0": "Counter example · done · live: counter",
            "1": "board_find: jev picks the jobs",
            "2": "A job with no status",
        })
    );
    assert_eq!(
        sent["questions"]["1"],
        json!({"type": "noul", "instructions": "Is item 1 (state.items[\"1\"]) relevant to state.question?"})
    );
    let sent = head(&asked.service.url, "t0ken");
    assert_eq!(sent.target, "https://jev.example/v1/systemone");
    assert!(
        sent.headers
            .contains(&("authorization".into(), "Bearer t0ken".into()))
    );
}

#[test]
fn the_highest_scores_come_first_only_limit_of_them_and_equal_scores_keep_their_order() {
    let asked = three(2);
    let found = scored(&asked.items, &scores(&[(0, 0.2), (1, 0.97), (2, 0.5)])).unwrap();
    let answer = ranked(&asked, found);
    assert_eq!(answer.of, 3);
    let first = answer.found[0].read().unwrap();
    assert_eq!(
        (first.key.as_str(), first.name.as_str(), first.score),
        ("task/448", "board_find: jev picks the jobs", 0.97)
    );
    assert_eq!(
        keys(&asked, &scores(&[(0, 0.4), (1, 0.4), (2, 0.4)])),
        ["task/5", "task/448"]
    );
    assert_eq!(
        keys(&three(10), &scores(&[(0, 0.2), (1, 0.9), (2, 0.5)])),
        ["task/448", "room \"9\"", "task/5"]
    );
}

#[test]
fn an_item_jev_left_unscored_or_an_answer_with_no_scores_fails_the_ranking() {
    let asked = three(2);
    assert_eq!(
        scored(&asked.items, &scores(&[(0, 0.2), (1, 0.9)])),
        Err(Unscored::Failed(
            "jev answered no score for item room \"9\"".into()
        ))
    );
    let Err(Unscored::Failed(why)) = scored(&asked.items, &answered(200, "<html>")) else {
        panic!("a body that is no JSON fails")
    };
    assert!(why.starts_with("jev's answer is no JSON"), "{why}");
}

#[test]
fn jevs_refusal_is_said_in_its_own_words_and_its_token_cap_told_apart() {
    let echoed = json!({"detail": [{
        "type": "too_long",
        "msg": "Dictionary should have at most 255 items after validation, not 434",
        "input": {"005": "Counter example program + view"},
    }]});
    assert_eq!(
        refused(422, &echoed.to_string()),
        "jev answered 422: Dictionary should have at most 255 items after validation, not 434"
    );
    assert_eq!(
        refused(401, "{\"error\": \"no token\"}"),
        "jev answered 401: no token"
    );
    assert_eq!(refused(502, "<html>bad gateway</html>"), "jev answered 502");
    let past_its_caps = "{\"detail\":{\"error_type\":\"max_tokens_exceeded\"}}";
    assert!(too_long(past_its_caps));
    assert!(!too_long("{\"detail\":{\"error_type\":\"bad_model\"}}"));
    assert!(!too_long("{\"detail\": \"max_tokens_exceeded\"}"));
    let asked = three(2);
    assert_eq!(
        scored(&asked.items, &answered(400, past_its_caps)),
        Err(Unscored::TooLong(
            "jev answered 400: max_tokens_exceeded".into()
        ))
    );
}

#[test]
fn too_long_an_ask_is_asked_again_in_halves_until_one_item_is_still_too_long() {
    let too = || {
        Err(Unscored::TooLong(
            "jev answered 400: max_tokens_exceeded".into(),
        ))
    };
    let mut scoring = Scoring::new(5);
    let whole = scoring.next().unwrap();
    assert_eq!(whole, 0..5);
    scoring.heard(whole, too()).unwrap();
    let first = scoring.next().unwrap();
    assert_eq!(first, 0..2);
    scoring.heard(first, Ok(vec![0.1, 0.2])).unwrap();
    let rest = scoring.next().unwrap();
    assert_eq!(rest, 2..5);
    scoring.heard(rest, too()).unwrap();
    let (one, two) = (scoring.next().unwrap(), scoring.next().unwrap());
    assert_eq!((one.clone(), two.clone()), (2..3, 3..5));
    scoring.heard(one, Ok(vec![0.3])).unwrap();
    scoring.heard(two, Ok(vec![0.4, 0.5])).unwrap();
    assert!(scoring.next().is_none());
    assert_eq!(scoring.scores(), [0.1, 0.2, 0.3, 0.4, 0.5]);
    let mut single = Scoring::new(1);
    let only = single.next().unwrap();
    let refused = single.heard(only, too()).unwrap_err();
    assert_eq!(
        refused,
        Unranked::Failed("jev answered 400: max_tokens_exceeded".into())
    );
}

fn kept() -> rank::Kept {
    rank::Kept {
        node: vec![7; 32],
        url: "https://jev.example/v1/systemone".into(),
        model: "jev-latest".into(),
        sealed: vec![1],
        owner: 148,
        state: State::Waiting,
        wire: Later(Wire::Jev),
    }
}

fn sealed(ranker: &str, owner: u64, url: &str, key: &str) -> Vec<u8> {
    let sealed = json!({"ranker": ranker, "owner": owner, "url": url, "key": key});
    sealed.to_string().into_bytes()
}

#[test]
fn a_ranker_is_ready_only_by_a_seal_made_for_it_its_owner_and_its_url() {
    let url = "https://jev.example/v1/systemone";
    let opened = |bytes: Vec<u8>| state_of("jev", &kept(), Ok(bytes));
    assert_eq!(opened(sealed("jev", 148, url, "k")), State::Ready);
    let copied = [
        sealed("mine", 148, url, "k"),
        sealed("jev", 9, url, "k"),
        sealed("jev", 148, "https://elsewhere.example", "k"),
    ];
    let refused = "ranker jev's seal was made for another ranker, account or url";
    for theirs in copied {
        assert_eq!(opened(theirs), State::Failed(refused.into()));
    }
    assert_eq!(
        opened(sealed("jev", 148, url, " ")),
        State::Failed("ranker jev's key is empty".into())
    );
    assert_eq!(
        state_of("jev", &kept(), Err("no identity matched".into())),
        State::Failed("no identity matched".into())
    );
}

#[test]
fn a_bare_key_makes_no_ranker_ready_and_still_serves_one_made_ready_with_it() {
    assert_eq!(
        state_of("jev", &kept(), Ok(b"a bare key".to_vec())),
        State::Failed("ranker jev's seal holds no {ranker, owner, url, key}: seal it again".into())
    );
    assert_eq!(key_in("jev", b" key \n".to_vec()).as_deref(), Ok("key"));
    let whole = sealed("jev", 148, "https://jev.example/v1/systemone", "key");
    assert_eq!(key_in("jev", whole).as_deref(), Ok("key"));
}

#[test]
fn jev_refusing_the_key_is_told_apart_from_any_other_failure() {
    let asked = three(2);
    let no_token = "{\"error\": \"invalid token\"}";
    for status in [401, 403] {
        let why = format!("jev answered {status}: invalid token");
        assert_eq!(
            scored(&asked.items, &answered(status, no_token)),
            Err(Unscored::Refused(why.clone()))
        );
        let mut scoring = Scoring::new(3);
        let whole = scoring.next().unwrap();
        let heard = scoring.heard(whole, Err(Unscored::Refused(why.clone())));
        assert_eq!(heard, Err(Unranked::Refused(why)));
    }
    assert_eq!(
        scored(&asked.items, &answered(500, no_token)),
        Err(Unscored::Failed("jev answered 500: invalid token".into()))
    );
}
