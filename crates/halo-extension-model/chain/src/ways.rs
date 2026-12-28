//! The ways model offers a person to give its pool an account, in the language its reader reads, a page
//! at a time: each provider's key or plan sign-in whose account answers turns, from model-wire's catalog,
//! apart from those whose account is handed work.
use ::program::{Error, QueryCtx, invalid};
use abi::role::halo::MAX_PAGE;
use contract::handed;
use contract::sign_in::Offered;
use model_wire::sign_in::{self, OFFERINGS, Said};
use store::{PageRequest, PageResponse};

fn worded(languages: &[String]) -> impl Fn(Said) -> String + Copy + use<> {
    let korean = abi::locale::pick(languages, "en", &["ko"]) == "ko";
    move |said| match korean {
        true => said.korean.to_owned(),
        false => said.english.to_owned(),
    }
}

/// What a person calls a provider, and its own word where none is offered under it.
pub(crate) fn provider_name(provider: &str) -> &str {
    match sign_in::offering(provider) {
        Some(offering) => offering.name,
        None if provider == handed::PROVIDER => handed::PROVIDER_NAME,
        None => provider,
    }
}

fn answering(languages: &[String]) -> Vec<Offered> {
    let worded = worded(languages);
    let ways = OFFERINGS.iter().flat_map(|offering| {
        offering.ways.iter().map(move |way| Offered {
            provider: offering.provider.word().to_owned(),
            provider_name: offering.name.to_owned(),
            way: way.id.to_owned(),
            name: worded(way.name),
            plan: way.is_plan(),
            terms: None,
        })
    });
    ways.collect()
}

fn handing(languages: &[String]) -> Vec<Offered> {
    let worded = worded(languages);
    vec![Offered {
        provider: handed::PROVIDER.to_owned(),
        provider_name: handed::PROVIDER_NAME.to_owned(),
        way: handed::WAY.to_owned(),
        name: worded(handed::WAY_NAME),
        plan: true,
        terms: Some(worded(handed::TERMS)),
    }]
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

fn paged(
    ctx: &QueryCtx,
    listed: Vec<Offered>,
    page: &PageRequest,
) -> Result<PageResponse<Offered>, Error> {
    let (items, next) = page_of(listed, page)?;
    Ok(PageResponse {
        height: ctx.env().height,
        items,
        next,
    })
}

pub(crate) fn ways(
    ctx: &QueryCtx,
    languages: &[String],
    page: &PageRequest,
) -> Result<PageResponse<Offered>, Error> {
    paged(ctx, answering(languages), page)
}

pub(crate) fn ways_handed(
    ctx: &QueryCtx,
    languages: &[String],
    page: &PageRequest,
) -> Result<PageResponse<Offered>, Error> {
    paged(ctx, handing(languages), page)
}

/// A way as an account joins by it: its id, the base the account calls and whether it signs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Way {
    pub id: &'static str,
    pub base: &'static str,
    pub is_plan: bool,
}

const HANDED: Way = Way {
    id: handed::WAY,
    base: handed::BASE,
    is_plan: true,
};

impl From<&'static sign_in::Way> for Way {
    fn from(way: &'static sign_in::Way) -> Way {
        Way {
            id: way.id,
            base: way.base,
            is_plan: way.is_plan(),
        }
    }
}

pub(crate) fn named(provider: &str, id: &str) -> Option<Way> {
    match provider == handed::PROVIDER {
        true => (id == HANDED.id).then_some(HANDED),
        false => sign_in::way(provider, id).map(Way::from),
    }
}

pub(crate) fn held(provider: &str, base: &str, is_plan: bool) -> Option<Way> {
    match provider == handed::PROVIDER {
        true => (base == HANDED.base && is_plan).then_some(HANDED),
        false => sign_in::way_held(provider, base, is_plan).map(Way::from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_is_listed_once_a_page_at_a_time() {
        let every = answering(&[]);
        let mut paged = Vec::new();
        let mut after = None;
        loop {
            let asked = PageRequest {
                after: after.clone(),
                limit: Some(2),
            };
            let (items, next) = page_of(answering(&[]), &asked).unwrap();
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
        assert!(page_of(answering(&[]), &stranger).is_err());
    }

    #[test]
    fn a_way_whose_account_is_handed_work_is_in_no_list_of_ways_that_answer_turns() {
        let handed = handing(&[]);
        assert!(handed.iter().all(|way| way.terms.is_some()));
        assert!(
            (answering(&[]).iter())
                .all(|way| handed.iter().all(|other| other.provider != way.provider))
        );
    }

    #[test]
    fn every_way_listed_is_one_an_account_joins_and_is_signed_in_again_by() {
        for offered in [answering(&[]), handing(&[])].concat() {
            let way = named(&offered.provider, &offered.way).expect("a listed way is offered");
            assert_eq!(way.is_plan, offered.plan);
            assert_eq!(held(&offered.provider, way.base, way.is_plan), Some(way));
            assert_eq!(
                held(&offered.provider, "https://proxy.example", way.is_plan),
                None
            );
        }
        assert_eq!(named("anthropic", handed::WAY), None);
        assert_eq!(named(handed::PROVIDER, "claude"), None);
        assert_eq!(held(handed::PROVIDER, handed::BASE, false), None);
    }

    #[test]
    fn a_way_is_worded_in_the_language_its_reader_reads_and_is_the_same_way() {
        let written = |tags: &[&str]| {
            let tags: Vec<String> = tags.iter().map(|tag| (*tag).to_owned()).collect();
            [answering(&tags), handing(&tags)].concat()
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
}
