//! A conversation's title follows the program that names it: once conversations answers another
//! one, the pane and the window show it; an answer that is the same draws nothing.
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
