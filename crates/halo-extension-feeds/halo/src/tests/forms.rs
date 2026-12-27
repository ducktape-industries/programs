use feeds::{Form, known};
use serde_json::{Value, json};

use super::NOW;
use crate::fetch::{Came, came, cause, joined};
use crate::{forms, items, page};
use abi::role::halo::http::Response;
use feeds::Why;

fn items_of(form: &Form, text: &str) -> Vec<Value> {
    forms::listed(form, text, NOW)
        .map(|listed| listed.items)
        .unwrap()
}

#[test]
fn a_part_is_found_by_its_steps() {
    let item = json!({
        "title": "Crash",
        "user": {"login": "ada"},
        "labels": [{"name": "bug"}, {"name": "ios"}],
        "closed_at": null,
        "odd.name": 3,
        "locked": false
    });
    let part = |place: &str| items::part(&item, place);
    assert_eq!(part("user.login").as_deref(), Some("ada"));
    assert_eq!(part("labels.*.name").as_deref(), Some("bug, ios"));
    assert_eq!(part("labels.1.name").as_deref(), Some("ios"));
    assert_eq!(part("closed_at|title").as_deref(), Some("Crash"));
    assert_eq!(part("odd.name").as_deref(), Some("3"));
    assert_eq!(part("locked").as_deref(), Some("false"));
    assert_eq!(
        part("https://x.org/{user.login}").as_deref(),
        Some("https://x.org/ada")
    );
    assert_eq!(part("https://x.org/{closed_at}"), None);
    assert_eq!(part(""), None);
    assert!(items::has(&item, "closed_at"));
    assert!(items::has(&item, "closed_at.when"));
    assert!(!items::has(&item, "closed_by"));
    assert!(!items::has(&item, "user.name"));
    assert!(!items::holds_something(&item, "closed_at|locked"));
    assert!(items::holds_something(&item, "user"));
}

