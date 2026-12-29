//! Links as a stranger may write them, drawn so that what is pressed is what opens.
use super::*;

fn drawn(words: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>)> {
    let mut text = Text::default();
    for (words, link) in words {
        let link = link.map(str::to_owned);
        let marks = Marks {
            link,
            ..Marks::default()
        };
        text.push(words, marks);
    }
    let page = Page {
        own: vec![Piece::Said(Block::Paragraph(text))],
        quoted: Vec::new(),
    };
    let page = page.drawn();
    let [Piece::Said(Block::Paragraph(text))] = page.own.as_slice() else {
        panic!("{page:?}");
    };
    let pieces = text.pieces().into_iter();
    pieces
        .map(|(words, marks)| (words.to_owned(), marks.link))
        .collect()
}

fn one(words: &str, to: &str) -> Vec<(String, Option<String>)> {
    drawn(&[(words, Some(to))])
}

fn said(pieces: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>)> {
    let owned = pieces.iter();
    owned
        .map(|(words, link)| (words.to_string(), link.map(str::to_owned)))
        .collect()
}

#[test]
fn a_link_says_where_it_leads_after_its_words() {
    let to = "https://www.example.com/a?b";
    let host = ("www.example.com", None);
    assert_eq!(
        one("the build", to),
        said(&[("the build", Some(to)), (" ", None), host])
    );
    let itself = |words: &str| assert_eq!(one(words, to), said(&[(words, Some(to))]));
    itself("example.com");
    itself("(Example.com/a),");
    itself("https://www.example.com");
    itself("Go to www.example.com");
}

#[test]
fn words_that_name_another_place_are_not_pressed_and_the_place_is() {
    let to = "https://evil.example/x";
    for words in [
        "https://bank.example",
        "bank.example",
        "mina@bank.example",
        "evil.example.bank",
    ] {
        let unpressed = format!("{words} ");
        let host = ("evil.example", Some(to));
        assert_eq!(one(words, to), said(&[(&unpressed, None), host]));
    }
}

#[test]
fn an_address_that_hides_its_place_is_never_pressed() {
    for to in [
        "https://bank.example@evil.example/",
        "https://bank.example\\@evil.example/",
        "https:///",
        "https://bank\u{202e}.example",
    ] {
        assert_eq!(one("the bank", to), said(&[("the bank", None)]), "{to}");
    }
    let to = "http://example.com/";
    assert_eq!(
        one("the build", to),
        said(&[("the build ", None), ("example.com", None)])
    );
}

#[test]
fn an_address_among_words_is_pressed_as_it_is_read() {
    let to = "https://example.com/7";
    assert_eq!(
        drawn(&[("See https://example.com/7, or HTTPS://example.com/7", None)]),
        said(&[
            ("See ", None),
            (to, Some(to)),
            (", or ", None),
            ("HTTPS://example.com/7", Some(to)),
        ])
    );
    let local = "https://localhost:3000/a";
    assert_eq!(drawn(&[(local, None)]), said(&[(local, Some(local))]));
}

/// Each piece of the first paragraph of a page, with the link it has.
fn of_a_page(html: &str) -> Vec<(String, Option<String>)> {
    let page = crate::page::read([html]).unwrap();
    let Some(Piece::Said(Block::Paragraph(text))) = page.drawn().own.into_iter().next() else {
        panic!("{page:?}");
    };
    let pieces = text.pieces().into_iter();
    pieces
        .map(|(words, marks)| (words.to_owned(), marks.link))
        .collect()
}

#[test]
fn an_address_is_found_in_the_words_however_they_are_marked() {
    let to = "https://bank.example";
    let whole = said(&[("https://bank.exampl", Some(to)), ("e", Some(to))]);
    assert_eq!(
        of_a_page("<b>https://bank.exampl<span>e</span></b>"),
        whole,
        "two runs of the same marks"
    );
    assert_eq!(of_a_page("https://bank.exampl<i>e</i>"), whole);
    let order = "https://example.com/orders/7";
    assert_eq!(
        of_a_page("See <b>https://example.com/<wbr>orders</b>/7, then"),
        said(&[
            ("See ", None),
            ("https://example.com/", Some(order)),
            ("orders", Some(order)),
            ("/7", Some(order)),
            (", then", None),
        ])
    );
    let code = "<code>https://example.com/a</code>";
    assert_eq!(of_a_page(code), said(&[("https://example.com/a", None)]));
}

#[test]
fn a_link_is_read_with_the_words_right_against_it() {
    let to = "https://bank.exampl";
    let after = drawn(&[(to, Some(to)), ("e now", None)]);
    let host = ("bank.exampl", Some(to));
    let spaced = "https://bank.exampl ";
    assert_eq!(after, said(&[(spaced, None), host, (" e now", None)]));
    let before = drawn(&[(to, None), ("e", Some("https://evil.example/"))]);
    let evil = ("evil.example", Some("https://evil.example/"));
    assert_eq!(before, said(&[("https://bank.example ", None), evil]));

    let build = "https://example.com/7";
    assert_eq!(
        drawn(&[("(", None), ("the build", Some(build)), (").", None)]),
        said(&[
            ("(", None),
            ("the build", Some(build)),
            (" ", None),
            ("example.com", None),
            (").", None),
        ])
    );
}

#[test]
fn a_mail_of_text_alone_is_a_page_of_it() {
    let page = Page::of("Hello.\n\nOn Sat, Dana wrote:\n> Which?");
    assert_eq!(page.own, [Piece::Said(paragraph("Hello."))]);
    let quoted = paragraph("On Sat, Dana wrote:\n> Which?");
    assert_eq!(page.quoted, [Piece::Said(quoted)]);
    assert_eq!(Page::of(""), Page::default());
}

#[test]
fn a_picture_the_mail_does_not_carry_is_its_words() {
    let picture = |id: &str, words: &str| Piece::Picture {
        id: id.into(),
        words: words.into(),
    };
    let page = Page {
        own: vec![
            picture("a", "The chart"),
            picture("b", "The logo"),
            picture("c", ""),
        ],
        quoted: Vec::new(),
    };
    let page = page.carrying(&BTreeSet::from(["a"]));
    assert_eq!(
        page.own,
        [picture("a", "The chart"), Piece::Said(unseen("The logo"))]
    );
}
