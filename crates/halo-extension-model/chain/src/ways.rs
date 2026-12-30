//! The ways model offers a person to give its pool an account, in the language its reader reads, a page
//! at a time: each key or plan sign-in the program that calls a provider names; and the page a plan's
//! sign-in opens for what its signer drew, with the loopback address it returns to.
use ::program::{Error, QueryCtx, invalid};
use abi::role::halo::MAX_PAGE;
use contract::address::is_outside;
use contract::sign_in::{Offered, Opening};
use model_adapter_trait::{Entry, Plan, Way};
use store::{PageRequest, PageResponse};

use crate::adapters;
use crate::sentences::PACK;

/// A way a person takes on their own screen. One whose account holds nothing, or whose server is the
/// adder's to say or inside the computer that calls it, is added by Join.
fn offered_way(provider: &str, provider_name: &str, way: &Way) -> Option<Offered> {
    let brand = way.brand.as_str();
    let (name, plan) = match &way.entry {
        Entry::Plan(_) => (say!(subscription, brand), true),
        Entry::Key(_) => (say!(api_key, brand), false),
        Entry::Nothing => return None,
    };
    way.base.as_deref().filter(|base| is_outside(base))?;
    Some(Offered {
        provider: provider.to_owned(),
        provider_name: provider_name.to_owned(),
        way: way.id.clone(),
        name,
        plan,
        terms: None,
    })
}

fn offered(ctx: &QueryCtx) -> Result<Vec<Offered>, Error> {
    let mut offered = Vec::new();
    for provider in adapters::providers(ctx)? {
        let Some(about) = adapters::about(ctx, &provider)? else {
            continue;
        };
        let ways = adapters::ways(&about);
        let ways = ways.iter();
        offered.extend(ways.filter_map(|way| offered_way(&provider, &about.name, way)));
    }
    Ok(offered)
}

/// A page of a list made for the ask, `cursor` naming each of its items.
pub(crate) fn page_of<T>(
    listed: Vec<T>,
    page: &PageRequest,
    cursor: fn(&T) -> Vec<u8>,
) -> Result<(Vec<T>, Option<Vec<u8>>), Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    let skip = match &page.after {
        None => 0,
        Some(after) => {
            let at = listed.iter().position(|item| cursor(item) == *after);
            at.ok_or_else(|| invalid("model lists nothing the page cursor names"))? + 1
        }
    };
    let limit = usize::try_from(page.limit()).unwrap_or(usize::MAX);
    let every = listed.len();
    let items: Vec<T> = listed.into_iter().skip(skip).take(limit).collect();
    let more = every > skip + items.len();
    let next = items.last().filter(|_| more).map(cursor);
    Ok((items, next))
}

fn cursor(offered: &Offered) -> Vec<u8> {
    abi::encode(&(offered.provider.clone(), offered.way.clone()))
}

pub(crate) fn ways(
    ctx: &QueryCtx,
    languages: &[String],
    page: &PageRequest,
) -> Result<PageResponse<Offered>, Error> {
    let offered = PACK.speech(languages).saying(|| offered(ctx))?;
    let (items, next) = page_of(offered, page, cursor)?;
    Ok(PageResponse {
        height: ctx.env().height,
        items,
        next,
    })
}

pub(crate) fn opening(
    ctx: &QueryCtx,
    provider: &str,
    way_id: &str,
    challenge: &str,
    state: &str,
) -> Result<Option<Opening>, Error> {
    let ways = adapters::about(ctx, provider)?.map(|about| adapters::ways(&about));
    let way = ways.into_iter().flatten().find(|way| way.id == way_id);
    let Some(Entry::Plan(plan)) = way.map(|way| way.entry) else {
        return Ok(None);
    };
    Ok(Some(Opening {
        url: page(&plan, challenge, state),
        back: match comes_back_here(&plan) {
            true => plan.redirect_uri,
            false => String::new(),
        },
    }))
}

fn comes_back_here(plan: &Plan) -> bool {
    let Some(rest) = plan.redirect_uri.strip_prefix("http://") else {
        return false;
    };
    let host = rest.split(['/', ':']).next().unwrap_or_default();
    matches!(host, "localhost" | "127.0.0.1")
}

