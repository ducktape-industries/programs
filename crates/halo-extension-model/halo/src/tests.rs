use abi::role::halo::http::{Head, Method, Response};
use contract::{Attempt, Call, Delivery, End, Kind, Op, Report, State};
use halo_queue::Assigned;
use model_adapter_anthropic::ModelAdapterAnthropic as Anthropic;
use model_adapter_google::ModelAdapterGoogle as Google;
use model_adapter_openai::ModelAdapterOpenai as OpenAi;
use model_adapter_trait::{self as adapter, Adapter, Ask, Told};

use crate::accounts::{self, Account, Auth, Grant};
use crate::answer::{Asking, body_of, limited_report, windows};
use crate::kept;
use crate::opening;
use crate::reply::Replying;
use crate::sending::{headed, merged_into};
use crate::taking;
use crate::whom;

mod holding_nothing;
mod renewal;
mod showing;
mod signing_in;

fn attempt(call: u64) -> Attempt {
    let account = model::registered(&("anthropic".to_owned(), "a".to_owned()), Some(7));
    Attempt {
        call,
        turn: 1,
        account,
    }
}

fn periods<T: Adapter>(headers: &[(String, String)]) -> Vec<contract::UsageWindow> {
    windows(T::limits(headers.to_vec()))
}

fn reset_of<T: Adapter>(headers: &[(String, String)]) -> Option<u64> {
    contract::usage::refused_until(&periods::<T>(headers), 0)
}

fn grant(form: bool) -> Grant {
    Grant {
        header: "authorization".to_owned(),
        prefix: "Bearer ".to_owned(),
        access: "old".to_owned(),
        expires_at: 100_000,
        refresh: "r t".to_owned(),
        token_url: "https://auth.example/token".to_owned(),
        client_id: "client".to_owned(),
        scopes: vec!["a".to_owned(), "b".to_owned()],
        form,
        refused: None,
    }
}

fn head(target: &str, accept: &str) -> Head {
    Head {
        method: Method::Post,
        target: target.to_owned(),
        headers: vec![("Accept".to_owned(), accept.to_owned())],
    }
}

#[test]
fn a_limited_account_waits_for_its_spent_windows_reset_and_none_spent_names_no_reset() {
    let window = |name: &str, used: &str, reset: u64| {
        [
            (
                format!("anthropic-ratelimit-unified-{name}-utilization"),
                used.to_owned(),
            ),
            (
                format!("anthropic-ratelimit-unified-{name}-reset"),
                reset.to_string(),
            ),
        ]
    };
    let spent: Vec<(String, String)> =
        [window("5h", "1.0", 1_000), window("7d", "0.4", 9_000)].concat();
    assert_eq!(reset_of::<Anthropic>(&spent), Some(1_000_000));
    let unspent: Vec<(String, String)> = window("5h", "0.9", 1_000).to_vec();
    assert_eq!(reset_of::<Anthropic>(&unspent), None);
    let of_one_model: Vec<(String, String)> =
        [window("opus", "1.0", 5_000), window("7d", "0.4", 9_000)].concat();
    assert_eq!(reset_of::<Anthropic>(&of_one_model), Some(5_000_000));
    let both: Vec<(String, String)> = [spent, of_one_model].concat();
    assert_eq!(reset_of::<Anthropic>(&both), Some(1_000_000));
    assert_eq!(reset_of::<Anthropic>(&[]), None);
}

#[test]
fn a_grant_expires_a_minute_early() {
    let grant = grant(false);
    assert!(!accounts::expiring(&grant, 39_999));
    assert!(accounts::expiring(&grant, 40_000));
}

#[test]
fn a_late_refresh_may_replace_only_the_actual_grant_and_registration_it_started_on() {
    let from = grant(false);
    let id = attempt(1).account;
    let renewed = Grant {
        access: "other".into(),
        expires_at: from.expires_at - 1,
        ..from.clone()
    };
    let mut replaced = id.clone();
    replaced.number = None;
    let mut other = id.clone();
    other.provider = "openai".into();
    let applies = |now: &[(contract::Registered, Grant)]| accounts::still_held(now, &id, &from);
    assert!(applies(&[(id.clone(), from.clone())]));
    assert!(!applies(&[(id.clone(), renewed)]));
    assert!(!applies(&[(other, from.clone()), (replaced, from.clone())]));
    assert!(!applies(&[]));
}

fn model_host() -> program::ExecCtx {
    let mut chain = program::MockChain::default();
    let host = chain.seat_awaiting::<model::Model>(contract::PROGRAM);
    host.exec(chain.env(contract::PROGRAM))
}

#[test]
fn a_form_refresh_is_percent_encoded_and_a_json_one_is_an_object() {
    let (kind, body) = accounts::refresh_body(&grant(true));
    assert_eq!(kind, "application/x-www-form-urlencoded");
    let text = String::from_utf8(body).unwrap();
    assert_eq!(
        text,
        "grant_type=refresh_token&refresh_token=r%20t&client_id=client&scope=a%20b"
    );
    let (kind, body) = accounts::refresh_body(&grant(false));
    assert_eq!(kind, "application/json");
    let object: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(object["refresh_token"], "r t");
    assert_eq!(object["scope"], "a b");
}

#[test]
fn renewed_tokens_replace_the_access_and_keep_an_unsent_refresh() {
    let answered = br#"{"access_token":"new","expires_in":60}"#;
    let renewed = accounts::renewed(&grant(false), answered, 1_000).unwrap();
    assert_eq!(renewed.access, "new");
    assert_eq!(renewed.refresh, "r t");
    assert_eq!(renewed.expires_at, 61_000);
    let rotated = br#"{"access_token":"new","refresh_token":"next"}"#;
    let renewed = accounts::renewed(&grant(false), rotated, 0).unwrap();
    assert_eq!(renewed.refresh, "next");
    assert_eq!(renewed.expires_at, 3_600_000);
    assert!(accounts::renewed(&grant(false), b"no", 0).is_err());
}

