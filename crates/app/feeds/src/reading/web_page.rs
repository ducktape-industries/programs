//! A web page, which is no feed itself and often names the one it has.
use super::LINK_BYTES;

/// Whether a page is one, by which of its first marks comes first.
pub(crate) fn is_one(page: &str) -> bool {
    const FAR_ENOUGH: usize = 4_000;
    let begins = page[..page.floor_char_boundary(FAR_ENOUGH)].to_ascii_lowercase();
    let first = |marks: &[&str]| marks.iter().filter_map(|mark| begins.find(mark)).min();
    let web = first(&["<!doctype html", "<html"]);
    let feed = first(&["<rss", "<feed", "<rdf"]).unwrap_or(usize::MAX);
    web.is_some_and(|web| web < feed)
}

/// The address of the first feed or calendar a web page names as its own, as it is written there.
pub(crate) fn feed_named(page: &str) -> Option<String> {
    const KINDS: [&str; 4] = [
        "application/rss+xml",
        "application/atom+xml",
        "application/feed+json",
        "text/calendar",
    ];
    if !is_one(page) {
        return None;
    }
    let lower = page.to_ascii_lowercase();
    let mut from = 0;
    while let Some(opens) = lower[from..].find("<link") {
        let opens = from + opens;
        let closes = opens + lower[opens..].find('>')?;
        let mark = &lower[opens..closes];
        let is_a_feeds = mark.contains("alternate") && KINDS.iter().any(|kind| mark.contains(kind));
        if is_a_feeds && let Some(at) = value_of(&page[opens..closes], mark, "href") {
            return Some(at);
        }
        from = closes;
    }
    None
}

/// What an attribute of a mark says, given the mark in small letters too.
fn value_of(mark: &str, lower: &str, name: &str) -> Option<String> {
    let at = lower.find(&format!("{name}="))? + name.len() + 1;
    let said = &mark[at..];
    let said = match said.chars().next()? {
        quote @ ('"' | '\'') => said[1..].split(quote).next()?,
        _ => said.split(char::is_whitespace).next()?,
    };
    let said = said.trim();
    let is_an_address = (1..=LINK_BYTES).contains(&said.len());
    is_an_address.then(|| said.replace("&amp;", "&"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_web_page_leads_to_the_first_feed_it_names() {
        let page = "\n\n<!DOCTYPE html>\n<HTML><head><link rel=stylesheet href=a.css>\
            <LINK\n  rel=\"alternate\" type=\"application/json\" href=\"/data.json\">\
            <link href='/feed?a=1&amp;b=2' rel='alternate' type='application/atom+xml'>\
            <link rel=\"alternate\" type=\"application/rss+xml\" href=\"/rss\">";
        assert_eq!(feed_named(page).unwrap(), "/feed?a=1&b=2");
        let bare = "<html><link rel=alternate type=application/rss+xml href=rss /></html>";
        assert_eq!(feed_named(bare).unwrap(), "rss");
        assert_eq!(feed_named("<html><head></head></html>"), None);
    }

    #[test]
    fn a_feed_that_quotes_a_web_page_is_none() {
        let feed = "<?xml version=\"1.0\"?><rss><channel><description><![CDATA[<html>\
            <link rel=alternate type=application/rss+xml href=rss>]]></description></channel></rss>";
        assert_eq!(feed_named(feed), None);
    }
}
