//! What the open conversation shows follows what its program answers, named by no key: an answer that
//! moved brings the rows that moved alone, a refused room shows once it is answered, a page that shows
//! nothing is read past, and a room the reader left asks nothing.
use super::*;
use conversations::Query;

#[test]
fn a_new_message_an_edit_and_a_deletion_show_and_cross_alone() {
    let (mut cx, _view, talk) = opened();
    talk.crossed.borrow_mut().clear();
    talk.rows.borrow_mut().push(row(4, 8, "a fourth"));
    moved(&mut cx);
    assert!(cx.has_text("a fourth"), "{:?}", cx.texts());
    assert_eq!(*talk.crossed.borrow(), [4], "no row held crosses again");
    talk.rows.borrow_mut()[0].text = "hello, edited".into();
    talk.rows.borrow_mut()[0].blocks = vec![conversations::Block::paragraph("hello, edited")];
    talk.rows.borrow_mut()[1].deleted = true;
    moved(&mut cx);
    assert!(cx.has_text("hello, edited"), "{:?}", cx.texts());
    assert!(!cx.has_text("hi there"), "{:?}", cx.texts());
    assert!(cx.find("chat-message-m2-row").is_none());
    assert!(
        cx.find("chat-message-m2-place").is_some(),
        "its place closes"
    );
}

#[test]
fn a_room_refused_at_first_shows_once_it_is_answered() {
    let talk = Talk::new();
    let refuses = Rc::new(std::cell::Cell::new(true));
    let (answering, refusing) = (talk.clone(), refuses.clone());
    let (mut cx, _view, _) = open_on(talk, |cx| {
        cx.host()
            .handle::<Ask<::conversations::Conversations>>(move |query| match query {
                Query::Reread { .. } if refusing.get() => {
                    Err(view::host::Error::new("unavailable", "not now"))
                }
                query => Ok(answering.answer(query)),
            });
    });
    assert!(!cx.has_text("a third"));
    refuses.set(false);
    moved(&mut cx);
    assert!(cx.has_text("a third"), "{:?}", cx.texts());
}

#[test]
fn a_page_that_shows_nothing_and_goes_on_is_read_past() {
    let talk = Talk::new();
    let answering = talk.clone();
    let (cx, _view, _) = open_on(talk, |cx| {
        cx.host()
            .handle::<Ask<::conversations::Conversations>>(move |query| {
                let (read, held) = match query {
                    Query::Reread { read, held } => (read, held),
                    query => return Ok(answering.answer(query)),
                };
                let read = match read {
                    conversations::Rows::Between { .. } => {
                        return Ok(conversations::Reply::Reread {
                            root: None,
                            rows: ::chat::PageResponse {
                                next: Some(vec![7]),
                                ..page(Vec::new())
                            },
                        });
                    }
                    conversations::Rows::Roots { at, viewer, page } => {
                        assert_eq!(page.after, Some(vec![7]));
                        conversations::Rows::Between {
                            at,
                            viewer,
                            from: 0,
                            before: None,
                            limit: page.limit.expect("a screenful"),
                        }
                    }
                    read => read,
                };
                Ok(answering.answer(Query::Reread { read, held }))
            });
    });
    assert!(cx.has_text("a third"), "{:?}", cx.texts());
}

#[test]
fn a_room_the_reader_left_asks_nothing() {
    let (mut cx, view, _) = opened();
    let asked = |cx: &TestAppContext| {
        cx.host()
            .stand::<::conversations::Conversations>()
            .standing()
    };
    let one_room = asked(&cx);
    super::attachments::go(&mut cx, &view, &super::attachments::elsewhere());
    assert_eq!(asked(&cx), one_room);
    super::attachments::go(&mut cx, &view, &at());
    assert_eq!(asked(&cx), one_room);
}

#[test]
fn an_open_threads_new_reply_shows() {
    let (mut cx, view, talk) = opened();
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        chat.toggle_thread(InThread::under(2), cx)
    });
    cx.run_until_parked();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 8, "a late reply")
    });
    moved(&mut cx);
    assert!(cx.has_text("a late reply"), "{:?}", cx.texts());
}