#[test]
fn only_an_active_login_the_previous_node_used_can_continue() {
    let original = grant(false);
    let next = Grant {
        access: "current".into(),
        refresh: "changed".into(),
        expires_at: 200_000,
        ..original.clone()
    };
    assert_eq!(taking::continuing(&original, None, true, 1).unwrap(), None);
    assert_eq!(
        taking::continuing(&next, Some(&original), true, 1).unwrap(),
        None
    );
    let now = original.expires_at;
    assert_eq!(
        taking::continuing(&original, Some(&next), true, now).unwrap(),
        Some(&next)
    );
    assert!(taking::continuing(&original, Some(&next), false, now).is_err());
    assert!(taking::continuing(&original, None, true, now).is_err());
    assert!(taking::continuing(&original, Some(&next), true, next.expires_at).is_err());
    for unknown in [
        Grant {
            client_id: "other".into(),
            ..next.clone()
        },
        Grant {
            token_url: "https://different.example/token".into(),
            ..next.clone()
        },
        Grant {
            scopes: Vec::new(),
            ..next.clone()
        },
        Grant {
            access: String::new(),
            ..next.clone()
        },
        Grant {
            refused: Some("invalid_grant".to_owned()),
            ..next.clone()
        },
    ] {
        assert!(taking::continuing(&original, Some(&unknown), true, 1).is_err());
    }
}

#[test]
fn each_account_keeps_its_grant_in_a_secret_of_its_own() {
    assert_eq!(accounts::former_secret("claude-1"), "grant-claude-1");
    assert_eq!(accounts::former_secret("a@b.c_d"), "grant-a_40b_2ec_5fd");
    assert_ne!(
        accounts::former_secret("a_40"),
        accounts::former_secret("a@")
    );
    let ctx = model_host();
    let key = |provider: &str, number| {
        let mut entry = account(provider, "team");
        entry.registration = number;
        accounts::grant_secret(&ctx, &entry.registered())
    };
    assert_ne!(key("anthropic", None), key("openai", None));
    assert_ne!(key("anthropic", Some(1)), key("anthropic", Some(2)));
    assert_ne!(key("anthropic", Some(1)), key("anthropic", None));
    let seeded = grant(false);
    let refreshed = Grant {
        access: "new".to_owned(),
        expires_at: 200_000,
        ..grant(false)
    };
    assert_eq!(accounts::current(seeded.clone(), None), seeded);
    let kept = accounts::current(seeded.clone(), Some(refreshed.clone()));
    assert_eq!(kept, refreshed);
    let reseeded = Grant {
        expires_at: 300_000,
        ..grant(false)
    };
    assert_eq!(
        accounts::current(reseeded.clone(), Some(refreshed)),
        reseeded
    );
}

#[test]
fn a_token_refusal_is_told_in_the_providers_words_and_not_its_json() {
    let url = "https://auth.example/token";
    for (answered, words) in [
        (
            r#"{"type":"error","error":{"type":"invalid_request_error","message":"Invalid code"}}"#,
            "Invalid code",
        ),
        (
            r#"{"error":"invalid_grant","error_description":"The code has expired"}"#,
            "The code has expired",
        ),
        (r#"{"error":"invalid_grant"}"#, "invalid_grant"),
        ("<html><title>Bad gateway</title></html>", "Bad gateway"),
        ("busy", "busy"),
    ] {
        let said = accounts::refusal(url, 400, answered.as_bytes());
        assert_eq!(said, format!("{url} answered 400: {words}"));
    }
}

#[test]
fn a_refused_refresh_is_kept_on_its_grant_and_never_due_again() {
    let answered = br#"{"error":"invalid_grant"}"#;
    let refused = accounts::answered_refresh(&grant(false), 400, answered, 0).unwrap();
    let why = refused.refused.clone().unwrap();
    assert!(why.starts_with("https://auth.example/token answered 400: "));
    assert!(why.contains("invalid_grant"));
    assert_eq!(refused.refresh, "r t");
    assert!(accounts::due(&grant(false), 40_000));
    assert!(!accounts::due(&refused, 40_000));
    assert!(accounts::answered_refresh(&grant(false), 503, b"busy", 0).is_err());
    let tokens = br#"{"access_token":"new","refresh_token":"next"}"#;
    let again = accounts::answered_refresh(&refused, 200, tokens, 0).unwrap();
    assert_eq!(again.refused, None);
}

#[test]
fn a_refusal_of_the_kept_grant_stands_until_a_newer_sign_in() {
    let kept = grant(false);
    let refused = Grant {
        refused: Some("refused".to_owned()),
        ..grant(false)
    };
    let read = accounts::current(kept.clone(), Some(refused.clone()));
    assert_eq!(read, refused);
    let signed_in = Grant {
        access: "fresh".to_owned(),
        expires_at: 200_000,
        ..grant(false)
    };
    assert_eq!(
        accounts::current(signed_in.clone(), Some(refused)),
        signed_in
    );
}

#[test]
fn a_call_reads_its_grant_and_never_refreshes_it() {
    let granted = |grant: Grant| Account {
        auth: Auth::Grant(grant),
        ..account("anthropic", "login")
    };
    let sent = accounts::reached(&granted(grant(false)), 99_999);
    let bearer = ("authorization".to_owned(), "Bearer old".to_owned());
    assert_eq!(sent, accounts::Reached::Credential(vec![bearer]));
    let expired = accounts::reached(&granted(grant(false)), 100_000);
    assert!(matches!(expired, accounts::Reached::Expired(why) if why.contains("login")));
    let refused = Grant {
        refused: Some("invalid_grant".to_owned()),
        ..grant(false)
    };
    let read = accounts::reached(&granted(refused), 0);
    assert_eq!(read, accounts::Reached::Refused("invalid_grant".to_owned()));
}

#[test]
fn the_accounts_secret_reads_as_model_accounts_json() {
    let text = r#"[{"name":"a","service":"anthropic.models","base":"https://x",
        "auth":{"grant":{"header":"authorization","prefix":"Bearer ","access":"t",
        "expires_at":5,"refresh":"r","token_url":"https://x/t","client_id":"c"}}}]"#;
    let read: Vec<Account> = serde_json::from_str(text).unwrap();
    let Auth::Grant(grant) = &read[0].auth else {
        panic!("not a grant");
    };
    assert!(!grant.form);
    assert!(grant.scopes.is_empty());
}

