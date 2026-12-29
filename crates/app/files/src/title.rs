//! What a web page calls itself: the words of its title element, read off its head.

pub(crate) fn of_page(html: &str) -> Option<String> {
    let lowered = html.to_ascii_lowercase();
    let opened = lowered.find("<title")?;
    let starts = opened + lowered[opened..].find('>')? + 1;
    let ends = starts + lowered[starts..].find("</title")?;
    let words: Vec<&str> = html[starts..ends].split_whitespace().collect();
    let title = unescaped(&words.join(" "));
    (!title.is_empty()).then_some(title)
}

fn unescaped(escaped: &str) -> String {
    let mut out = String::with_capacity(escaped.len());
    let mut rest = escaped;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let reference = rest.find(';').map(|end| (&rest[1..end], end + 1));
        let character = reference.and_then(|(named, len)| Some((character_of(named)?, len)));
        match character {
            Some((character, len)) => {
                out.push(character);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn character_of(reference: &str) -> Option<char> {
    let numbered = match reference.strip_prefix('#') {
        Some(number) => match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => number.parse().ok(),
        },
        None => None,
    };
    if let Some(number) = numbered {
        return char::from_u32(number);
    }
    match reference {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::of_page;

    #[test]
    fn a_page_is_called_by_its_title_element_with_spaces_folded_and_references_read() {
        assert_eq!(
            of_page(
                "<head><title lang=\"ko\">거대로봇\n  2인3각 &lt;main&gt; &#x41;&quot;</title>"
            ),
            Some("거대로봇 2인3각 <main> A\"".to_owned())
        );
        assert_eq!(of_page("<title>  </title>"), None);
        assert_eq!(of_page("<title>unclosed"), None);
        assert_eq!(
            of_page("<title>Tom &amp Jerry &unknown;</title>"),
            Some("Tom &amp Jerry &unknown;".to_owned())
        );
    }
}
