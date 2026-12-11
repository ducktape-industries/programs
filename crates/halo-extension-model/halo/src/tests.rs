use abi::role::halo::http::{Head, Method, Response};
use contract::{Call, Delivery, End, Op};
use halo_queue::Assigned;
use model_wire::adapt::{Ask, Credential, Provider};

use crate::accounts::{self, Account, Auth, Grant};
use crate::answer::{Asking, Summary, body_of, merged_into, named, reset_of};
use crate::kept;
use crate::opening;
use crate::reply::Replying;
use crate::split::Splitter;
use crate::taking;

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
    assert_eq!(reset_of(Provider::Anthropic, &spent), Some(1_000_000));
    let unspent: Vec<(String, String)> = window("5h", "0.9", 1_000).to_vec();
    assert_eq!(reset_of(Provider::Anthropic, &unspent), None);
    assert_eq!(reset_of(Provider::Anthropic, &[]), None);
}

#[test]
fn a_grant_expires_a_minute_early() {
    let grant = grant(false);
    assert!(!accounts::expiring(&grant, 39_999));
    assert!(accounts::expiring(&grant, 40_000));
}

#[test]
fn a_refresh_is_kept_over_the_grant_it_began_from_or_an_earlier_one_but_never_a_later_one() {
    let from = grant(false);
    let renewed = |access: &str, expires_at: u64| Grant {
        access: access.to_owned(),
        expires_at,
        ..grant(false)
    };
    let refreshed = renewed("new", 200_000);
    assert!(accounts::supersedes(&refreshed, &from, Some(&from)));
    let rotated_earlier = renewed("rotated", 150_000);
    assert!(accounts::supersedes(
        &refreshed,
        &from,
        Some(&rotated_earlier)
    ));
    let rotated_later = renewed("rotated", 300_000);
    assert!(!accounts::supersedes(
        &refreshed,
        &from,
        Some(&rotated_later)
    ));
    let refused = Grant {
        refused: Some("invalid_grant".to_owned()),
        ..refreshed.clone()
    };
    assert!(!accounts::supersedes(
        &refused,
        &from,
        Some(&rotated_earlier)
    ));
    assert!(accounts::supersedes(&refused, &from, Some(&from)));
    assert!(
        !accounts::supersedes(&refreshed, &from, None),
        "a removed grant stays removed"
    );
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
fn each_account_keeps_its_grant_in_a_secret_of_its_own() {
    assert_eq!(accounts::grant_secret("claude-1"), "grant-claude-1");
    assert_eq!(accounts::grant_secret("a@b.c_d"), "grant-a_40b_2ec_5fd");
    assert_ne!(accounts::grant_secret("a_40"), accounts::grant_secret("a@"));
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
fn the_splitter_yields_each_event_across_chunks_and_line_endings() {
    let mut split = Splitter::default();
    assert!(split.push(b"event: a\ndata: 1").is_empty());
    let events = split.push(b"\n\r\nevent: b\r");
    assert_eq!(events, [b"event: a\ndata: 1\n".to_vec()]);
    assert!(split.push(b"\n").is_empty());
    let events = split.push(b"\ndata: tail");
    assert_eq!(events, [b"event: b\r\n".to_vec()]);
    assert_eq!(split.finish(), Vec::<Vec<u8>>::new());
}

#[test]
fn a_quiet_event_is_named_for_its_event_line() {
    assert_eq!(named(b"event: ping\ndata: {}\n"), "ping");
    assert_eq!(named(b"data: {}\n"), "event");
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
fn an_ask_reads_its_provider_path_and_accept() {
    let body = br#"{"model":"m","max_tokens":8,"messages":[]}"#;
    let turn = head("/turn", "text/event-stream");
    let asking = Asking::of("anthropic", &turn, body);
    let Ok(asking) = asking else {
        panic!("a turn did not read");
    };
    assert_eq!(asking.provider, Provider::Anthropic);
    assert_eq!(asking.ask, Ask::Turn);
    assert!(asking.events);
    let unnamed = Asking::of("nobody", &turn, body);
    assert!(unnamed.is_err());
    let elsewhere = Asking::of("anthropic", &head("/v1/else", "*/*"), body);
    assert!(elsewhere.is_err());
}

fn account(provider: &str, name: &str) -> Account {
    let base = match provider {
        "openai" => "https://api.openai.com",
        _ => "https://api.anthropic.com",
    };
    Account {
        name: name.to_owned(),
        service: String::new(),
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
fn an_account_the_chain_holds_under_its_old_key_stays_until_migrate_moves_it() {
    let before = Account {
        service: "anthropic.148".to_owned(),
        ..account("anthropic", "team")
    };
    let kept = vec![before.clone(), account("openai", "left")];
    let on_node = [("anthropic.148".to_owned(), "team".to_owned())];
    let (left, gone) = taking::reconciled(kept.clone(), &on_node);
    assert_eq!(left, vec![before.clone()]);
    assert_eq!(gone, vec![account("openai", "left")]);
    let moved = [("anthropic".to_owned(), "team".to_owned())];
    let (left, gone) = taking::reconciled(kept, &moved);
    assert_eq!(left, vec![before]);
    assert_eq!(gone, vec![account("openai", "left")]);
}

#[test]
fn the_accounts_secret_keeps_the_service_an_older_guest_reads() {
    let text = r#"[{"name":"a","service":"anthropic.models","base":"https://x","auth":"none"}]"#;
    let read: Vec<Account> = serde_json::from_str(text).unwrap();
    let written: serde_json::Value = serde_json::to_value(&read).unwrap();
    assert_eq!(written[0]["service"], "anthropic.models");
    let fresh: serde_json::Value = serde_json::to_value(account("openai", "b")).unwrap();
    assert_eq!(fresh["service"], "");
}

#[test]
fn the_accounts_follow_covers_this_nodes_accounts_and_an_unanswered_run_names_the_ones_it_added() {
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
        (waiting("google"), Some(Vec::new())),
    ];
    assert_eq!(taking::added_waiting(&block).unwrap(), vec![key("google")]);
}

#[test]
fn a_sealed_account_is_taken_only_as_the_provider_and_name_it_was_added_as() {
    let opened = serde_json::to_vec(&account("anthropic", "team")).unwrap();
    assert_eq!(
        taking::checked(&sealed("anthropic", "team"), &opened),
        Ok(account("anthropic", "team"))
    );
    let elsewhere = taking::checked(&sealed("anthropic", "other"), &opened).unwrap_err();
    assert!(elsewhere.contains("not anthropic other"), "{elsewhere}");
    let garbled = taking::checked(&sealed("anthropic", "team"), b"{").unwrap_err();
    assert!(garbled.contains("not an account"), "{garbled}");
    assert!(accounts::lapses(400) && accounts::lapses(401));
    assert!(!accounts::lapses(500) && !accounts::lapses(429));
}

#[test]
fn only_a_login_account_speaks_as_the_agent_sdk() {
    assert_eq!(account("anthropic", "key").credential(), Credential::Key);
    let login = Account {
        auth: Auth::Grant(grant(false)),
        ..account("anthropic", "login")
    };
    assert_eq!(login.credential(), Credential::Login);
}

#[test]
fn a_turn_answered_whole_carries_every_folded_event_and_no_keep_alive() {
    let mut whole = Replying::new(7, false);
    whole.event("event: delta\ndata: {\"a\":1}\n\n");
    whole.event(": ping\n\n");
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

    let mut streamed = Replying::new(8, true);
    streamed.event("event: reply\ndata: {}\n\n");
    let read = Response {
        status: 200,
        headers: Vec::new(),
        body: b"{}".to_vec(),
    };
    assert_eq!(streamed.whole(read).body, b"{}".to_vec());
}

#[test]
fn an_anthropic_summary_streamed_in_chunks_reads_back_as_its_compaction() {
    let body = serde_json::to_vec(&model_wire::Request::default()).unwrap();
    let asked = head(model_wire::SUMMARY, "application/json");
    let asking = Asking::of("anthropic", &asked, &body).unwrap();
    let stream = concat!(
        "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"model\":\"m\",\"content\":[],\"usage\":{\"input_tokens\":9,\"output_tokens\":1}}}\n\n",
        "event: ping\ndata: {\"type\":\"ping\"}\n\n",
        "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"compaction\",\"content\":null}}\n\n",
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"compaction_delta\",\"content\":\"So far.\"}}\n\n",
        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
        "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"compaction\"},\"usage\":{\"output_tokens\":5}}\n\n",
        "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
    );
    let mut summary = Summary::new(&asking);
    let mut replying = Replying::new(1, false);
    let mut split = Splitter::default();
    for chunk in stream.as_bytes().chunks(7) {
        for event in split.push(chunk) {
            summary.heard(&mut replying, &event);
        }
    }
    for event in split.finish() {
        summary.heard(&mut replying, &event);
    }
    let summarized = summary.outcome().unwrap();
    assert_eq!(summarized.text, "So far.");
    let sealed: serde_json::Value = serde_json::from_str(&summarized.sealed.unwrap()).unwrap();
    let compaction = serde_json::json!({ "type": "compaction", "content": "So far." });
    assert_eq!(sealed, compaction);
}

fn drawn(said: Vec<model_wire::Block>) -> model_wire::Event {
    model_wire::Event::Reply(model_wire::Reply {
        model: "gpt-test".to_owned(),
        lane: model_wire::Lane::of(model_wire::codex::PROVIDER, "gpt-test"),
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
    let reply = drawn(vec![picture(data), words.clone()]);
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
    assert_eq!(said, drawn(vec![image, words]));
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
        name: "team".to_owned(),
        service: String::new(),
        base: base.to_owned(),
        auth: Auth::Grant(grant(false)),
        headers: Vec::new(),
    }
}

#[test]
fn each_login_reads_its_providers_usage_address_and_a_key_reads_none() {
    use crate::usage::{Source, source_of};
    let claude = login("https://api.anthropic.com");
    assert_eq!(source_of(&claude), Ok(Source::ClaudeLogin));
    let chatgpt = login("https://chatgpt.com/backend-api/codex");
    assert_eq!(source_of(&chatgpt), Ok(Source::ChatGptLogin));
    let key = Account {
        auth: Auth::Key {
            header: "x-api-key".to_owned(),
            value: "k".to_owned(),
        },
        ..login("https://api.anthropic.com")
    };
    assert!(source_of(&key).is_err());
}

#[test]
fn a_claude_logins_usage_reads_each_window_in_millionths_with_its_reset() {
    use crate::usage::{Source, windows_of};
    let answered = br#"{"five_hour":{"utilization":7.0,"resets_at":"2026-11-28T06:00:00.446826+00:00"},"seven_day":{"utilization":1.0,"resets_at":"2026-12-05T01:00:00Z"},"seven_day_opus":null}"#;
    let windows = windows_of(Source::ClaudeLogin, 200, answered).unwrap();
    let read: Vec<(&str, u64, u64)> = windows
        .iter()
        .map(|window| (window.name.as_str(), window.used, window.reset))
        .collect();
    assert_eq!(
        read,
        [
            ("five_hour", 70_000, 1_795_845_600_446),
            ("seven_day", 10_000, 1_796_432_400_000)
        ]
    );
    let refused = windows_of(Source::ClaudeLogin, 429, b"rate_limited").unwrap_err();
    assert!(refused.contains("answered 429"), "{refused}");
}

#[test]
fn a_chatgpt_logins_usage_reads_its_windows_from_rate_limit() {
    use crate::usage::{Source, windows_of};
    let answered = br#"{"plan_type":"plus","rate_limit":{"allowed":true,"primary_window":{"used_percent":42,"reset_at":1796300000},"secondary_window":null}}"#;
    let windows = windows_of(Source::ChatGptLogin, 200, answered).unwrap();
    let read: Vec<(&str, u64, u64)> = windows
        .iter()
        .map(|window| (window.name.as_str(), window.used, window.reset))
        .collect();
    assert_eq!(read, [("primary_window", 420_000, 1_796_300_000_000)]);
    assert!(windows_of(Source::ChatGptLogin, 200, b"{}").is_err());
}

#[test]
fn an_rfc_3339_time_reads_as_unix_milliseconds_whatever_its_offset() {
    use crate::usage::unix_ms;
    assert_eq!(unix_ms("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(unix_ms("2026-11-28T06:00:00Z"), Some(1_795_845_600_000));
    assert_eq!(
        unix_ms("2026-11-28T15:00:00+09:00"),
        Some(1_795_845_600_000)
    );
    assert_eq!(
        unix_ms("2000-02-29T12:00:00.5-01:30"),
        Some(951_825_600_500 + 5_400_000)
    );
    assert_eq!(unix_ms("28 Nov 2026"), None);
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
fn an_end_names_only_the_events_that_landed() {
    let mut replying = Replying::new(3, true);
    assert!(replying.batch().is_none());
    replying.event("event: a\ndata: {}\n\n");
    replying.event("event: b\ndata: {}\n\n");
    let (batch, through) = replying.batch().unwrap();
    assert_eq!(through, 2);
    let Op::Events(events) = batch else {
        panic!("a batch is an Events op");
    };
    let seqs: Vec<u64> = events.iter().map(|event| event.seq).collect();
    assert_eq!(seqs, vec![0, 1]);
    replying.event("event: c\ndata: {}\n\n");
    let Op::End { events, .. } = replying.ended(End::Cut("cut".to_owned())) else {
        panic!("an end is an End op");
    };
    assert_eq!(events, 0);
    replying.landed_through(through);
    let Op::End { id, events, .. } = replying.ended(End::Cut("cut".to_owned())) else {
        panic!("an end is an End op");
    };
    assert_eq!((id, events), (3, 2));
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
    let (lost, due) = crate::named_to(&[7; 32], assigned);
    let due: Vec<u64> = due.iter().map(|row| row.id).collect();
    assert_eq!(due, vec![1]);
    let lost: Vec<(u64, &str)> = lost
        .iter()
        .map(|(row, why)| (row.id, why.as_str()))
        .collect();
    assert_eq!(lost, vec![(3, crate::RESTARTED), (5, "refused")]);
}