#[test]
fn a_credential_header_joins_one_already_asked() {
    let asked = vec![("Anthropic-Beta".to_owned(), "x".to_owned())];
    let added = vec![
        ("anthropic-beta".to_owned(), "y".to_owned()),
        ("authorization".to_owned(), "Bearer t".to_owned()),
    ];
    let merged = merged_into(asked, added);
    assert_eq!(merged[0].1, "x, y");
    assert_eq!(merged[1].0, "authorization");
}

#[test]
fn what_an_adapter_writes_never_stands_where_its_account_or_its_server_is_named() {
    let keyed = account("anthropic", "team");
    let call = |path: adapter::Path, header: &str| adapter::Call {
        method: Method::Post,
        path,
        headers: vec![(header.to_owned(), "written".to_owned())],
        body: Vec::new(),
        streams: true,
    };
    let messages = || adapter::Path::OfBase("/v1/messages".to_owned());
    let goes_as = |account: &Account, call: &adapter::Call| {
        let accounts::Reached::Credential(shown) = accounts::reached(account, 0) else {
            panic!("an account in use shows what it holds");
        };
        headed(account, call, shown)
    };
    let goes = |call: &adapter::Call| goes_as(&keyed, call);
    let head = goes(&call(messages(), "anthropic-version")).unwrap();
    assert_eq!(head.target, "https://api.anthropic.com/v1/messages");
    let went: Vec<(&str, &str)> = (head.headers.iter())
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    assert_eq!(
        went,
        [
            ("anthropic-version", "written"),
            ("accept-encoding", "identity"),
            ("x-api-key", "team"),
        ]
    );
    let of_model = ["Host", "Accept-Encoding", "X-Api-Key"];
    let where_a_request_ends = ["Content-Length", "Transfer-Encoding", "Connection"];
    for header in of_model.into_iter().chain(where_a_request_ends) {
        let why = goes(&call(messages(), header)).unwrap_err();
        assert!(why.contains(header), "{why}");
        let signed_in_by_a_way_that_writes_it = Account {
            headers: vec![(header.to_owned(), "written".to_owned())],
            ..keyed.clone()
        };
        let version = call(messages(), "anthropic-version");
        let why = goes_as(&signed_in_by_a_way_that_writes_it, &version).unwrap_err();
        assert!(why.contains(header), "{why}");
    }
    for header in ["Host", "Content-Length"] {
        let shown_there = Account {
            auth: Auth::Key {
                header: header.to_owned(),
                value: "team".to_owned(),
            },
            ..keyed.clone()
        };
        let why = goes_as(&shown_there, &call(messages(), "anthropic-version")).unwrap_err();
        assert!(why.contains(header), "{why}");
    }
    let elsewhere = adapter::Path::OfBase("@evil.example/v1/messages".to_owned());
    assert!(goes(&call(elsewhere, "anthropic-version")).is_err());
}

#[test]
fn an_account_that_holds_nothing_is_made_of_what_the_chain_says_of_it_alone() {
    let added = |kind: Kind| -> model::Kept {
        let row = (
            vec![7_u8; 32],
            "http://127.0.0.1:9009",
            kind,
            1_u64,
            State::Waiting,
        );
        abi::decode(&abi::encode(&row)).unwrap()
    };
    let id = model::registered(&("llamacpp".to_owned(), "gpu".to_owned()), Some(4));
    let account = taking::unsealed(&id, &added(Kind::None)).unwrap();
    assert_eq!(
        (account.registered(), &account.auth),
        (id.clone(), &Auth::None)
    );
    assert_eq!(account.base, "http://127.0.0.1:9009");
    let shown = accounts::reached(&account, 0);
    assert_eq!(shown, accounts::Reached::Credential(Vec::new()));
    assert!(
        taking::unsealed(&id, &added(Kind::Key)).is_err(),
        "a key is sealed"
    );
}

#[test]
fn an_ask_reads_its_path_and_accept() {
    let body = br#"{"model":"m","max_tokens":8,"messages":[]}"#;
    let turn = head("/turn", "text/event-stream");
    let asking = Asking::of(&turn, body).unwrap();
    assert_eq!(asking.ask, Ask::Turn);
    assert!(asking.events);
    let elsewhere = Asking::of(&head("/v1/else", "*/*"), body);
    assert!(elsewhere.is_err());
}

#[test]
fn an_ask_for_a_tool_this_build_was_not_built_for_is_refused_by_its_name() {
    let body = br#"{"model":"m","max_tokens":8,"messages":[],"server_tools":["code_run"]}"#;
    let turn = head("/turn", "text/event-stream");
    let Err(failure) = Asking::of(&turn, body) else {
        panic!("a tool nobody runs here was taken as asked");
    };
    assert_eq!(failure.class, model_wire::Class::Wire);
    assert!(
        failure.message.contains("`code_run`"),
        "{}",
        failure.message
    );
}

fn account(provider: &str, name: &str) -> Account {
    let base = match provider {
        "openai" => "https://api.openai.com",
        _ => "https://api.anthropic.com",
    };
    Account {
        registration: None,
        name: name.to_owned(),
        provider: provider.to_owned(),
        base: base.to_owned(),
        auth: Auth::Key {
            header: "x-api-key".to_owned(),
            value: name.to_owned(),
        },
        headers: Vec::new(),
    }
}

fn sealed(provider: &str, name: &str) -> contract::Sealed {
    contract::Sealed {
        provider: provider.to_owned(),
        name: name.to_owned(),
        owner: 1,
        sealed: Vec::new(),
    }
}

#[test]
fn a_taken_account_replaces_the_one_it_names_and_one_the_chain_dropped_leaves() {
    let kept = vec![account("anthropic", "team"), account("openai", "team")];
    let renewed = Account {
        headers: vec![("anthropic-beta".to_owned(), "renewed".to_owned())],
        ..account("anthropic", "team")
    };
    let merged = taking::merged(kept.clone(), renewed.clone());
    assert_eq!(merged, vec![account("openai", "team"), renewed]);
    let on_node = [("openai".to_owned(), "team".to_owned())];
    let (left, gone) = taking::reconciled(kept, &on_node);
    assert_eq!(left, vec![account("openai", "team")]);
    assert_eq!(gone, vec![account("anthropic", "team")]);
}

