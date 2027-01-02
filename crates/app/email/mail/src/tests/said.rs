//! Pages as mail programs write them, read as documents.
use super::*;

fn marked(marks: Marks, words: &str) -> Text {
    let mut text = Text::default();
    text.push(words, marks);
    text
}

fn plain(words: &str) -> Text {
    marked(Marks::default(), words)
}

fn paragraph(words: &str) -> Block {
    Block::Paragraph(plain(words))
}

fn item(sign: &str, body: Vec<Block>) -> Block {
    Block::Item(Marker::Sign(sign.into()), body)
}

fn own(html: &str) -> Vec<Block> {
    let page = read([html]).unwrap();
    assert!(page.quoted.is_empty(), "{html}");
    let blocks = page.own.into_iter().map(|piece| match piece {
        Piece::Said(block) => block,
        picture => panic!("{picture:?} in {html}"),
    });
    blocks.collect()
}

#[test]
fn a_page_reads_block_by_block() {
    let page = "<html><head><title>The build</title><style>p > a { color: red }</style></head>\
        <body><h1>The  build</h1>\r\n<div>Hello&nbsp;Dana,</div><div><br></div>\r\n\
        <div>it is <b>done</b>,<br>all of <i>it</i>.</div>\
        <p>Bye<!-- <p>no --></p><div style='color:red; DISPLAY : none'><div>unseen</div>too</div>\
        <hr><pre class=x><code class=\"language-rust\">let a =\n    1 &lt; 2;</code></pre></body>";
    let mut done = plain("it is ");
    let bold = Marks {
        bold: true,
        ..Marks::default()
    };
    let italic = Marks {
        italic: true,
        ..Marks::default()
    };
    done.push("done", bold);
    done.push(",\nall of ", Marks::default());
    done.push("it", italic);
    done.push(".", Marks::default());
    let said = [
        Block::Heading(1, plain("The build")),
        paragraph("Hello\u{a0}Dana,"),
        Block::Paragraph(done),
        paragraph("Bye"),
        Block::Rule,
        Block::Code("rust".into(), "let a =\n    1 < 2;".into()),
    ];
    assert_eq!(own(page), said);
}

#[test]
fn a_blank_line_ends_a_paragraph_and_shows_nothing_of_itself() {
    let row = |cell: &str| format!("<tr><td>{cell}</td></tr>");
    let page = |blank: &str| {
        let rows = [
            "<img src=https://example.com/logo.png><h1>Your code</h1>",
            "Please use this code.",
            blank,
            "403083",
            blank,
            blank,
            "If you did not sign up, ignore this.",
            "<a href=https://example.com/>example.com</a>",
            blank,
        ];
        format!("<table>{}</table>", rows.map(row).concat())
    };
    let link = Marks {
        link: Some("https://example.com/".into()),
        ..Marks::default()
    };
    let mut last = plain("If you did not sign up, ignore this. \n");
    last.push("example.com", link);
    let read = [
        Block::Heading(1, plain("Your code")),
        paragraph("Please use this code."),
        paragraph("403083"),
        Block::Paragraph(last),
    ];
    for blank in ["&nbsp;", "&nbsp", "&#160;&zwnj;", "<b>&nbsp;</b>", "<br>"] {
        assert_eq!(own(&page(blank)), read, "{blank}");
    }
}

#[test]
fn a_cell_that_holds_a_blank_is_empty() {
    let page = "<table><tr><td>&nbsp;</td><td>Build</td><td>&nbsp;</td></tr>\
        <tr><td>&nbsp;</td><td>Size</td><td>&nbsp;</td></tr></table>";
    assert_eq!(own(page), [paragraph("Build"), paragraph("Size")]);
}

#[test]
fn a_list_reads_with_the_lists_under_it() {
    let page = "<ol start=3><li>three<ul><li>a<li>b</ul><li><p>four</p><p>more</p></ol>\
        <ul><li>one</li><ul><li>under</li></ul></ul><ul><li>\u{2611} sent</li></ul>";
    let said = [
        item(
            "3.",
            vec![
                paragraph("three"),
                item("•", vec![paragraph("a")]),
                item("•", vec![paragraph("b")]),
            ],
        ),
        item("4.", vec![paragraph("four"), paragraph("more")]),
        item(
            "•",
            vec![paragraph("one"), item("•", vec![paragraph("under")])],
        ),
        Block::Item(Marker::Task { done: true }, vec![paragraph("sent")]),
    ];
    assert_eq!(own(page), said);
}

