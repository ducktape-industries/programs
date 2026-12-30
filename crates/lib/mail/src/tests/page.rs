//! Pages as mail programs write them, read as text.
use super::text;

#[test]
fn a_page_reads_line_by_line() {
    let page = "<html><head><title>The build</title><style>p > a { color: red }</style></head>\
        <body><div>Hello&nbsp;Dana,</div><div><br></div>\r\n  <div>the build &amp; its <b>log</b>\
        <i>s</i>:</div><ul><li>one<li>two</ul><table><tr><td>3</td><td>4</td></tr></table>\
        <script>if (a<b) x('<p>');</script><P>Bye</P><!-- <p>no --><p>5 < 6</p></body></html>";
    let said = "Hello\u{a0}Dana,\n\nthe build & its logs:\none\ntwo\n3 4\n\nBye\n\n5 < 6";
    assert_eq!(text(page).trim(), said);
}

#[test]
fn a_blank_line_reads_as_one_gap() {
    for blank in ["&nbsp;", "&nbsp;&zwnj;"] {
        let page = format!(
            "<div>One</div><div>{blank}</div><div>{blank}<br>{blank}</div><div>Two</div>{blank}"
        );
        assert_eq!(text(&page).trim(), "One\n\nTwo", "{blank}");
    }
}

#[test]
fn a_link_says_where_it_leads() {
    let reads = |page: &str, said: &str| assert_eq!(text(page), said, "{page}");
    reads(
        "See <A data-href=x HREF = 'https://example.com/?a=1&amp;href=2'>the <b>build</b></A>.",
        "See the build <https://example.com/?a=1&href=2>.",
    );
    reads(
        "<a href=https://example.com/>example.com</a> <a href=\"https://example.com/\">https://example.com</a>",
        "example.com <https://example.com/> https://example.com",
    );
    reads(
        "<a href=\"https://example.com/x\"><img src=x></a>",
        "<https://example.com/x>",
    );
    reads(
        "&nbsp;<a href=\"https://example.com/x\"><div>https://example.com/x</div></a>",
        "https://example.com/x\n",
    );
    reads(
        "<a href=\"javascript:x()\">a</a><a name=b>b</a><a>c</a>",
        "abc",
    );
    reads(
        "<a href=\"https://a.example\">a <a href=\"https://b.example\">b</a>",
        "a <https://a.example>b <https://b.example>",
    );
}

#[test]
fn a_page_of_any_size_is_read_once_through() {
    for piece in [
        "<a href=http://a",
        "<!--",
        "<style>",
        "<",
        "&",
        "<p>",
        "<a href=http://a>b</a>",
    ] {
        let page = piece.repeat((1 << 20) / piece.len());
        assert!(text(&page).len() <= page.len(), "{piece}");
    }
}
