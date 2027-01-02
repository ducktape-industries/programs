//! Mails as they arrive, read as a person sees them.
use super::*;

const REVIEW: &str = "Authentication-Results: mx.example.net; dkim=pass header.d=example.com; dmarc=pass\r\n\
Received: from mail.example.com by mx.example.net\r\n\
Authentication-Results: elsewhere.example; dmarc=fail\r\n\
From: \"Dana Kim\" <dana@example.com>\r\n\
To: support@example.org\r\n\
Cc: Lee <lee@example.com>\r\n\
Subject: =?UTF-8?B?66as67ew?= of the build\r\n\
Date: Sun, 27 Dec 2026 09:30:00 +0900\r\n\
Message-ID: <one@example.com>\r\n\
References: <zero@example.com> <thread.7.ab12@example.org>\r\n\
In-Reply-To: <thread.7.ab12@example.org>\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=b\r\n\
\r\n\
--b\r\n\
Content-Type: text/plain; charset=utf-8\r\n\
\r\n\
We need a demo account.\r\n\
\r\n\
On Sat, support wrote:\r\n\
> Which build?\r\n\
> The first?\r\n\
--b\r\n\
Content-Type: text/csv\r\n\
Content-Disposition: attachment; filename=\"../../steps.csv\"\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
YSxiCg==\r\n\
--b--\r\n";

fn person(name: &str, address: &str) -> Person {
    Person {
        name: name.into(),
        address: address.into(),
    }
}

#[test]
fn a_mail_reads_as_who_wrote_what_with_its_files() {
    let mail = read(REVIEW.as_bytes()).unwrap();
    assert_eq!(mail.from, person("Dana Kim", "dana@example.com"));
    assert_eq!(mail.to, [person("", "support@example.org")]);
    assert_eq!(mail.cc, [person("Lee", "lee@example.com")]);
    assert_eq!(mail.subject, "리뷰 of the build");
    assert_eq!(mail.written, Some(1_798_331_400_000));
    assert_eq!(mail.id.as_deref(), Some("one@example.com"));
    assert_eq!(
        mail.refers,
        ["zero@example.com", "thread.7.ab12@example.org"]
    );
    let [file] = mail.files.as_slice() else {
        panic!("{:?}", mail.files)
    };
    assert_eq!(file.name, "steps.csv");
    assert_eq!(file.content_type, "text/csv");
    assert_eq!(file.bytes, b"a,b\n");
}

#[test]
fn the_topmost_header_is_the_one_the_last_server_wrote() {
    let results = top_header(REVIEW.as_bytes(), "authentication-results").unwrap();
    assert!(results.starts_with("mx.example.net;"), "{results}");
    assert!(results.contains("dmarc=pass"), "{results}");
}

#[test]
fn a_list_shows_what_a_mail_says_itself() {
    let mail = read(REVIEW.as_bytes()).unwrap();
    let shown = envelope(&mail, Sender::Confirmed);
    assert_eq!(shown.first_words, "We need a demo account.");
    assert_eq!(shown.files, 1);
    let (own, quoted) = quoted_after(&mail.text);
    assert_eq!(own, "We need a demo account.");
    assert!(quoted.starts_with("On Sat, support wrote:"), "{quoted}");
}

#[test]
fn a_list_shows_the_first_words_of_a_long_mail_in_one_line() {
    let long = " one  two\n\nthree".repeat(FIRST_WORDS);
    let shown: String = one_line(&long).chars().take(FIRST_WORDS).collect();
    assert_eq!(first_words(&long), shown);
    assert_eq!(first_words(" \n"), "");
}

#[test]
fn a_quote_that_is_answered_line_by_line_stays_where_it_stands() {
    let text = "> Which build?\nThe second.";
    assert_eq!(quoted_after(text), (text, ""));
    assert_eq!(quoted_after("Only this."), ("Only this.", ""));
}

#[test]
fn a_page_reads_as_text_and_its_pictures_elsewhere_are_counted() {
    let mail = "From: a@example.com\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
        <p>Hello <b>there</b></p><script>x()</script>\
        <IMG SRC=\"https://example.com/open.gif\"><img alt=x src='cid:logo'>";
    let mail = read(mail.as_bytes()).unwrap();
    assert!(mail.text.contains("Hello there"), "{:?}", mail.text);
    assert!(!mail.text.contains("x()"), "{:?}", mail.text);
    assert_eq!(mail.pictures_elsewhere, 1);
}