#[test]
fn a_node_reads_its_accounts_past_what_an_earlier_build_kept_for_a_program_it_ran() {
    let team = account("anthropic", "team");
    let kept = serde_json::json!([
        { "name": "plan", "service": "gone", "base": "https://gone.example", "auth": { "kept": { "seat": "5ea7" } } },
        team,
    ]);
    assert_eq!(accounts::read(kept.to_string().as_bytes()), Ok(vec![team]));
    let odd = serde_json::json!([{ "name": "plan", "base": "https://gone.example", "auth": { "key": "s3cret" } }]);
    let why = accounts::read(odd.to_string().as_bytes()).unwrap_err();
    assert!(!why.contains("s3cret"), "{why}");
}

#[test]
fn an_account_an_earlier_build_kept_under_another_word_is_the_one_added_here_at_its_server() {
    let as_kept = |word: &str, base: &str| Account {
        provider: word.to_owned(),
        base: base.to_owned(),
        ..account("anthropic", "team")
    };
    let at = "https://api.anthropic.com";
    let added = |provider: &str, base: &str| {
        let row = (vec![7_u8; 32], base, Kind::Key, 1_u64, State::Ready);
        let key = (provider.to_owned(), "team".to_owned());
        (key, abi::decode(&abi::encode(&row)).unwrap())
    };
    let here = [
        added("openai", "https://api.openai.com/v1"),
        added("anthropic", at),
    ];
    for word in ["", "anthropic.models", "anthropic"] {
        let read = accounts::as_added(vec![as_kept(word, at)], &here);
        assert_eq!(read, [account("anthropic", "team")], "{word:?}");
    }
    let elsewhere = as_kept("anthropic.models", "https://api.anthropic.com.example");
    let read = accounts::as_added(vec![elsewhere.clone()], &here);
    assert_eq!(
        read,
        [elsewhere],
        "an account of the name at another server is another"
    );
}

#[test]
fn an_unanswered_follow_finishes_inherited_and_new_checks_but_not_replacements() {
    let node = vec![7; 32];
    let key = |provider: &str| (provider.to_owned(), "team".to_owned());
    let waiting = |provider: &str| model::WAITING.key(&(node.clone(), key(provider)));
    let on = |provider: &str| model::ON_NODE.key(&(node.clone(), key(provider)));
    let following = taking::following("model", &node);
    let covered = |raw: &[u8]| following.prefixes.iter().any(|p| raw.starts_with(p));
    assert!(covered(&waiting("anthropic")) && covered(&on("openai")));
    let elsewhere = model::WAITING.key(&(vec![8; 32], key("anthropic")));
    assert!(!covered(&elsewhere));
    let block = vec![
        (waiting("anthropic"), None),
        (on("anthropic"), Some(Vec::new())),
        (on("openai"), Some(Vec::new())),
        (waiting("openai"), Some(Vec::new())),
        (elsewhere, Some(Vec::new())),
    ];
    let written = taking::written_here(&node, &block).unwrap();
    let both = std::collections::BTreeSet::from([key("anthropic"), key("openai")]);
    assert_eq!(written, both);
    let added_at_10 = || model::Generation {
        number: 1,
        added: 10,
    };
    let old = model::registered(&key("anthropic"), None);
    let new = model::registered(&key("openai"), Some(1));
    let left = |name: &str, verified, version, height| {
        taking::unchecked(&key(name), verified, version, height)
    };
    assert_eq!(left("anthropic", false, None, 9), Some(old));
    assert_eq!(left("openai", false, Some(added_at_10()), 9), None);
    assert_eq!(left("openai", false, Some(added_at_10()), 10), Some(new));
    assert_eq!(left("anthropic", true, None, 10), None);
}

fn owned(owner: u64, account: Account) -> Vec<u8> {
    serde_json::to_vec(&accounts::Owned { owner, account }).unwrap()
}

#[test]
fn a_sealed_account_is_taken_only_as_the_provider_and_name_it_was_added_as_and_from_its_owner() {
    const AT: &str = "https://api.anthropic.com";
    let checked =
        |name: &str, opened: &[u8]| taking::checked(&sealed("anthropic", name), AT, opened);
    let opened = owned(1, account("anthropic", "team"));
    assert_eq!(checked("team", &opened), Ok(account("anthropic", "team")));
    let unnamed = Account {
        provider: String::new(),
        ..account("anthropic", "team")
    };
    let named = checked("team", &owned(1, unnamed));
    assert_eq!(
        named,
        Ok(account("anthropic", "team")),
        "the chain names its provider"
    );
    let mine = "https://api.anthropic.com.example";
    let moved = taking::checked(&sealed("anthropic", "team"), mine, &opened);
    assert!(
        moved.unwrap_err().contains(mine),
        "its key goes to one server alone"
    );
    let elsewhere = checked("other", &opened).unwrap_err();
    assert!(elsewhere.contains("not anthropic other"), "{elsewhere}");
    let anothers = checked("team", &owned(2, account("anthropic", "team")));
    assert!(anothers.unwrap_err().contains("not account 1's"));
    let unowned = serde_json::to_vec(&account("anthropic", "team")).unwrap();
    assert!(checked("team", &unowned).unwrap_err().contains("owner"));
    let garbled = checked("team", b"{").unwrap_err();
    assert!(garbled.contains("not an account"), "{garbled}");
    assert!(accounts::lapses(400) && accounts::lapses(401));
    assert!(!accounts::lapses(500) && !accounts::lapses(429));
}

