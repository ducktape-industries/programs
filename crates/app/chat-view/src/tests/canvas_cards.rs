//! A canvas card reads its canvas again on each files block and draws again only when that read
//! moves what the card shows.
use super::*;

fn no_canvas_kept(query: files::Query) -> Result<files::Reply, view::host::Error> {
    match query {
        files::Query::Stat { .. } => Ok(files::Reply::Stat {
            snapshot: None,
            entry: None,
        }),
        _ => Err(view::host::Error::new(
            view::methods::refusal::UNKNOWN_REQUEST,
            "a canvas card reads only stats here",
        )),
    }
}

fn card(name: &str) -> String {
    let extension = canvas_files::EXTENSION;
    format!("duck://testnet-0a1b2c3d/files/shared/grida/{name}.{extension}")
}

#[test]
fn a_files_block_that_leaves_a_canvas_as_it_was_draws_nothing() {
    let (mut cx, view) = opened();
    cx.host().handle::<Ask<files::Files>>(no_canvas_kept);
    let files_moved = cx.host().stream::<Changes<files::Files>>();
    let link = card("board");
    cx.update(&view, |chat, _, cx| {
        let mut message = row(1, 7, &link);
        message.blocks = conversations::parse_message(&link);
        chat.room.as_mut().unwrap().messages = super::ready(vec![message]);
        cx.notify();
    });
    cx.run_until_parked();
    let read = cx.host().requests::<Ask<files::Files>>().len();
    assert!(read > 0, "the card reads its canvas once it shows");
    files_moved.send(block(2, vec![b"elsewhere".to_vec()]));
    cx.run_until_parked();
    assert!(
        cx.host().requests::<Ask<files::Files>>().len() > read,
        "a files block reads the canvas again"
    );
    assert!(
        !cx.reports().iter().any(|tick| tick.rendered),
        "a read that leaves the card as it was draws nothing"
    );
}

#[test]
fn a_card_shown_while_another_is_read_is_read_once_that_read_lands() {
    let (mut cx, view) = opened();
    let files_moved = cx.host().stream::<Changes<files::Files>>();
    cx.host().handle::<Ask<files::Files>>(no_canvas_kept);
    cx.update(&view, |chat, _, cx| {
        let mut first = row(1, 7, &card("p"));
        first.blocks = conversations::parse_message(&card("p"));
        chat.room.as_mut().unwrap().messages = super::ready(vec![first]);
        cx.notify();
    });
    cx.run_until_parked();
    cx.host().never::<Ask<files::Files>>();
    files_moved.send(block(2, vec![b"elsewhere".to_vec()]));
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        let mut rows = room.messages.ready().unwrap().clone();
        let mut second = row(2, 7, &card("q"));
        second.blocks = conversations::parse_message(&card("q"));
        rows.push(second);
        room.messages = Loadable::Ready(rows);
        cx.notify();
    });
    cx.run_until_parked();
    let q_index = canvas_files::index_of("q");
    let q_asked = |queries: Vec<files::Query>| {
        (queries.iter())
            .any(|query| matches!(query, files::Query::Stat { path, .. } if *path == q_index))
    };
    assert!(
        !q_asked(cx.host().requests::<Ask<files::Files>>()),
        "q waits while p's second read is out"
    );
    cx.host().handle::<Ask<files::Files>>(no_canvas_kept);
    cx.host().answer_held::<Ask<files::Files>>();
    cx.run_until_parked();
    assert!(
        q_asked(cx.host().requests::<Ask<files::Files>>()),
        "q is read once p's read lands, though p landed as it was"
    );
}