fn page(plan: &Plan, challenge: &str, state: &str) -> String {
    let mut pairs = vec![
        ("response_type", "code"),
        ("client_id", &plan.client_id),
        ("redirect_uri", &plan.redirect_uri),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("state", state),
    ];
    let scopes = plan.scopes.join(" ");
    if !scopes.is_empty() {
        pairs.push(("scope", &scopes));
    }
    let params = plan.params.iter();
    pairs.extend(params.map(|(name, value)| (name.as_str(), value.as_str())));
    let query: Vec<String> = pairs
        .into_iter()
        .map(|(name, value)| format!("{}={}", encoded(name), encoded(value)))
        .collect();
    format!("{}?{}", plan.authorize_url, query.join("&"))
}

fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
        match unreserved {
            true => out.push(byte as char),
            false => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(id: &str, base: Option<&str>, entry: Entry) -> Way {
        Way {
            id: id.to_owned(),
            brand: "Acme".to_owned(),
            base: base.map(str::to_owned),
            entry,
        }
    }

    fn plan(redirect_uri: &str) -> Plan {
        Plan {
            authorize_url: "https://acme.example/authorize".to_owned(),
            token_url: "https://acme.example/token".to_owned(),
            client_id: "an id".to_owned(),
            scopes: vec!["openid".to_owned(), "email".to_owned()],
            redirect_uri: redirect_uri.to_owned(),
            form: true,
            params: vec![("originator".to_owned(), "a&b".to_owned())],
            headers: Vec::new(),
            claims: Vec::new(),
        }
    }

    fn keyed() -> Entry {
        Entry::Key(model_adapter_trait::Keyed {
            header: "x-api-key".to_owned(),
            prefix: String::new(),
        })
    }

    #[test]
    fn a_list_is_read_whole_a_page_at_a_time() {
        let cursor = |item: &u32| abi::encode(item);
        let every: Vec<u32> = (0..5).collect();
        let mut paged = Vec::new();
        let mut after = None;
        loop {
            let asked = PageRequest {
                after,
                limit: Some(2),
            };
            let (items, next) = page_of(every.clone(), &asked, cursor).unwrap();
            assert!(items.len() <= 2);
            paged.extend(items);
            after = match next {
                Some(next) => Some(next),
                None => break,
            };
        }
        assert_eq!(paged, every);
        let stranger = PageRequest {
            after: Some(abi::encode(&9u32)),
            limit: None,
        };
        assert!(page_of(every, &stranger, cursor).is_err());
    }

    #[test]
    fn a_way_is_worded_in_the_language_its_reader_reads() {
        let base = Some("https://acme.example");
        let written = |tags: &[&str], way: &Way| {
            let tags: Vec<String> = tags.iter().map(|tag| (*tag).to_owned()).collect();
            let offered = PACK
                .speech(&tags)
                .saying(|| offered_way("acme", "Acme Inc", way));
            offered.map(|offered| (offered.name, offered.plan))
        };
        let subscription = way("acme", base, Entry::Plan(plan("https://acme.example/code")));
        let key = way("acme-key", base, keyed());
        let english = |name: &str, plan| Some((name.to_owned(), plan));
        assert_eq!(
            written(&[], &subscription),
            english("Acme subscription", true)
        );
        assert_eq!(written(&["ja-JP"], &key), english("Acme API key", false));
        assert_eq!(written(&["ko"], &subscription), english("Acme 구독", true));
        assert_eq!(
            written(&["ko-KR", "en-US"], &key),
            english("Acme API 키", false)
        );
    }

    #[test]
    fn a_way_no_person_takes_on_their_screen_is_not_offered_there() {
        assert_eq!(
            offered_way("acme", "Acme", &way("server", None, Entry::Nothing)),
            None
        );
        assert_eq!(
            offered_way("acme", "Acme", &way("own", None, keyed())),
            None
        );
    }

    #[test]
    fn a_plans_page_is_told_what_its_signer_drew_and_what_the_plan_says() {
        let here = plan("http://localhost:1455/callback");
        assert_eq!(
            page(&here, "the-challenge", "the state"),
            "https://acme.example/authorize?response_type=code&client_id=an%20id\
             &redirect_uri=http%3A%2F%2Flocalhost%3A1455%2Fcallback\
             &code_challenge=the-challenge&code_challenge_method=S256&state=the%20state\
             &scope=openid%20email&originator=a%26b"
        );
        assert!(comes_back_here(&here));
        assert!(!comes_back_here(&plan("https://acme.example/code")));
        assert!(!comes_back_here(&plan(
            "http://localhost.acme.example/code"
        )));
    }
}