#[test]
fn no_reason_said_on_chain_quotes_the_secret_it_is_about() {
    const KEY: &str = "sk-ant-secret";
    const AT: &str = "https://api.anthropic.com";
    let told = |opened: &[u8]| taking::checked(&sealed("anthropic", "team"), AT, opened);
    for by_hand in [
        r#""sk-ant-secret""#,
        r#"{"owner":"sk-ant-secret"}"#,
        r#"{"owner":1,"name":"team","service":"anthropic","base":"https://api.anthropic.com","auth":"sk-ant-secret"}"#,
        r#"{"owner":1,"name":"team","service":"anthropic","base":"https://api.anthropic.com","auth":{"key":"sk-ant-secret"}}"#,
        r#"{"owner":1,"name":"sk-ant-secret","service":"anthropic","base":"https://api.anthropic.com","auth":"none"}"#,
        r#"{"owner":1,"name":"team","service":"anthropic","base":"https://sk-ant-secret.example","auth":"none"}"#,
    ] {
        let why = told(by_hand.as_bytes()).unwrap_err();
        assert!(!why.contains(KEY), "{by_hand}: {why}");
    }
    for status in [200, 201] {
        for answered in [
            r#""sk-ant-secret""#,
            r#"{"access_token":["sk-ant-secret"]}"#,
            r#"{"access_token":"a","expires_in":"sk-ant-secret"}"#,
        ] {
            let refreshed =
                accounts::answered_refresh(&grant(false), status, answered.as_bytes(), 0);
            let why = refreshed.unwrap_err().message;
            assert!(!why.contains(KEY), "{status} {answered}: {why}");
        }
    }
}

#[test]
fn an_adapter_is_told_whether_the_account_is_a_login() {
    assert!(!account("anthropic", "key").as_asked().signed_in);
    let login = Account {
        auth: Auth::Grant(grant(false)),
        ..account("anthropic", "login")
    };
    assert!(login.as_asked().signed_in);
}

#[test]
fn a_turn_answered_whole_carries_every_folded_event() {
    let mut whole = Replying::new(attempt(7), false);
    whole.event("event: delta\ndata: {\"a\":1}\n\n");
    whole.event("event: reply\ndata: {\"b\":2}\n\n");
    let ended = Response {
        status: 200,
        headers: vec![("content-type".to_owned(), "text/event-stream".to_owned())],
        body: Vec::new(),
    };
    let answered = whole.whole(ended);
    let body = String::from_utf8(answered.body).unwrap();
    assert_eq!(
        body,
        "event: delta\ndata: {\"a\":1}\n\nevent: reply\ndata: {\"b\":2}\n\n"
    );
    assert_eq!(answered.status, 200);

    let mut streamed = Replying::new(attempt(8), true);
    streamed.event("event: reply\ndata: {}\n\n");
    let read = Response {
        status: 200,
        headers: Vec::new(),
        body: b"{}".to_vec(),
    };
    assert_eq!(streamed.whole(read).body, b"{}".to_vec());
}

fn drawn(said: Vec<model_wire::Block>) -> model_wire::Event {
    model_wire::Event::Reply(model_wire::Reply {
        model: "gpt-test".to_owned(),
        lane: model_wire::Lane::of("openai", "gpt-test"),
        said,
        stop: model_wire::Stop::EndTurn,
        usage: model_wire::Usage::default(),
        prompt: None,
        context: None,
        stop_details: None,
    })
}

fn picture(data: String) -> model_wire::Block {
    model_wire::Block::Image {
        media: "image/png".to_owned(),
        data,
        revised_prompt: "a duck".to_owned(),
    }
}

#[test]
fn a_drawn_image_is_asked_as_chunk_blobs_and_said_as_their_ids_and_every_other_block_as_it_was() {
    use base64::Engine as _;
    let png = vec![7u8; files::CHUNK_SIZE as usize + 3];
    let data = base64::engine::general_purpose::STANDARD.encode(&png);
    let words = model_wire::Block::Text {
        text: "here".to_owned(),
        citations: Vec::new(),
    };
    let undrawn = model_wire::Block::Undrawn {
        class: model_wire::Class::Refused,
        message: "moderation_blocked: no".to_owned(),
    };
    let reply = drawn(vec![undrawn.clone(), picture(data), words.clone()]);
    let drawing = kept::drawing(&reply).unwrap();
    let asked: Vec<(&str, usize)> = (drawing.ask.blobs.iter())
        .map(|(kind, bytes)| (kind.as_str(), bytes.len()))
        .collect();
    let chunk = files::CHUNK_SIZE as usize;
    assert_eq!(asked, vec![(files::CHUNK, chunk), (files::CHUNK, 3)]);
    let ids = vec![abi::BlobId::Sha256([1; 32]), abi::BlobId::Sha256([2; 32])];
    let said = kept::named(reply, drawing, ids);
    let image = model_wire::Block::Kept {
        media: "image/png".to_owned(),
        chunks: vec![abi::hex(&[1; 32]), abi::hex(&[2; 32])],
        size: png.len() as u64,
        revised_prompt: "a duck".to_owned(),
    };
    assert_eq!(said, drawn(vec![undrawn, image, words]));
    let opened = model_wire::Event::Block {
        index: 0,
        block: picture(String::new()),
    };
    let opened_kept = model_wire::Event::Block {
        index: 0,
        block: model_wire::Block::Kept {
            media: "image/png".to_owned(),
            chunks: Vec::new(),
            size: 0,
            revised_prompt: "a duck".to_owned(),
        },
    };
    let drawing = kept::drawing(&opened).unwrap();
    assert!(drawing.ask.blobs.is_empty());
    assert_eq!(kept::named(opened, drawing, Vec::new()), opened_kept);
    let ended = model_wire::Event::End { index: 0 };
    let drawing = kept::drawing(&ended).unwrap();
    assert_eq!(kept::named(ended.clone(), drawing, Vec::new()), ended);
}

#[test]
fn an_image_this_node_cannot_read_or_whose_ids_miss_its_chunks_ends_the_turn_saying_why() {
    use base64::Engine as _;
    let unread = model_wire::Event::Block {
        index: 0,
        block: picture("not base64!".to_owned()),
    };
    let Err(why) = kept::drawing(&unread) else {
        panic!("an unread image is refused")
    };
    assert!(why.contains("not base64"), "{why}");
    let data = base64::engine::general_purpose::STANDARD.encode(b"png");
    let reply = drawn(vec![picture(data)]);
    let drawing = kept::drawing(&reply).unwrap();
    let model_wire::Event::Failed(failure) = kept::named(reply, drawing, Vec::new()) else {
        panic!("ids that miss the chunks fail the turn")
    };
    assert_eq!(failure.class, model_wire::Class::Wire);
    let said = "answered 0 chunk ids for the 1 chunks";
    assert!(failure.message.contains(said), "{}", failure.message);
}