#[test]
fn words_are_read_without_the_marks_they_came_in() {
    let plain = |text| {
        let words = items::plain(text);
        words.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    assert_eq!(plain("<p>One &amp; two<br/>three</p>"), "One & two three");
    assert_eq!(plain("a &#39;b&#x27; &quot;c&quot;"), "a 'b' \"c\"");
    assert_eq!(
        plain("Fix Vec<String> where a < b && c"),
        "Fix Vec<String> where a < b && c"
    );
    assert_eq!(plain("<!-- a template -->It crashes"), "It crashes");
}

const RSS: &str = r#"<?xml version="1.0"?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom" xmlns:dc="http://purl.org/dc/elements/1.1/">
<channel><title>News</title><atom:link rel="self" href="https://x.org/rss"/>
<item><title>First &amp; best</title><link>https://x.org/1</link><atom:link rel="self" href="https://x.org/rss#1"/>
<guid isPermaLink="false">one</guid><dc:creator>Ada</dc:creator>
<description><![CDATA[<p>It <b>opened</b></p>]]></description>
<pubDate>Thu, 07 Jan 2027 18:00:00 +1300</pubDate></item>
</channel></rss>"#;

const ATOM: &str = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>Releases</title>
<entry><id>tag:1</id><title>1.0</title><updated>2027-01-07T05:00:00Z</updated>
<link rel="self" href="https://x.org/self"/><link rel="alternate" href="https://x.org/1.0"/>
<author><name>Ada</name></author><content type="html">&lt;p&gt;Out&lt;/p&gt;</content></entry>
<entry><id>tag:2</id><title>1.1</title><updated>2027-01-08T05:00:00Z</updated></entry></feed>"#;

#[test]
fn a_feed_reads_by_what_it_is() {
    let rss = known::rss();
    let recognised = forms::recognised("text/xml", "https://x.org/rss", RSS);
    assert_eq!(recognised, Some(rss.clone()));
    let item = items_of(&rss.form, RSS).remove(0);
    let part = |place: &str| items::part(&item, place).unwrap_or_default();
    assert_eq!(part(&rss.parts.id), "one");
    assert_eq!(part(&rss.parts.title), "First & best");
    assert_eq!(part(&rss.parts.link), "https://x.org/1");
    assert_eq!(part(&rss.parts.who), "Ada");
    assert_eq!(part(&rss.parts.words), "<p>It <b>opened</b></p>");

    let atom = known::atom();
    let recognised = forms::recognised("", "https://x.org/feed", ATOM);
    assert_eq!(recognised, Some(atom.clone()));
    let entries = items_of(&atom.form, ATOM);
    let part = |place: &str| items::part(&entries[0], place).unwrap_or_default();
    assert_eq!(entries.len(), 2);
    assert_eq!(part(&atom.parts.link), "https://x.org/1.0");
    assert_eq!(part(&atom.parts.who), "Ada");
    assert_eq!(part(&atom.parts.words), "<p>Out</p>");
}

#[test]
fn a_sheet_reads_by_the_names_on_top() {
    let sheet = "Title,Notes,Due\r\n\"Paint, blue\",\"say \"\"hi\"\"\",2027-01-07\r\n\r\nNails,,\n";
    let rows = items_of(&Form::Csv, sheet);
    assert_eq!(rows.len(), 2);
    assert_eq!(
        items::part(&rows[0], "Title").as_deref(),
        Some("Paint, blue")
    );
    assert_eq!(
        items::part(&rows[0], "Notes").as_deref(),
        Some("say \"hi\"")
    );
    assert!(items::has(&rows[1], "Due"));
    let read = forms::recognised("text/csv", "https://x.org/export?format=csv", sheet);
    assert_eq!(read.unwrap().parts.title, "Title");
    assert_eq!(
        forms::recognised("text/plain", "https://x.org/a.txt", sheet),
        None
    );
}

#[test]
fn a_page_names_the_feed_beside_it() {
    let page = r#"<!DOCTYPE html><html><head><link rel="stylesheet" href="/a.css">
<LINK REL="alternate" TYPE="application/rss+xml" title="News" HREF="/rss?a=1&amp;b=2"></head>"#;
    assert_eq!(forms::beside(page).as_deref(), Some("/rss?a=1&b=2"));
    assert_eq!(forms::beside("<html><head></head></html>"), None);
    let from = "https://x.org/news/today?x=1";
    assert_eq!(joined(from, "/rss"), "https://x.org/rss");
    assert_eq!(joined(from, "rss"), "https://x.org/news/rss");
    assert_eq!(joined(from, "//y.org/rss"), "https://y.org/rss");
    assert_eq!(joined("https://x.org", "rss"), "https://x.org/rss");
    assert_eq!(joined(from, "?x=2"), "https://x.org/news/today?x=2");
    assert_eq!(joined(from, "http://y.org/rss"), "http://y.org/rss");
    let holds_another = "/sign-on?back=https://x.org/rss";
    assert_eq!(
        joined(from, holds_another),
        "https://x.org/sign-on?back=https://x.org/rss"
    );
}

fn answer(status: u16, headers: &[(&str, &str)]) -> Response {
    let headers = headers.iter();
    Response {
        status,
        headers: headers
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: Vec::new(),
    }
}

#[test]
fn an_answer_says_why_it_is_none() {
    let said = |status, headers: &[(&str, &str)]| came("x.org", &answer(status, headers), NOW);
    let host = || "x.org".to_owned();
    let waits = |until| {
        Came::Not(Why::AskedToWait {
            host: host(),
            until,
        })
    };
    assert_eq!(said(200, &[]), Came::Whole);
    assert_eq!(said(304, &[]), Came::AsItWas);
    assert_eq!(said(302, &[("Location", "/b")]), Came::SentOn("/b".into()));
    assert_eq!(said(429, &[("retry-after", "120")]), waits(NOW + 120_000));
    assert_eq!(said(429, &[]), waits(NOW));
    let a_minute = [("retry-after", "60")];
    assert_eq!(said(403, &a_minute), waits(NOW + 60_000));
    assert_eq!(said(503, &a_minute), waits(NOW + 60_000));
    let spent = [
        ("x-ratelimit-remaining", "0"),
        ("x-ratelimit-reset", "1799298000"),
    ];
    assert_eq!(said(403, &spent), waits(1_799_298_000_000));
    let status = 403;
    assert_eq!(
        said(status, &[]),
        Came::Not(Why::SignIn {
            host: host(),
            status
        })
    );
    let status = 404;
    assert_eq!(
        said(status, &[]),
        Came::Not(Why::Gone {
            host: host(),
            status
        })
    );
    assert!(matches!(said(503, &[]), Came::Not(Why::NoAnswer { .. })));
    assert!(matches!(said(418, &[]), Came::Not(Why::Unreadable { .. })));
}

#[test]
fn an_address_that_does_not_answer_says_what_lies_under_it() {
    let unnamed = "error sending request for url (https://x.org/a): client error (Connect): dns error: \
                   failed to lookup address information: Name or service not known";
    assert_eq!(cause(unnamed), "Name or service not known");
    let inside = "http://10.0.0.1:80/ is not a public address outside this computer's own network";
    assert_eq!(cause(inside), inside);
}

#[test]
fn a_parameter_takes_the_place_of_what_it_said() {
    let turned = page::with_parameter("https://x.org/a?page=1&q=b", "page", "2+3");
    assert_eq!(turned, "https://x.org/a?q=b&page=2%2B3");
    assert_eq!(
        page::with_parameter("https://x.org/a", "c", "d"),
        "https://x.org/a?c=d"
    );
}
