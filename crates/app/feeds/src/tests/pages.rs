//! Pages as the world writes them, and as somebody would who wants a validator to stand still.
use crate::How;
use crate::reading::{Item, read};
use crate::text::{cut, of_html};

fn items(page: &str) -> Vec<Item> {
    read(&How::Standard, page).unwrap().items
}

fn refused(page: &str) -> String {
    read(&How::Standard, page).unwrap_err()
}

#[test]
fn an_atom_page_reads_as_its_entries_the_oldest_first() {
    let page = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:media="http://search.yahoo.com/mrss/" xml:lang="en-US">
  <id>tag:github.com,2008:/acme/kit/releases</id>
  <title>Release notes from kit</title>
  <author><name>acme</name></author>
  <entry>
    <id>tag:github.com,2008:Repository/1/v2</id>
    <updated>2026-12-29T19:07:00Z</updated>
    <link rel="self" href="https://example.org/self"/>
    <link rel="alternate" type="text/html" href="https://example.org/v2?a=1&amp;b=2"/>
    <title>v2 &amp; more</title>
    <media:title>a picture</media:title>
    <content type="html">&lt;h2&gt;Fixed&lt;/h2&gt;
&lt;ul&gt;
&lt;li&gt;&lt;p&gt;a &lt;code&gt;Vec&amp;lt;u8&amp;gt;&lt;/code&gt;&lt;/p&gt;&lt;/li&gt;
&lt;li&gt;another&lt;/li&gt;
&lt;/ul&gt;</content>
    <author><uri>https://example.org</uri><name>mina</name></author>
    <source><id>elsewhere</id><title>Elsewhere</title></source>
  </entry>
  <entry>
    <id>tag:github.com,2008:Repository/1/v1</id>
    <title type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml">v1 <b>first</b></div></title>
    <summary type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml">1 &lt; 2<br/>so</div></summary>
  </entry>
</feed>"#;
    let [first, second]: [Item; 2] = items(page).try_into().unwrap();
    assert_eq!(
        (first.title.as_str(), first.text.as_str()),
        ("v1 first", "1 < 2\nso")
    );
    let expected = Item {
        id: "tag:github.com,2008:Repository/1/v2".into(),
        title: "v2 & more".into(),
        author: "mina".into(),
        link: "https://example.org/v2?a=1&b=2".into(),
        written: Some(1_798_571_220_000),
        text: "Fixed\n- a Vec<u8>\n- another".into(),
        stands: None,
        ends: None,
    };
    assert_eq!(second, expected);
    let prefixed = r#"<a:feed xmlns:a="http://www.w3.org/2005/Atom"><a:entry><a:id>1</a:id>
        <title>not of Atom</title><a:title>of Atom</a:title></a:entry></a:feed>"#;
    assert_eq!(items(prefixed)[0].title, "of Atom");
}

#[test]
fn an_rss_page_reads_by_its_own_names_and_the_two_it_borrows() {
    let page = r#"<rss version="2.0"><channel>
  <title>News</title><link>https://example.org</link>
  <item>
    <title><![CDATA[A & B&nbsp;<em>now</em>]]></title>
    <atom:link href="https://example.org/feed"/>
    <link>https://example.org/1?a=1&b=2</link>
    <itunes:title>an episode</itunes:title>
    <description>Short &hellip;</description>
    <content:encoded><![CDATA[<p>Long</p><script>if (a<b) {}</script><p>words</p>]]></content:encoded>
    <dc:creator>Mina</dc:creator>
    <pubDate>Tue, 29 Dec 2026 19:07:00 GMT</pubDate>
  </item>
  <item><description>Only words
  of two lines</description></item>
</channel></rss>"#;
    let [words, news]: [Item; 2] = items(page).try_into().unwrap();
    assert_eq!(
        (words.title.as_str(), words.id.as_str()),
        ("Only words of two lines", "Only words of two lines")
    );
    let expected = Item {
        id: "https://example.org/1?a=1&b=2".into(),
        title: "A & B now".into(),
        author: "Mina".into(),
        link: "https://example.org/1?a=1&b=2".into(),
        written: Some(1_798_571_220_000),
        text: "Long\nwords".into(),
        stands: None,
        ends: None,
    };
    assert_eq!(news, expected);
    let of_1999 = r#"<rdf:RDF xmlns:rdf="r"><channel rdf:about="c"><title>N</title></channel>
        <item rdf:about="1"><title>One</title><link>https://example.org/one</link></item></rdf:RDF>"#;
    assert_eq!(items(of_1999)[0].id, "https://example.org/one");
}

