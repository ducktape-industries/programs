//! The ways model offers a person to give its pool an account, in the language its reader reads, a page at a time,
//! as the program that calls a provider names them; and the page a sign-in opens, a plan's or one that hands over a
//! key, for what its signer drew, with the loopback address it returns to.
use ::program::{Error, QueryCtx, invalid};
use abi::open::Open;
use abi::role::halo::MAX_PAGE;
use contract::address::{filled, is_outside};
use contract::sign_in::{Blank, Gives, Offered, Opening, WayToAdd};
use model_adapter_trait::{Entry, KeyPage, Plan, Way};
use store::{PageRequest, PageResponse};

use crate::adapters;
use crate::sentences::PACK;

/// A way a person takes on their own screen. One whose account holds nothing, or whose server is the
/// adder's to say or inside the computer that calls it, is added by Join.
fn way_to_add(
    provider: &str,
    provider_name: &str,
    way: &Way,
    languages: &[String],
) -> Option<WayToAdd> {
    let brand = way.brand.as_str();
    let (name, gives) = match &way.entry {
        Entry::Plan(_) => (say!(subscription, brand), Gives::Subscription),
        Entry::KeyPage(_) => (say!(account, brand), Gives::Account),
        Entry::Key(_) | Entry::KeyAt(_) => (say!(api_key, brand), Gives::Key),
        Entry::Nothing => return None,
    };
    let blanks = match &way.entry {
        Entry::KeyAt(at) => at.blanks.iter().filter_map(Open::read).collect(),
        _ => Vec::new(),
    };
    let each_named = blanks
        .iter()
        .map(|blank| (blank.name.clone(), blank.name.clone()));
    let address = filled(way.base.as_deref()?, &each_named.collect::<Vec<_>>()).ok()?;
    is_outside(&address).then(|| WayToAdd {
        provider: provider.to_owned(),
        provider_name: provider_name.to_owned(),
        way: way.id.clone(),
        name,
        gives,
        terms: terms(way, languages),
        blanks: blanks
            .into_iter()
            .map(asked)
            .map(|blank| Open::of(&blank))
            .collect(),
    })
}

fn asked(blank: model_adapter_trait::Blank) -> Blank {
    Blank {
        name: blank.name,
        label: blank.label,
        example: blank.example,
    }
}

fn terms(way: &Way, languages: &[String]) -> Option<String> {
    let said = &way.terms.0;
    let (first, _) = said.first()?;
    let others: Vec<&str> = said.iter().map(|(language, _)| language.as_str()).collect();
    let language = abi::locale::pick(languages, first, &others);
    let (_, words) = said.iter().find(|(said_in, _)| said_in == language)?;
    Some(words.clone())
}

