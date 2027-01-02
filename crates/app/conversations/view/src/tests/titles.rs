//! A conversation's title follows the program that names it: once conversations answers another
//! one, the pane and the window show it; an answer that is the same draws nothing. The field names whom
//! its embedder says the words go to in place of it.
use super::*;
use view::methods::HostTitle;

#[test]
fn a_title_that_moved_shows_in_the_pane_and_the_window() {
    let (mut cx, _view, talk) = opened();
    assert!(cx.has_text("Block of page 7"));
    let answering = talk.clone();
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(move |query| match query {
            conversations::Query::Label { resource } => {
                Ok(conversations::Reply::Label(Some(conversations::Label {
                    title: "Renamed page".into(),
                    path: vec![resource.id],
                })))
            }
            query => Ok(answering.answer(query)),
        });
    moved(&mut cx);
    assert!(cx.has_text("Renamed page"), "{:?}", cx.texts());
    let titled = cx.host().requests::<HostTitle>();
    assert_eq!(titled.last().map(String::as_str), Some("Renamed page"));
}

pub(super) fn hints(node: &view::wire::Node) -> Vec<String> {
    let own = match node {
        view::wire::Node::Field { placeholder, .. } => Some(placeholder.clone()),
        _ => None,
    };
    let under = node.children().iter().flat_map(hints);
    own.into_iter().chain(under).collect()
}

#[test]
fn the_field_hints_at_nothing_until_the_title_is_read() {
    let mut cx = TestAppContext::new();
    let talk = Talk::new();
    configure(&mut cx, &talk);
    let is_out = Rc::new(std::cell::Cell::new(true));
    let (held, answering) = (is_out.clone(), talk.clone());
    cx.host()
        .handle_or_hold::<Ask<::conversations::Conversations>>(move |query| {
            let asks_the_title = matches!(query, conversations::Query::Label { .. });
            let answers = !(held.get() && asks_the_title);
            answers.then(|| Ok(answering.answer(query)))
        });
    let _view = cx.open::<Conversation>();
    cx.run_until_parked();
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    assert_eq!(hints(cx.root()), [""], "no guess that the title replaces");
    is_out.set(false);
    cx.host()
        .answer_held::<Ask<::conversations::Conversations>>();
    cx.run_until_parked();
    assert_eq!(hints(cx.root()), ["Message Block of page 7"]);
}

/// So it is with a direct room nobody wrote in yet, which its program has not made.
#[test]
fn the_field_of_a_place_that_has_no_title_hints_at_a_message() {
    let talk = Talk::new();
    let answering = talk.clone();
    let (mut cx, ..) = open_on(talk, move |cx| {
        cx.host()
            .handle::<Ask<::conversations::Conversations>>(move |query| {
                Ok(match query {
                    conversations::Query::Label { .. } => conversations::Reply::Label(None),
                    query => answering.answer(query),
                })
            });
    });
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    assert_eq!(hints(cx.root()), ["Message"]);
}

#[test]
fn the_field_asks_for_a_message_to_whom_its_embedder_names_and_not_to_the_title() {
    let (mut cx, ..) = opened();
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    for (whom, hint) in [
        (Some(""), ""),
        (Some("tech"), "Message tech"),
        (None, "Message Block of page 7"),
    ] {
        writes_to(&mut cx, whom);
        assert_eq!(hints(cx.root()), [hint]);
    }
}

fn writes_to(cx: &mut TestAppContext, whom: Option<&str>) {
    let given = conversations::frame::Given {
        writes_to: whom.map(str::to_owned),
        ..Default::default()
    };
    let framing = view::methods::Framing {
        given: conversations::frame::encode(&given),
        ..Default::default()
    };
    cx.host()
        .stream::<view::methods::FramingGiven>()
        .send(framing);
    cx.run_until_parked();
}

#[test]
fn the_field_names_whom_its_embedder_said_from_the_first_picture_of_new_code() {
    let (mut cx, ..) = opened();
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    writes_to(&mut cx, Some("tech"));
    let state = cx.snapshot().expect("its state");
    let _view = (cx.restore::<Conversation>(&state)).expect("new code takes it");
    assert_eq!(hints(cx.root()), ["Message tech"]);
}