fn part(body: &[u8]) -> abi::Blob {
    abi::Blob {
        kind: "part".to_owned(),
        body: body.to_vec(),
    }
}

#[test]
fn a_calls_body_is_its_parts_read_joined_in_order() {
    let parts = [abi::BlobId::Sha256([1; 32]), abi::BlobId::Sha256([2; 32])];
    let read = vec![Some(part(b"{\"a\":")), Some(part(b"1}"))];
    assert_eq!(body_of(&parts, read).unwrap(), b"{\"a\":1}");
}

#[test]
fn a_part_its_node_holds_not_fails_the_body_naming_it() {
    let parts = [abi::BlobId::Sha256([1; 32]), abi::BlobId::Sha256([2; 32])];
    let unheld = body_of(&parts, vec![Some(part(b"a")), None]).unwrap_err();
    assert!(unheld.contains(&abi::hex(&[2; 32])), "{unheld}");
}

fn login(base: &str) -> Account {
    Account {
        registration: None,
        name: "team".to_owned(),
        provider: "anthropic".to_owned(),
        base: base.to_owned(),
        auth: Auth::Grant(grant(false)),
        headers: Vec::new(),
    }
}

#[test]
fn a_logins_usage_is_its_windows_or_why_none_was_read() {
    use contract::Reading;
    let week = adapter::Window {
        name: "seven_day".to_owned(),
        used: 250_000,
        reset: 9_000,
    };
    let read = |told| crate::usage::read_as("anthropic", told);
    let Reading::Windows(windows) = read(Told::Usage(vec![week])) else {
        panic!("a login's limits are its usage");
    };
    assert_eq!((windows[0].used, windows[0].reset), (250_000, 9_000));
    let failure = adapter::Failure::new(model_wire::Class::Wire, "it named no limit");
    let failed = read(adapter::failed(&failure));
    assert_eq!(failed, Reading::Unread("it named no limit".to_owned()));
    let refused = read(Told::Refused("revoked".to_owned()));
    assert_eq!(refused, Reading::Unread("revoked".to_owned()));
    let another = read(Told::Login("a@example.org".to_owned()));
    assert!(matches!(another, Reading::Unread(_)), "{another:?}");
}

fn sealed_for(program: &str, key: [u8; 32], value: &[u8]) -> Vec<u8> {
    let seeds = delivery::Seeds {
        ephemeral: [3; 32],
        file_key: [4; delivery::FILE_KEY],
        nonce: [5; delivery::PAYLOAD_NONCE],
    };
    let plain = abi::encode(&(program.to_owned(), value.to_vec()));
    delivery::seal(delivery::node_recipient(&key).unwrap(), &seeds, &plain).unwrap()
}

#[test]
fn a_shot_sealed_to_the_opener_key_opens_with_its_seed_naming_whom_it_was_sealed_for() {
    let seed = [11; 32];
    let key = opening::key_of(&seed);
    let shot = abi::encode(&(b"bound".to_vec(), b"png".to_vec()));
    let file = sealed_for("model", key, &shot);
    assert_eq!(
        opening::shot(&seed, &file),
        Ok(("model".to_owned(), b"bound".to_vec(), b"png".to_vec()))
    );
    let rotated = opening::shot(&[12; 32], &file).unwrap_err();
    assert!(rotated.contains("take it again"), "{rotated}");
    let elsewhere = sealed_for("workspace", key, &shot);
    assert_eq!(opening::shot(&seed, &elsewhere).unwrap().0, "workspace");
}

#[test]
fn a_shot_is_this_programs_under_the_id_it_runs_as_or_a_name_a_rename_moved_it_from() {
    assert!(opening::for_me("owner/model", "owner/model", None));
    assert!(opening::for_me("owner/model", "model", Some("owner/model")));
    assert!(!opening::for_me(
        "owner/model",
        "workspace",
        Some("workspace")
    ));
    assert!(!opening::for_me("owner/model", "gone", None));
}

#[test]
fn every_follow_a_refused_run_left_is_worked_again_as_the_change_it_was_handed() {
    use abi::role::halo::Event;
    let began = |event: Event| {
        let host = program::MockHost::placed();
        let exec = host.exec(program::MockHost::env(contract::PROGRAM));
        let _step = program::awaiting::start::<crate::ModelHalo>(exec, &abi::encode(&event));
        host.take_calls().len()
    };
    for id in [0, taking::FOLLOWED, opening::FOLLOWED, whom::FOLLOWED] {
        let changed = began(Event::Changed {
            id,
            since: 1,
            height: 2,
            writes: Vec::new(),
        });
        let unanswered = began(Event::Unanswered {
            id,
            since: 1,
            height: 2,
            why: "refused".to_owned(),
            writes: Vec::new(),
        });
        assert_eq!((id, changed, unanswered), (id, 1, 1));
    }
}

#[test]
fn a_sealed_opener_is_kept_only_as_the_seed_of_the_key_its_row_names() {
    let seed = [11; 32];
    let key = opening::key_of(&seed);
    assert_eq!(opening::seed_of(key, &seed), Some(seed));
    assert_eq!(opening::seed_of(key, &[12; 32]), None, "another key's");
    assert_eq!(opening::seed_of(key, &seed[..31]), None, "no seed at all");
}

#[test]
fn a_seed_kept_from_before_another_key_was_drawn_is_not_the_opener_now() {
    let seed = [11; 32];
    let named = Some(opening::key_of(&seed));
    assert_eq!(opening::current(Some(seed), named), Some(seed));
    assert_eq!(opening::current(Some(seed), Some([1; 32])), None);
    assert_eq!(opening::current(Some(seed), None), None);
    assert_eq!(opening::current(None, named), None);
}