#[test]
fn a_json_feed_reads_by_its_names() {
    let page = r#"{"version": "https://jsonfeed.org/version/1.1", "items": [
        {"id": 2, "content_html": "<p>Two</p>", "url": "https://example.org/2",
         "authors": [{"name": "Mina"}], "date_published": "2026-12-30T04:07:00+09:00"},
        {"id": "1", "title": "One", "content_text": "a < b"}]}"#;
    let [one, two]: [Item; 2] = items(page).try_into().unwrap();
    assert_eq!((one.title.as_str(), one.text.as_str()), ("One", "a < b"));
    assert_eq!(
        (two.id.as_str(), two.title.as_str(), two.author.as_str()),
        ("2", "Two", "Mina")
    );
    assert_eq!(two.written, Some(1_798_571_220_000));
    assert!(refused(r#"{"items": []}"#).contains("no JSON Feed"));
}

#[test]
fn a_page_that_says_its_oldest_first_is_left_in_that_order() {
    let item = |n: u32| {
        format!("<item><guid>{n}</guid><pubDate>2{n} Dec 2026 00:00:00 GMT</pubDate></item>")
    };
    let ids =
        |page: String| -> Vec<String> { items(&page).into_iter().map(|item| item.id).collect() };
    for order in [[1, 2, 3], [3, 2, 1]] {
        assert_eq!(
            ids(format!("<rss>{}</rss>", order.map(item).concat())),
            ["1", "2", "3"]
        );
    }
    assert_eq!(items(&format!("<rss>{}</rss>", item(4)))[0].title, "4");
}

#[test]
fn what_is_no_feed_says_what_it_is() {
    for (page, says) in [
        ("", "neither XML nor JSON"),
        ("Not found", "neither XML nor JSON"),
        ("<!DOCTYPE html><HTML><head></head></HTML>", "a web page"),
        ("<urlset><url/></urlset>", "`urlset`"),
        ("<rss><channel><item><title>One</title>", "breaks off"),
        ("<rss><channel></rss>", "breaks off"),
        ("{]", "no JSON"),
    ] {
        let said = refused(page);
        assert!(said.contains(says), "{page}: {said}");
    }
}

/// Each is a page of the greatest length that costs more than its length where a reader builds a tree,
/// puts entities in, or looks from each of its marks to the end.
#[test]
fn a_page_costs_no_more_than_its_length() {
    let fill = |with: &str| with.repeat(crate::PAGE_AT_MOST / with.len());
    let defined = r#"<!DOCTYPE rss [<!ENTITY a "aaaaaaaa"><!ENTITY b "&a;&a;">]>
        <rss><item><title>x&b;</title></item></rss>"#;
    assert_eq!(items(defined)[0].title, "x&b;");
    let deep = format!("<rss><item><title>{}", fill("<b>"));
    assert!(refused(&deep).contains("breaks off"));
    let named = format!("<rss><item {}/></rss>", fill("a='1' "));
    assert_eq!(items(&named), []);
    for of in [
        "<", "&", "<a", "<!--", "<li>", "<script>", "&#", " ", "<a b=\"", "<pre>\n", "&amp;",
    ] {
        let text = fill(of);
        let page = format!(
            "<rss><item><guid>1</guid><description><![CDATA[{text}]]></description></item></rss>"
        );
        assert_eq!(items(&page).len(), 1, "{of}");
    }
}

#[test]
fn html_reads_as_its_words() {
    for (html, words) in [
        ("a<br>b<br/>c", "a\nb\nc"),
        ("<p>one\n two</p>\n\n<p>three</p>", "one two\nthree"),
        ("<pre>  a\n    b</pre>c", "a\n    b\nc"),
        ("<ul><li>a<ul><li>b</li></ul></li></ul>", "- a\n- b"),
        ("<table><tr><td>a</td><td>b</td></tr></table>", "a b"),
        ("Vec<String> < 3 && a", "Vec<String> < 3 && a"),
        (
            "&lt;b&gt; &#x41;&#66; &unknown; &#xD800;",
            "<b> AB &unknown; &#xD800;",
        ),
        ("a <g-emoji alias=\"x\">b</g-emoji>", "a b"),
        ("a<!-- b --> c", "a c"),
        ("한국어<strong>도</strong>", "한국어도"),
    ] {
        assert_eq!(of_html(html), words, "{html}");
    }
    assert_eq!(cut("가나다", 2), "가나…");
    assert_eq!(cut("가나", 2), "가나");
}
