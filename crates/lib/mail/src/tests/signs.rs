//! Signs as pages write them, by name and by number.
use super::*;

#[test]
fn a_sign_reads_wherever_it_stands() {
    let reads = |written: &str, said: &str| assert_eq!(read(written), said, "{written}");
    reads("&nbsp;", "\u{a0}");
    reads("&nbsp;&zwnj;&nbsp;&zwnj;", "\u{a0}\u{200c}\u{a0}\u{200c}");
    reads("Hello&nbsp;Dana,", "Hello\u{a0}Dana,");
    reads("(&copy;2026)&trade;", "(©2026)™");
    reads("&CounterClockwiseContourIntegral;", "\u{2233}");
    reads("&rsquo;&#8217;&#x2019;&#X2019;&#146;", "’’’’’");
    reads("&#0;&#xD800;&#99999999999;", "\u{fffd}\u{fffd}\u{fffd}");
}

#[test]
fn a_sign_without_its_semicolon_reads_where_its_name_ends() {
    let reads = |written: &str, said: &str| assert_eq!(read(written), said, "{written}");
    reads("&nbsp", "\u{a0}");
    reads("&nbsp&nbsp;&amp", "\u{a0}\u{a0}&");
    reads("&copy=&copy;=", "&copy=©=");
    reads("&#160-&#xa0-", "\u{a0}-\u{a0}-");
    reads(
        "https://example.com/?a=1&copy=2&region=3",
        "https://example.com/?a=1&copy=2&region=3",
    );
}

#[test]
fn what_names_no_sign_stays_as_it_is() {
    for written in [
        "&", "&&", "AT&T", "a & b", "&;", "&#;", "&#x;", "&hmm;", "&zwnj", "nbsp;",
    ] {
        assert_eq!(read(written), written);
    }
    assert_eq!(read("&amp;nbsp;"), "&nbsp;");
}

#[test]
fn every_name_reads_as_its_sign_and_no_sign_is_longer() {
    assert!(NAMES.is_sorted_by(|(name, _), (next, _)| name < next));
    for (name, sign) in &NAMES {
        assert_eq!(read(&format!("&{name}")), *sign, "{name}");
        assert!(sign.len() <= "&".len() + name.len(), "{name}");
    }
}

#[test]
fn what_has_no_width_is_blank() {
    for words in ["", " ", "\u{a0}", " \u{a0}\u{200c} ", "\u{200b}"] {
        assert!(is_blank(words), "{words}");
    }
    for words in ["-", "a\u{a0}", "&nbsp;"] {
        assert!(!is_blank(words), "{words}");
    }
}