#[test]
fn a_table_of_words_is_one_and_a_table_that_lays_a_page_out_is_none() {
    let table =
        "<table><tr><th>Build</th><th>Size</th></tr><tr><td>7</td><td>12 MB</td></tr></table>";
    let rows = [["Build", "Size"], ["7", "12 MB"]];
    let rows = rows.map(|row| row.map(plain).to_vec()).to_vec();
    assert_eq!(own(table), [Block::Table(rows.clone())]);
    let page = format!(
        "<table><tr><td><img src=http://a.example/logo.png alt=Logo></td><td>Hi</td></tr>\
         <tr><td><h2>News</h2>{table}</td></tr></table>"
    );
    let mut said = own(&page);
    let Some(Block::Paragraph(first)) = said.first() else {
        panic!("{said:?}");
    };
    assert_eq!(first.text, "Logo Hi");
    let after = said.split_off(1);
    assert_eq!(
        after,
        [Block::Heading(2, plain("News")), Block::Table(rows)]
    );
}

#[test]
fn a_picture_stands_where_it_was_put_and_what_it_stood_in_goes_on() {
    let page = "<blockquote>before<ul><li>one<img alt='The chart' src=\"cid:chart%401\">rest\
        <li>two</ul></blockquote>";
    let picture = Piece::Picture {
        id: "chart@1".into(),
        words: "The chart".into(),
    };
    let before = vec![paragraph("before"), item("•", vec![paragraph("one")])];
    let after = vec![
        item("", vec![paragraph("rest")]),
        item("•", vec![paragraph("two")]),
    ];
    let said = [
        Piece::Said(Block::Quote(before)),
        picture,
        Piece::Said(Block::Quote(after)),
    ];
    let page = read([page]).unwrap();
    assert_eq!(page.own, said);
    assert_eq!(page.pictures().collect::<Vec<_>>(), ["chart@1"]);
}

#[test]
fn a_link_that_holds_a_picture_alone_says_where_it_leads() {
    let link = Marks {
        link: Some("https://example.com/7".into()),
        ..Marks::default()
    };
    let page = "<a href=https://example.com/7><img src=https://example.com/a.png></a>";
    assert_eq!(own(page), [Block::Paragraph(marked(link, "example.com"))]);
}

#[test]
fn what_a_mail_quotes_at_its_end_stands_apart() {
    let page = "<div>Thanks.</div><p>On Sat, Dana wrote:</p><blockquote>Which?</blockquote><br>";
    let page = read([page]).unwrap();
    assert_eq!(page.own, [Piece::Said(paragraph("Thanks."))]);
    let quoted = [
        paragraph("On Sat, Dana wrote:"),
        Block::Quote(vec![paragraph("Which?")]),
    ];
    assert_eq!(page.quoted, quoted.map(Piece::Said));
    let quote = "<blockquote>Only this.</blockquote>";
    assert_eq!(own(quote), [Block::Quote(vec![paragraph("Only this.")])]);
}

#[test]
fn a_page_of_any_size_is_read_once_through_or_as_text_alone() {
    for piece in [
        "<a href=http://a",
        "<!--",
        "<style>",
        "<",
        "&",
        "<p>",
        "<li>",
        "<ul>",
        "<blockquote>",
        "<table><tr><td>",
        "<table><tr><td>a<td>b",
        "<td>",
        "<pre>",
        "</li>",
        "<b>",
        "<b>a</b>",
        "<a href=http://a>b</a>",
        "<img src=cid:a>",
        "<blockquote>a<img src=cid:a>",
        "<br>",
        "a<br>",
        "<div>&nbsp;</div>",
        "<td>a<div>&nbsp;</div>",
        "&nbsp",
        "<div style=display:none>",
    ] {
        let page = piece.repeat((1 << 20) / piece.len());
        let pieces = read([page]).map_or(0, |page| page.own.len() + page.quoted.len());
        assert!(pieces <= MOST, "{piece}");
    }
}