const CHART: &str = "From: a@example.com\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/related; boundary=b\r\n\
\r\n\
--b\r\n\
Content-Type: text/html; charset=utf-8\r\n\
\r\n\
<p>Before</p><img src=\"cid:chart&amp;1%40example.com\" alt=\"The chart\"><img src=cid:none alt=None>\
<div style=display:none><img src=cid:unseen></div><img src=cid:drawing>\r\n\
--b\r\n\
Content-Type: image/PNG; name=chart.png\r\n\
Content-ID: <chart&1@example.com>\r\n\
Content-Disposition: inline\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
YSxiCg==\r\n\
--b\r\n\
Content-Type: image/png; name=unseen.png\r\n\
Content-ID: <unseen>\r\n\
\r\n\
b\r\n\
--b\r\n\
Content-Type: image/svg+xml; name=drawing.svg\r\n\
Content-ID: <drawing>\r\n\
\r\n\
c\r\n\
--b--\r\n";

#[test]
fn a_picture_the_page_shows_stands_in_it_and_any_other_is_a_file() {
    let mail = read(CHART.as_bytes()).unwrap();
    let [picture] = mail.pictures.as_slice() else {
        panic!("{:?}", mail.pictures)
    };
    assert_eq!(picture.id, "chart&1@example.com");
    assert_eq!(picture.file.name, "chart.png");
    assert_eq!(picture.file.content_type, "image/png");
    assert_eq!(picture.file.bytes, b"a,b\n");
    let mut files: Vec<_> = mail.files.iter().map(|file| file.name.as_str()).collect();
    files.sort_unstable();
    assert_eq!(files, ["drawing.svg", "unseen.png"]);
    let shown: Vec<_> = mail.page.pictures().collect();
    assert_eq!(shown, ["chart&1@example.com"]);
    assert_eq!(mail.page.own.len(), 3, "{:?}", mail.page);
}

#[test]
fn a_carrier_lays_no_page_out_and_counts_the_files_alone() {
    let mail = glance(CHART.as_bytes()).unwrap();
    assert_eq!(mail.page, Page::default());
    assert_eq!(envelope(&mail, Sender::Us).files, 1);
}

#[test]
fn a_mail_of_words_alone_is_laid_out_as_it_is_written() {
    let mail = read(REVIEW.as_bytes()).unwrap();
    assert_eq!(mail.page, Page::of(&mail.text));
}

#[test]
fn a_page_too_full_to_lay_out_is_its_text() {
    let page = "<p>a</p>".repeat(20_000);
    let mail = format!("From: a@example.com\r\nContent-Type: text/html\r\n\r\n{page}");
    let mail = read(mail.as_bytes()).unwrap();
    assert_eq!(mail.page.own.len(), 1);
    assert_eq!(mail.page, Page::of(&mail.text));
}

#[test]
fn a_tag_that_never_ends_is_looked_through_up_to_the_next_one() {
    assert_eq!(
        fetched_pictures("<img <IMG Src='HTTPS://example.com/a.png'>"),
        1
    );
    assert_eq!(
        fetched_pictures("<img src=//example.com/a.png <img alt=안녕"),
        1
    );
    assert_eq!(fetched_pictures(&"<img".repeat(1 << 20)), 0);
}

#[test]
fn a_mail_in_an_older_character_set_reads() {
    let mut mail =
        b"From: a@example.com\r\nContent-Type: text/plain; charset=euc-kr\r\n\r\n".to_vec();
    mail.extend([0xbe, 0xc8, 0xb3, 0xe7]);
    assert_eq!(read(&mail).unwrap().text, "안녕");
}

#[test]
fn an_address_is_pressed_as_far_as_it_is_read() {
    let named = |text: &str| -> Vec<String> {
        let places = addresses(text).into_iter();
        places.map(|place| text[place].to_owned()).collect()
    };
    let said = "See https://example.com/a?b=1&c=2.\n(or HTTPS://example.com/b), 여기https://example.com/안녕";
    let read = [
        "https://example.com/a?b=1&c=2.",
        "HTTPS://example.com/b",
        "https://example.com/안녕",
    ];
    assert_eq!(named(said), read);
    let between = "the build <https://example.com/build/7>, \"https://example.com\"";
    let read = ["https://example.com/build/7", "https://example.com"];
    assert_eq!(named(between), read);
    let none: [String; 0] = [];
    assert_eq!(
        named("https:// https://. http://a.example mailto:a@example.com"),
        none
    );
    let marks = format!("https://example.com{}", ")".repeat(1 << 20));
    assert_eq!(named(&marks), none);
}

#[test]
fn no_mark_turns_what_is_read_into_something_else() {
    let page = "From: \"\u{2067}Mina\u{2069} \u{202e}Park\" <mina@example.com>\r\n\
        Subject: Paid\u{202e} invoice\r\n\
        Content-Type: text/html; charset=utf-8\r\n\r\n\
        <p>&#8238;https://example.com/moc.elpmaxe//:sptth\u{202a}</p>";
    let mail = read(page.as_bytes()).unwrap();
    assert_eq!(mail.text, "https://example.com/moc.elpmaxe//:sptth");
    assert_eq!(mail.from.name, "Mina Park");
    assert_eq!(mail.subject, "Paid invoice");
    assert_eq!(file_name("bill\u{202e}fdp.exe"), "billfdp.exe");
}