#[test]
fn the_secret_goes_on_to_each_other_node_whose_row_names_another_key_or_none() {
    let key = [1; 32];
    let (me, holds, stale, none) = (vec![9; 32], vec![2; 32], vec![3; 32], vec![4; 32]);
    let row = |key: [u8; 32]| model::SealedOpener {
        key,
        sealed: Vec::new(),
    };
    let on_node = [&stale, &holds, &none, &stale, &me].map(|node| node.clone());
    let given = [(holds.clone(), row(key)), (stale.clone(), row([7; 32]))];
    assert_eq!(
        opening::unopened(&me, key, &on_node, &given),
        [stale, none],
        "each node once, never this one"
    );
}

#[test]
fn a_stream_ends_at_the_last_landed_page_not_the_last_read_event() {
    let mut replying = Replying::new(attempt(3), true);
    let page = u64::from(abi::role::halo::MAX_PAGE);
    for _ in 0..=page {
        replying.event("data: {}\n\n");
    }
    for (first, through) in [(0, page), (page, page + 1)] {
        let (op, sent) = replying.batch().unwrap();
        let Op::Report {
            report: Report::Events(events),
            ..
        } = op
        else {
            panic!()
        };
        assert_eq!(events.first().unwrap().seq, first);
        assert_eq!(events.last().unwrap().seq + 1, through);
        assert_eq!(sent, through);
        let end = replying.broken(End::Cut("cut".into()));
        assert!(
            matches!(end, Op::Report { report: Report::End { events, .. }, .. } if events == first)
        );
        replying.landed_through(sent);
    }
    assert!(replying.batch().is_none());
}

#[test]
fn a_broken_reply_names_only_the_events_that_landed() {
    let mut replying = Replying::new(attempt(3), true);
    assert!(replying.batch().is_none());
    replying.event("event: a\ndata: {}\n\n");
    replying.event("event: b\ndata: {}\n\n");
    let (batch, through) = replying.batch().unwrap();
    assert_eq!(through, 2);
    let Op::Report {
        report: Report::Events(events),
        ..
    } = batch
    else {
        panic!("a batch is an Events op");
    };
    let seqs: Vec<u64> = events.iter().map(|event| event.seq).collect();
    assert_eq!(seqs, vec![0, 1]);
    replying.event("event: c\ndata: {}\n\n");
    let Op::Report {
        report: Report::End { events, .. },
        ..
    } = replying.broken(End::Cut("cut".to_owned()))
    else {
        panic!("an end is an End op");
    };
    assert_eq!(events, 0);
    replying.landed_through(through);
    let Op::Report {
        attempt: sent,
        report: Report::End { events, .. },
    } = replying.broken(End::Cut("cut".to_owned()))
    else {
        panic!("an end is an End op");
    };
    assert_eq!((sent, events), (attempt(3), 2));
}

#[test]
fn a_finished_reply_ends_with_its_last_events_before_any_of_them_lands() {
    let mut replying = Replying::new(attempt(3), true);
    replying.event("event: a\ndata: {}\n\n");
    let (_, first) = replying.batch().unwrap();
    replying.event("event: b\ndata: {}\n\n");
    replying.event("event: c\ndata: {}\n\n");
    let response = Response {
        status: 200,
        headers: Vec::new(),
        body: Vec::new(),
    };
    let (before, end) = replying.completed(&response);
    assert_eq!((first, before.len()), (1, 0));
    let Op::Report {
        report:
            Report::Completed {
                last,
                events,
                output,
                ..
            },
        ..
    } = end
    else {
        panic!("a whole answer ends in a Completed op");
    };
    let seqs: Vec<u64> = last.iter().map(|event| event.seq).collect();
    assert_eq!((seqs, events), (vec![1, 2], 3));
    assert_eq!(output, abi::encode(&response));
    let refused = Err(program::invalid("refused"));
    let landed = [(Ok(Vec::new()), 1), (refused, 3)];
    assert!(replying.landed_in_order(landed).is_err());
    let cut = replying.broken(End::Cut("refused".to_owned()));
    assert!(
        matches!(cut, Op::Report { report: Report::End { events, .. }, .. } if events == 1),
        "a cut stops at the first events that did not land"
    );
}

#[test]
fn more_last_events_than_one_op_takes_land_a_page_at_a_time_and_the_rest_with_the_end() {
    let mut replying = Replying::new(attempt(3), true);
    let page = u64::from(abi::role::halo::MAX_PAGE);
    for _ in 0..=page {
        replying.event("data: {}\n\n");
    }
    let response = Response {
        status: 200,
        headers: Vec::new(),
        body: Vec::new(),
    };
    let (before, end) = replying.completed(&response);
    let through: Vec<u64> = before.iter().map(|(_, through)| *through).collect();
    assert_eq!(through, vec![page]);
    assert!(
        matches!(end, Op::Report { report: Report::Completed { last, events, .. }, .. }
            if last.len() == 1 && events == page + 1)
    );
}

fn call(id: u64, node: u8) -> Call {
    Call {
        id,
        requester: "harness".into(),
        ask: Vec::new(),
        node: vec![node; 32],
        delivery: Delivery::Whole,
        assigned: 1,
    }
}

#[test]
fn a_halo_ends_only_the_calls_still_named_to_its_node() {
    let refused = |row| (row, "refused".to_owned());
    let assigned = Assigned {
        due: vec![call(1, 7), call(2, 9)],
        left: vec![call(3, 7), call(4, 9)],
        refused: vec![refused(call(5, 7)), refused(call(6, 9))],
    };
    let here = crate::named_to(&[7; 32], assigned);
    let ids = |rows: &[Call]| rows.iter().map(|row| row.id).collect::<Vec<u64>>();
    assert_eq!(ids(&here.due), [1]);
    assert_eq!(ids(&here.left), [3]);
    assert_eq!(here.refused, [refused(call(5, 7))]);
}

#[test]
fn readiness_requires_the_actual_kind_and_registration() {
    let mut entry = login("https://api.anthropic.com");
    let mut id = entry.registered();
    assert!(taking::verified(&entry, &id, Kind::Grant).is_ok());
    assert!(taking::verified(&entry, &id, Kind::Key).is_err());
    entry.registration = Some(1);
    assert!(taking::verified(&entry, &id, Kind::Grant).is_err());
    id.number = Some(1);
    assert!(taking::verified(&entry, &id, Kind::Grant).is_ok());
    let api_key = account("anthropic", "team");
    let id = api_key.registered();
    assert!(taking::verified(&api_key, &id, Kind::Grant).is_err());
    assert!(taking::verified(&api_key, &id, Kind::Key).is_ok());
}

