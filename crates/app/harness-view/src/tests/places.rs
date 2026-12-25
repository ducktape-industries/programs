//! A conversation is called by the place it is bound to as a person knows it, never by the key
//! harness keeps that place under, and opens where the program that owns the place shows it, from
//! the agent's page and from its own, on a wide window and a phone.
use super::*;

const ROOM: &str = "channel-18df5a416a71b5fa-1792250406982472";
const TASK: &str = "ducktape-industries/task task 1952";
const BLOCK: &str = "ducktape-industries/pages page 1796724416\0block:5";
const PROGRAMS: &str = "duck://garage-0a1b2c3d/@ducktape-industries";

fn bound_to(place: &str) -> Net {
    let mut net = Net::default();
    net.rooms.push((ROOM.to_owned(), "payments".to_owned()));
    net.threads[0].place = place.to_owned();
    net
}

fn label_of(at: ::conversations::Address) -> ::conversations::Label {
    let parts = at.anchor.into_iter().map(|part| part.id);
    ::conversations::Label {
        title: "What its program calls it".into(),
        path: [at.resource.id].into_iter().chain(parts).collect(),
    }
}

fn labels(cx: &TestAppContext, named: bool) {
    cx.host()
        .handle::<Query<::conversations::Conversations>>(move |query| match query {
            ::conversations::Query::PlaceLabel { at } => {
                let label = named.then(|| label_of(at));
                Ok(::conversations::Reply::Label(label))
            }
            other => panic!("unexpected query: {other:?}"),
        });
}

pub(super) fn placed(net: Net, named: bool) -> TestAppContext {
    let (mut cx, _) = seated_in(TestAppContext::new(), net, EDDY, |cx| {
        labels(cx, named);
        cx.open::<Agents>();
    });
    cx.host().stream::<ChainHeads>().send(Head {
        height: 9010,
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    cx
}

fn no_key_is_drawn(cx: &TestAppContext) {
    let texts = cx.texts();
    for key in ["ducktape-industries/", ROOM, "1796724416"] {
        assert!(texts.iter().all(|text| !text.contains(key)), "{texts:?}");
    }
}

#[test]
fn a_conversation_is_called_by_its_place_in_few_words_and_opens_there() {
    let thread = format!("chat/{ROOM}/12");
    let to_task = format!("{PROGRAMS}/task/1952");
    let to_block = format!("{PROGRAMS}/pages/1796724416/5");
    let to_thread = format!("{PROGRAMS}/chat/{ROOM}/12");
    for (place, called, opens, link) in [
        (TASK, "task 1952", "Open task 1952", &to_task),
        (BLOCK, "page", "Open page", &to_block),
        (thread.as_str(), "#payments", "Open in chat", &to_thread),
    ] {
        for phone in [false, true] {
            let mut cx = placed(bound_to(place), true);
            if phone {
                cx.simulate_touch(true);
                cx.simulate_resize(390., 844.);
                cx.run_until_parked();
            }
            let sentence = format!("in {called} · waiting for the model {}", since());
            assert!(cx.has_text(&sentence), "{sentence}: {:?}", cx.texts());
            no_key_is_drawn(&cx);
            cx.simulate_click("agent-12");
            cx.run_until_parked();
            assert!(cx.has_text(opens), "{opens}: {:?}", cx.texts());
            cx.simulate_click("agent-open");
            let title = format!("{} · 7", design::capital(called));
            let (over_it, opener) = match phone {
                true => ("thread-actions", "thread-sheet-open"),
                false => ("conversation-usage", "thread-open"),
            };
            presses(&mut cx, &["agent-tab-conversations"]);
            no_key_is_drawn(&cx);
            assert!(cx.has_text(&title), "{title}: {:?}", cx.texts());
            for page in [&["thread-7", "conversation-tab-progress"][..], &[over_it]] {
                presses(&mut cx, page);
                no_key_is_drawn(&cx);
                let titled = cx.host().requests::<HostTitle>().last().cloned();
                assert_eq!(titled.as_ref(), Some(&title));
            }
            assert!(cx.has_text(opens), "{opens}: {:?}", cx.texts());
            cx.simulate_click(opener);
            let opened = cx.host().visited(LinkPlace::Here);
            assert_eq!(opened, [link.clone(), link.clone()]);
        }
    }
}

#[test]
fn a_place_its_program_names_no_way_to_is_called_and_offers_no_opening() {
    let mut cx = placed(bound_to(TASK), false);
    for key in ["agent-12", "agent-tab-conversations", "thread-7"] {
        cx.simulate_click(key);
        cx.run_until_parked();
        assert!(cx.find("agent-open").is_none(), "{:?}", cx.texts());
    }
    opens_its_usage(&mut cx);
    assert!(cx.has_text("Task 1952 · 7"), "{:?}", cx.texts());
    assert!(cx.find("thread-open").is_none(), "{:?}", cx.texts());
}