fn every_way(ctx: &QueryCtx, languages: &[String]) -> Result<Vec<WayToAdd>, Error> {
    let mut every = Vec::new();
    for provider in adapters::providers(ctx)? {
        let Some(about) = adapters::about(ctx, &provider)? else {
            continue;
        };
        let ways = adapters::ways(&about);
        let ways = ways.iter();
        every.extend(ways.filter_map(|way| way_to_add(&provider, &about.name, way, languages)));
    }
    Ok(every)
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

pub(crate) fn ways(
    ctx: &QueryCtx,
    languages: &[String],
    page: &PageRequest,
) -> Result<PageResponse<Offered>, Error> {
    let every = PACK
        .speech(languages)
        .saying(|| every_way(ctx, languages))?;
    let offered = every.into_iter().filter_map(WayToAdd::offered).collect();
    let cursor = |offered: &Offered| abi::encode(&(&offered.provider, &offered.way));
    let (items, next) = page_of(offered, page, cursor)?;
    Ok(PageResponse {
        height: ctx.env().height,
        items,
        next,
    })
}

pub(crate) fn to_add(
    ctx: &QueryCtx,
    languages: &[String],
    page: &PageRequest,
) -> Result<PageResponse<Open<WayToAdd>>, Error> {
    let every = PACK
        .speech(languages)
        .saying(|| every_way(ctx, languages))?;
    let cursor = |way: &WayToAdd| abi::encode(&(&way.provider, &way.way));
    let (items, next) = page_of(every, page, cursor)?;
    Ok(PageResponse {
        height: ctx.env().height,
        items: items.iter().map(Open::of).collect(),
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
    let (url, back) = match way.map(|way| way.entry) {
        Some(Entry::Plan(plan)) => (page(&plan, challenge, state), plan.redirect_uri),
        Some(Entry::KeyPage(page)) => (key_page(&page, challenge), page.redirect_uri),
        _ => return Ok(None),
    };
    let back = match comes_back_here(&back) {
        true => back,
        false => String::new(),
    };
    Ok(Some(Opening { url, back }))
}

fn comes_back_here(redirect_uri: &str) -> bool {
    let Some(rest) = redirect_uri.strip_prefix("http://") else {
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
    address(&plan.authorize_url, &pairs)
}

fn key_page(page: &KeyPage, challenge: &str) -> String {
    let pairs = [
        ("callback_url", page.redirect_uri.as_str()),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
    ];
    address(&page.page_url, &pairs)
}

fn address(url: &str, pairs: &[(&str, &str)]) -> String {
    let pairs = pairs.iter();
    let query: Vec<String> = pairs
        .map(|(name, value)| format!("{}={}", encoded(name), encoded(value)))
        .collect();
    format!("{url}?{}", query.join("&"))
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
    use abi::open::Later;
    use model_adapter_trait::Keyed;

    use super::*;

    fn way(id: &str, base: Option<&str>, entry: Entry) -> Way {
        Way {
            id: id.to_owned(),
            brand: "Acme".to_owned(),
            base: base.map(str::to_owned),
            entry,
            terms: Later::default(),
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

    fn bearer() -> Keyed {
        Keyed {
            header: "authorization".to_owned(),
            prefix: "Bearer ".to_owned(),
        }
    }

    fn keyed() -> Entry {
        Entry::Key(bearer())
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
                .saying(|| way_to_add("acme", "Acme Inc", way, &tags));
            offered.map(|offered| (offered.name.clone(), offered.signs_in()))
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
            way_to_add("acme", "Acme", &way("server", None, Entry::Nothing), &[]),
            None
        );
        assert_eq!(
            way_to_add("acme", "Acme", &way("own", None, keyed()), &[]),
            None
        );
    }

    fn at_an_address_of_ones_own(base: &str) -> Way {
        let blank = model_adapter_trait::Blank {
            name: "resource".to_owned(),
            label: "Resource name".to_owned(),
            example: "contoso-east".to_owned(),
        };
        let at = model_adapter_trait::KeyAt {
            keyed: bearer(),
            blanks: vec![Open::of(&blank)],
        };
        way("acme-cloud", Some(base), Entry::KeyAt(at))
    }

    #[test]
    fn a_way_says_what_it_asks_beside_the_key_and_is_kept_from_who_could_not_take_it() {
        let its_own = at_an_address_of_ones_own("https://{resource}.acme.example/v1");
        let added = way_to_add("acme", "Acme", &its_own, &[]).unwrap();
        let asked: Vec<String> = added.blanks().into_iter().map(|one| one.label).collect();
        assert_eq!(
            (added.gives, asked),
            (Gives::Key, vec!["Resource name".to_owned()])
        );
        assert_eq!(added.offered(), None);
        for unlike in [
            "https://{another}.acme.example/v1",
            "http://127.0.0.1/{resource}",
        ] {
            let way = at_an_address_of_ones_own(unlike);
            assert_eq!(way_to_add("acme", "Acme", &way, &[]), None, "{unlike}");
        }
    }

    #[test]
    fn terms_are_said_in_the_language_of_whoever_is_held_to_them() {
        let said = |languages: &[&str], terms: &[(&str, &str)]| {
            let of = |(language, says): &(&str, &str)| (language.to_string(), says.to_string());
            let mut key = way("acme-key", Some("https://acme.example"), keyed());
            key.terms = Later(terms.iter().map(of).collect());
            let languages: Vec<String> = languages.iter().map(|tag| tag.to_string()).collect();
            way_to_add("acme", "Acme", &key, &languages).unwrap().terms
        };
        let terms = [("en", "for you alone"), ("ko", "본인만")];
        assert_eq!(said(&["ko-KR", "en"], &terms).unwrap(), "본인만");
        assert_eq!(said(&["ja"], &terms).unwrap(), "for you alone");
        assert_eq!(said(&["ko"], &[]), None);
    }

    #[test]
    fn a_page_that_hands_over_a_key_is_told_where_to_come_back_and_what_its_signer_drew() {
        let page = KeyPage {
            page_url: "https://acme.example/auth".to_owned(),
            key_url: "https://acme.example/keys".to_owned(),
            redirect_uri: "http://localhost:1456/callback".to_owned(),
            keyed: bearer(),
        };
        assert_eq!(
            key_page(&page, "the-challenge"),
            "https://acme.example/auth?callback_url=http%3A%2F%2Flocalhost%3A1456%2Fcallback\
             &code_challenge=the-challenge&code_challenge_method=S256"
        );
        let way = way("acme", Some("https://acme.example"), Entry::KeyPage(page));
        let added = PACK
            .speech(&[])
            .saying(|| way_to_add("acme", "Acme", &way, &[]))
            .unwrap();
        assert_eq!(
            (added.name.as_str(), added.gives),
            ("Acme account", Gives::Account)
        );
        assert!(added.offered().is_some_and(|offered| offered.plan));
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
        assert!(comes_back_here(&here.redirect_uri));
        assert!(!comes_back_here("https://acme.example/code"));
        assert!(!comes_back_here("http://localhost.acme.example/code"));
    }
}