#[test]
fn only_a_known_account_period_is_global_and_seconds_become_milliseconds() {
    let headers = [
        ("X-Codex-Primary-Used-Percent".into(), "2.5".into()),
        ("x-codex-primary-window-minutes".into(), "300".into()),
        ("x-codex-primary-reset-at".into(), "400".into()),
        ("x-other-primary-used-percent".into(), "100".into()),
        ("x-other-primary-window-minutes".into(), "60".into()),
        ("x-other-primary-reset-at".into(), "500".into()),
        ("x-codex-secondary-used-percent".into(), "NaN".into()),
    ];
    let observed = periods::<OpenAi>(&headers);
    assert_eq!(observed.len(), 2);
    assert_eq!(observed[0].name, "five_hour");
    assert_eq!(observed[0].used, 25_000);
    assert_eq!(observed[0].reset, 400_000);
    assert_eq!(observed[1].name, "other/60_minutes");
    assert_eq!(observed[1].used, 1_000_000);
    assert_eq!(reset_of::<OpenAi>(&headers), Some(500_000));
    let unknown = [(
        "anthropic-ratelimit-unified-5h-utilization".into(),
        "1.0".into(),
    )];
    assert_eq!(periods::<Anthropic>(&unknown)[0].reset, 0);
    assert_eq!(reset_of::<Anthropic>(&unknown), Some(u64::MAX));
}

fn refused<T: Adapter>(headers: &[(String, String)], body: &[u8]) -> adapter::Failure {
    let answer = adapter::Answer {
        ask: Ask::Turn,
        account: account("anthropic", "team").as_asked(),
        status: 429,
        headers: headers.to_vec(),
        body: body.to_vec(),
        now: 1_000_000,
    };
    let Told::Failed(failure) = T::read(answer) else {
        panic!("a refused call reads as another answer");
    };
    adapter::read_json("Failure", &failure).unwrap()
}

#[test]
fn a_limit_its_provider_names_reports_which_and_waits_for_that_windows_reset() {
    let headers: Vec<(String, String)> = [
        ("anthropic-ratelimit-unified-status", "rejected"),
        ("anthropic-ratelimit-unified-7d-status", "rejected"),
        ("anthropic-ratelimit-unified-7d-utilization", "1.0"),
        ("anthropic-ratelimit-unified-7d-reset", "1797847200"),
        ("anthropic-ratelimit-unified-7d_oi-status", "allowed"),
        ("anthropic-ratelimit-unified-7d_oi-utilization", "0.25"),
        ("anthropic-ratelimit-unified-7d_oi-reset", "1797847200"),
    ]
    .iter()
    .map(|(name, value)| (name.to_string(), value.to_string()))
    .collect();
    let windows = periods::<Anthropic>(&headers);
    let evidence = contract::Evidence {
        windows: windows.clone(),
        ..contract::Evidence::default()
    };
    let body = br#"{"type":"error","error":{"type":"rate_limit_error","message":"limited"}}"#;
    let failure = refused::<Anthropic>(&headers, body);
    let reset = contract::usage::refused_until(&windows, 1000);
    let Some(Report::LimitedBy { until, limit, .. }) = limited_report(&evidence, failure, reset)
    else {
        panic!("a named limit reports which");
    };
    assert_eq!(until, Some(1_797_847_200_000));
    assert_eq!(limit.item.as_deref(), Some("seven_day"));
    let unnamed = refused::<Anthropic>(&[], body);
    assert_eq!(limited_report(&evidence, unnamed, None), None);
    let quota = br#"{"error":{"code":429,"status":"RESOURCE_EXHAUSTED","message":"quota","details":[{"violations":[{"quotaId":"GenerateRequestsPerMinutePerProjectPerModel"}]}]}}"#;
    let endless = refused::<Google>(&[], quota);
    assert_eq!(
        endless.limit.as_deref(),
        Some("GenerateRequestsPerMinutePerProjectPerModel")
    );
    assert_eq!(
        limited_report(&evidence, endless, None),
        None,
        "a limit named with no end leaves the account in rotation and answers the caller"
    );
}

fn listed(name: &str) -> abi::role::halo::Lane {
    abi::role::halo::Lane {
        name: name.into(),
        id: 3,
        cap: abi::role::halo::Class::Client,
        enabled: true,
        pinned: false,
        since: 1,
    }
}

fn sent_on_loading(open: &[&str]) -> Vec<Vec<u8>> {
    use abi::role::halo::{Event, QUERY, QueryAsk, SUBMIT};
    let placed = Event::Placed { id: 4 };
    let (_, calls) = program::MockHost::default().run_placed::<crate::ModelHalo>(&placed, |call| {
        if call.target != QUERY {
            return Err(program::invalid("only the lanes are asked about here"));
        }
        let ask: QueryAsk = abi::decode(&call.payload).unwrap();
        let halo_contract::Query::Lane { name } = abi::decode(&ask.query).unwrap() else {
            panic!("the lanes are asked about first");
        };
        let lane = open.contains(&name.as_str()).then(|| listed(&name));
        Ok(abi::encode(&halo_contract::Reply::Lane(lane)))
    });
    (calls.into_iter())
        .filter(|call| call.target == SUBMIT)
        .map(|call| call.payload)
        .collect()
}

#[test]
fn a_node_that_loads_model_where_halo_lacks_one_of_its_lanes_has_model_open_it() {
    let [login, sign_in, feed] = contract::lanes(contract::PROGRAM);
    let open = [abi::encode(&(
        contract::PROGRAM.to_owned(),
        abi::encode(&Op::OpenLanes),
    ))];
    assert_eq!(sent_on_loading(&[]), open);
    assert_eq!(sent_on_loading(&[&login, &feed]), open);
    assert!(sent_on_loading(&[&login, &sign_in, &feed]).is_empty());
}
