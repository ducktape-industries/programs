use conversations_contract::Mark;

use super::*;

const SHOWS: Shows = Shows { svg: true };

fn probed(content: LinkContent) -> Probed {
    super::probed(content, SHOWS)
}

fn shown(content: LinkContent) -> LinkShown {
    super::shown(content, SHOWS)
}

fn content(status: u16, content_type: &str, body: &[u8], total: Option<u64>) -> LinkContent {
    LinkContent {
        status,
        content_type: Some(content_type.to_owned()),
        total,
        body: body.to_vec(),
        next: None,
    }
}

const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x03, 0x08, 0x06, 0x00, 0x00, 0x00,
];

#[test]
fn only_a_picture_past_the_first_read_is_read_again_and_only_when_it_fits() {
    let mut picture = content(206, "image/png", b"x", Some(5000));
    picture.next = Some(1);
    assert!(matches!(probed(picture), Probed::Whole(5000)));
    let mut huge = content(206, "image/png", b"x", Some(READ_MOST + 1));
    huge.next = Some(1);
    assert!(matches!(
        probed(huge),
        Probed::Shown(LinkShown::Sized { .. })
    ));
    let mut unsized_picture = content(200, "image/png", b"x", None);
    unsized_picture.next = Some(1);
    assert!(matches!(
        probed(unsized_picture),
        Probed::Shown(LinkShown::Sized { .. })
    ));
    let text = probed(content(200, "text/plain", b"x", None));
    assert!(matches!(text, Probed::Shown(LinkShown::Text(said)) if said == "x"));
    let video = probed(content(206, "video/mp4", b"x", Some(9)));
    let Probed::Shown(LinkShown::Sized { status, total, .. }) = video else {
        panic!("a video shows its size")
    };
    assert_eq!((status, total), (206, Some(9)));
    let missing = probed(content(404, "image/png", b"x", None));
    assert!(matches!(
        missing,
        Probed::Shown(LinkShown::Sized { status: 404, .. })
    ));
}

#[test]
fn whole_picture_bytes_draw_as_a_picture_at_their_size() {
    let LinkShown::Picture { size, .. } = shown(content(200, "image/png", PNG, Some(29))) else {
        panic!("a png draws")
    };
    assert_eq!(size, (2, 3));
}

#[test]
fn an_svg_draws_as_a_picture_only_where_the_host_draws_one() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 30 20"/>"#;
    let link = || content(200, "image/svg+xml", svg, Some(svg.len() as u64));
    let LinkShown::Picture { size, .. } = shown(link()) else {
        panic!("an svg draws")
    };
    assert_eq!(size, (30, 20));
    let older = super::shown(link(), Shows::default());
    assert!(matches!(older, LinkShown::Sized { .. }));
    let mut first = link();
    first.next = Some(9);
    assert!(matches!(probed(first), Probed::Whole(_)));
}

#[test]
fn part_of_a_picture_is_not_drawn() {
    let mut part = content(206, "image/png", PNG, Some(9000));
    part.next = Some(29);
    assert!(matches!(shown(part), LinkShown::Sized { .. }));
}

#[test]
fn text_shows_as_text_and_other_bytes_as_their_size() {
    let LinkShown::Text(text) = shown(content(200, "text/plain", b"one\ntwo", Some(7))) else {
        panic!("text shows")
    };
    assert_eq!(text, "one\ntwo");
    let LinkShown::Text(json) = shown(content(200, "application/json", b"{}", Some(2))) else {
        panic!("json shows as text")
    };
    assert_eq!(json, "{}");
    let page = shown(content(200, "text/html", b"<p>hi", Some(5)));
    assert!(
        matches!(page, LinkShown::Sized { .. }),
        "a page is no snippet"
    );
    let other = shown(content(200, "application/octet-stream", b"\0\x01", Some(2)));
    assert!(matches!(other, LinkShown::Sized { total: Some(2), .. }));
    let cut = shown(content(206, "text/plain", &"hé".as_bytes()[..2], Some(3)));
    assert!(matches!(cut, LinkShown::Text(said) if said == "h"));
}

#[test]
fn only_a_refusal_of_what_the_host_reads_no_way_lasts() {
    use view::methods::refusal;
    let refused = |code| view::host::Error::new(code, "refused");
    assert!(lasting(&refused(refusal::MALFORMED_REQUEST)));
    assert!(lasting(&refused(refusal::UNKNOWN_REQUEST)));
    assert!(!lasting(&refused(refusal::SESSION_LOCKED)));
    assert!(!lasting(&refused(refusal::HOST_FAULT)));
}

#[test]
fn bare_links_are_each_linked_text_that_is_its_own_target_once() {
    let link = "duck://net-0a1b2c3d/egress/fs/a.jpg".to_owned();
    let span = |text: &str, marks: Vec<Mark>| conversations::Span {
        text: text.to_owned(),
        marks,
    };
    let blocks = vec![Block::Paragraph(vec![
        span(&link, vec![Mark::Link(link.clone())]),
        span(
            "named",
            vec![Mark::Link("duck://net-0a1b2c3d/egress/fs/b.jpg".into())],
        ),
        span(&link, vec![Mark::Link(link.clone())]),
        span(&link, vec![Mark::Code, Mark::Link(link.clone())]),
    ])];
    let is_its_address = |said: &str, link: &str| said == link;
    assert_eq!(bare_links(&blocks, &is_its_address), vec![link.as_str()]);
}
