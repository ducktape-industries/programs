//! The ways model offers a person to give its pool an account, read from model-wire's catalog alone:
//! each provider's key or plan sign-in, in the language its reader reads, a page at a time, and the page a
//! plan's sign-in opens for what its signer drew, with the loopback address it returns to.
use ::program::{Error, QueryCtx, invalid};
use abi::role::halo::MAX_PAGE;
use model_wire::sign_in::{Entry, OFFERINGS, Said, way};
use store::{PageRequest, PageResponse};

use crate::sign_in::{Offered, Opening};

fn listed(languages: &[String]) -> impl Iterator<Item = Offered> + use<> {
    let korean = abi::locale::pick(languages, "en", &["ko"]) == "ko";
    let worded = move |said: Said| match korean {
        true => said.korean.to_owned(),
        false => said.english.to_owned(),
    };
    OFFERINGS.iter().flat_map(move |offering| {
        offering.ways.iter().map(move |way| {
            let plan = match &way.entry {
                Entry::Plan(plan) => Some(*plan),
                Entry::Key(_) => None,
            };
            Offered {
                provider: offering.provider.word().to_owned(),
                provider_name: offering.name.to_owned(),
                way: way.id.to_owned(),
                name: worded(way.name),
                plan: plan.is_some(),
                terms: plan.and_then(|plan| plan.terms).map(worded),
            }
        })
    })
}

fn page_of(
    languages: &[String],
    page: &PageRequest,
) -> Result<(Vec<Offered>, Option<Vec<u8>>), Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    let skip = match &page.after {
        None => 0,
        Some(after) => {
            let (provider, way): (String, String) =
                abi::decode(after).map_err(|_| invalid("a page cursor does not decode"))?;
            let at = listed(languages)
                .position(|offered| offered.provider == provider && offered.way == way);
            at.ok_or_else(|| {
                invalid(format!(
                    "model offers no way {provider}/{way} to page after"
                ))
            })? + 1
        }
    };
    let limit = usize::try_from(page.limit()).unwrap_or(usize::MAX);
    let items: Vec<Offered> = listed(languages).skip(skip).take(limit).collect();
    let more = listed(languages).count() > skip + items.len();
    let next = match (more, items.last()) {
        (true, Some(last)) => Some(abi::encode(&(last.provider.clone(), last.way.clone()))),
        _ => None,
    };
    Ok((items, next))
}

pub(crate) fn ways(
    ctx: &QueryCtx,
    languages: &[String],
    page: &PageRequest,
) -> Result<PageResponse<Offered>, Error> {
    let (items, next) = page_of(languages, page)?;
    Ok(PageResponse {
        height: ctx.env().height,
        items,
        next,
    })
}

pub(crate) fn opening(
    provider: &str,
    way_id: &str,
    challenge: &str,
    state: &str,
    nonce: &str,
) -> Option<Opening> {
    let Entry::Plan(plan) = &way(provider, way_id)?.entry else {
        return None;
    };
    let back = match plan.comes_back_here() {
        true => plan.redirect_uri.to_owned(),
        false => String::new(),
    };
    Some(Opening {
        url: plan.authorize(challenge, state, nonce),
        back,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_is_listed_once_a_page_at_a_time() {
        let every: Vec<Offered> = listed(&[]).collect();
        let mut paged = Vec::new();
        let mut after = None;
        loop {
            let asked = PageRequest {
                after: after.clone(),
                limit: Some(2),
            };
            let (items, next) = page_of(&[], &asked).unwrap();
            assert!(items.len() <= 2);
            paged.extend(items);
            match next {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        assert_eq!(paged, every);
        let ways: Vec<(&str, &str)> = every
            .iter()
            .map(|offered| (offered.provider.as_str(), offered.way.as_str()))
            .collect();
        assert!(ways.contains(&("openai", "chatgpt")));
        assert!(ways.contains(&("anthropic", "anthropic-key")));
        let stranger = PageRequest {
            after: Some(abi::encode(&("nobody".to_owned(), "none".to_owned()))),
            limit: None,
        };
        assert!(page_of(&[], &stranger).is_err());
    }

    #[test]
    fn a_way_is_worded_in_the_language_its_reader_reads_and_is_the_same_way() {
        let written = |tags: &[&str]| {
            let tags: Vec<String> = tags.iter().map(|tag| (*tag).to_owned()).collect();
            listed(&tags).collect::<Vec<Offered>>()
        };
        let english = written(&[]);
        assert_eq!(written(&["ja-JP"]), english);
        assert_eq!(written(&["en-US", "ko-KR"]), english);
        let hangul = |text: &str| text.chars().any(|c| ('가'..='힣').contains(&c));
        for (korean, english) in written(&["ko-KR", "en-US"]).iter().zip(&english) {
            assert!(hangul(&korean.name), "{}", korean.name);
            assert!(!hangul(&english.name), "{}", english.name);
            let terms = (korean.terms.as_deref(), english.terms.as_deref());
            assert!(match terms {
                (Some(korean), Some(english)) => hangul(korean) && !hangul(english),
                (korean, english) => korean == english,
            });
            let same = Offered {
                name: english.name.clone(),
                terms: english.terms.clone(),
                ..korean.clone()
            };
            assert_eq!(same, *english);
        }
        assert_eq!(written(&["ko"])[0].name, "Claude 구독");
    }

    #[test]
    fn a_plan_opens_its_page_for_the_drawn_challenge_and_a_key_opens_none() {
        let opened = opening(
            "openai",
            "chatgpt",
            "the-challenge",
            "the-state",
            "the-nonce",
        )
        .unwrap();
        assert!(opened.url.contains("code_challenge=the-challenge"));
        assert!(opened.url.contains("state=the-state"));
        assert!(
            opened.back.starts_with("http://localhost:")
                || opened.back.starts_with("http://127.0.0.1:")
        );
        assert_eq!(opening("openai", "openai-key", "c", "s", "n"), None);
        assert_eq!(opening("openai", "no-such-way", "c", "s", "n"), None);
        let claude = opening("anthropic", "claude", "c", "s", "n").unwrap();
        assert!(
            claude.back.is_empty(),
            "claude's page shows a code to paste"
        );
    }
}
