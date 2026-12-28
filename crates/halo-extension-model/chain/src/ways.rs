//! The ways model offers a person to give its pool an account, in the language its reader reads, a page
//! at a time: each provider's key or plan sign-in, from model-wire's catalog; and the page a catalog
//! plan's sign-in opens for what its signer drew, with the loopback address it returns to.
use ::program::{Error, QueryCtx, invalid};
use abi::role::halo::MAX_PAGE;
use contract::sign_in::{Offered, Opening};
use model_wire::sign_in::{self, Entry, OFFERINGS};
use store::{PageRequest, PageResponse};

use crate::sentences::PACK;

fn called(way: &sign_in::Way) -> String {
    let brand = way.brand;
    match way.entry {
        Entry::Plan(_) => say!(subscription, brand),
        Entry::Key(_) => say!(api_key, brand),
    }
}

/// What a person calls a provider, and its own word where none is offered under it.
pub(crate) fn provider_name(provider: &str) -> &str {
    match sign_in::offering(provider) {
        Some(offering) => offering.name,
        None => provider,
    }
}

fn offered() -> Vec<Offered> {
    let ways = OFFERINGS.iter().flat_map(|offering| {
        offering.ways.iter().map(move |way| Offered {
            provider: offering.provider.word().to_owned(),
            provider_name: offering.name.to_owned(),
            way: way.id.to_owned(),
            name: called(way),
            plan: matches!(way.entry, Entry::Plan(_)),
            terms: None,
        })
    });
    ways.collect()
}

fn page_of(
    listed: Vec<Offered>,
    page: &PageRequest,
) -> Result<(Vec<Offered>, Option<Vec<u8>>), Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    let skip = match &page.after {
        None => 0,
        Some(after) => {
            let (provider, way): (String, String) =
                abi::decode(after).map_err(|_| invalid("a page cursor does not decode"))?;
            let at = (listed.iter())
                .position(|offered| offered.provider == provider && offered.way == way);
            at.ok_or_else(|| {
                invalid(format!(
                    "model offers no way {provider}/{way} to page after"
                ))
            })? + 1
        }
    };
    let limit = usize::try_from(page.limit()).unwrap_or(usize::MAX);
    let every = listed.len();
    let items: Vec<Offered> = listed.into_iter().skip(skip).take(limit).collect();
    let more = every > skip + items.len();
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
    let (items, next) = page_of(PACK.speech(languages).saying(offered), page)?;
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
) -> Option<Opening> {
    let Entry::Plan(plan) = &sign_in::way(provider, way_id)?.entry else {
        return None;
    };
    let back = match plan.comes_back_here() {
        true => plan.redirect_uri.to_owned(),
        false => String::new(),
    };
    Some(Opening {
        url: plan.authorize(challenge, state),
        back,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_is_listed_once_a_page_at_a_time() {
        let every = offered();
        let mut paged = Vec::new();
        let mut after = None;
        loop {
            let asked = PageRequest {
                after: after.clone(),
                limit: Some(2),
            };
            let (items, next) = page_of(offered(), &asked).unwrap();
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
        assert!(page_of(offered(), &stranger).is_err());
    }

    #[test]
    fn a_way_is_worded_in_the_language_its_reader_reads_and_is_the_same_way() {
        let written = |tags: &[&str]| {
            let tags: Vec<String> = tags.iter().map(|tag| (*tag).to_owned()).collect();
            PACK.speech(&tags).saying(offered)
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
        let opened = opening("openai", "chatgpt", "the-challenge", "the-state").unwrap();
        assert!(opened.url.contains("code_challenge=the-challenge"));
        assert!(opened.url.contains("state=the-state"));
        assert!(
            opened.back.starts_with("http://localhost:")
                || opened.back.starts_with("http://127.0.0.1:")
        );
        assert_eq!(opening("openai", "openai-key", "c", "s"), None);
        assert_eq!(opening("openai", "no-such-way", "c", "s"), None);
        let claude = opening("anthropic", "claude", "c", "s").unwrap();
        assert!(
            claude.back.is_empty(),
            "claude's page shows a code to paste"
        );
    }
}
