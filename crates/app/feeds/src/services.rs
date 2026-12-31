//! The services whose addresses people know while what they hold is read elsewhere: which page is read in
//! place of the one somebody gave, and how. Anybody may read each of them without a key. A service that is
//! not here is read by the description whoever follows it gives.
use crate::{Found, How, List};

/// The address people know, the page read in its place, and where the parts stand in that one, unless it is
/// a feed or a calendar. A name in braces is one step of an address, and with two dots one or several.
type Service = (&'static str, &'static str, Option<fn() -> List>);

const SERVICES: &[Service] = &[
    (
        "github.com/{owner}/{repo}",
        "https://github.com/{owner}/{repo}/releases.atom",
        None,
    ),
    (
        "github.com/{owner}/{repo}/releases",
        "https://github.com/{owner}/{repo}/releases.atom",
        None,
    ),
    (
        "github.com/{owner}/{repo}/issues",
        "https://api.github.com/repos/{owner}/{repo}/issues?state=all&sort=updated&per_page=20",
        Some(github_issues),
    ),
    (
        "github.com/{owner}/{repo}/pulls",
        "https://api.github.com/repos/{owner}/{repo}/issues?state=all&sort=updated&per_page=20",
        Some(github_pulls),
    ),
    (
        "github.com/{owner}/{repo}/issues/{number}",
        "https://api.github.com/repos/{owner}/{repo}/issues/{number}",
        Some(github),
    ),
    (
        "github.com/{owner}/{repo}/pull/{number}",
        "https://api.github.com/repos/{owner}/{repo}/issues/{number}",
        Some(github),
    ),
    (
        "{site}/{project..}/-/issues",
        "https://{site}/api/v4/projects/{project}/issues?order_by=updated_at&per_page=10",
        Some(gitlab),
    ),
    (
        "{site}/{project..}/-/merge_requests",
        "https://{site}/api/v4/projects/{project}/merge_requests?order_by=updated_at&per_page=10",
        Some(gitlab),
    ),
    (
        "{site}/{project..}/-/issues/{number}",
        "https://{site}/api/v4/projects/{project}/issues/{number}",
        Some(gitlab),
    ),
    (
        "{site}/{project..}/-/merge_requests/{number}",
        "https://{site}/api/v4/projects/{project}/merge_requests/{number}",
        Some(gitlab),
    ),
    (
        "codeberg.org/{owner}/{repo}/issues",
        "https://codeberg.org/api/v1/repos/{owner}/{repo}/issues?state=all&type=issues&sort=recentupdate&limit=10",
        Some(github),
    ),
    (
        "codeberg.org/{owner}/{repo}/pulls",
        "https://codeberg.org/api/v1/repos/{owner}/{repo}/issues?state=all&type=pulls&sort=recentupdate&limit=10",
        Some(github),
    ),
    (
        "codeberg.org/{owner}/{repo}/issues/{number}",
        "https://codeberg.org/api/v1/repos/{owner}/{repo}/issues/{number}",
        Some(github),
    ),
    (
        "codeberg.org/{owner}/{repo}/pulls/{number}",
        "https://codeberg.org/api/v1/repos/{owner}/{repo}/issues/{number}",
        Some(github),
    ),
    (
        "codeberg.org/{owner}/{repo}",
        "https://codeberg.org/api/v1/repos/{owner}/{repo}/releases?limit=5",
        Some(releases),
    ),
    (
        "codeberg.org/{owner}/{repo}/releases",
        "https://codeberg.org/api/v1/repos/{owner}/{repo}/releases?limit=5",
        Some(releases),
    ),
    (
        "{site}/history.atom",
        "https://{site}/api/v2/incidents.json",
        Some(status_page),
    ),
    (
        "status.openai.com",
        "https://status.openai.com/api/v2/incidents.json",
        Some(status_page),
    ),
    (
        "trello.com/b/{board}",
        "https://api.trello.com/1/boards/{board}/cards/all?fields=name,desc,closed,due,shortUrl",
        Some(trello),
    ),
    (
        "trello.com/b/{board}/{name}",
        "https://api.trello.com/1/boards/{board}/cards/all?fields=name,desc,closed,due,shortUrl",
        Some(trello),
    ),
    (
        "trello.com/c/{card}",
        "https://api.trello.com/1/cards/{card}?fields=name,desc,closed,due,dueComplete,shortUrl",
        Some(trello_card),
    ),
    (
        "calendar.google.com/calendar/embed?src={calendar}",
        "https://calendar.google.com/calendar/ical/{calendar}/public/basic.ics",
        None,
    ),
    (
        "meetup.com/{group}",
        "https://www.meetup.com/{group}/events/ical/",
        None,
    ),
    (
        "meetup.com/{group}/events",
        "https://www.meetup.com/{group}/events/ical/",
        None,
    ),
    (
        "stackoverflow.com/questions/tagged/{tag}",
        "https://stackoverflow.com/feeds/tag?tagnames={tag}&sort=newest",
        None,
    ),
    (
        "medium.com/{writer}",
        "https://medium.com/feed/{writer}",
        None,
    ),
    (
        "crates.io/crates/{name}",
        "https://static.crates.io/rss/crates/{name}.xml",
        None,
    ),
    (
        "pypi.org/project/{name}",
        "https://pypi.org/rss/project/{name}/releases.xml",
        None,
    ),
];

fn at(place: &str) -> Option<String> {
    Some(place.to_owned())
}

fn words(over: &[&str]) -> Vec<String> {
    over.iter().map(|word| (*word).to_owned()).collect()
}

/// An issue or a pull request, on GitHub and on a Forgejo, which answers as GitHub does.
fn github() -> List {
    List {
        id: "{/number}".to_owned(),
        title: "{/title}".to_owned(),
        link: at("{/html_url}"),
        author: at("{/user/login}"),
        text: at("{/body}"),
        written: at("{/created_at}"),
        state: at("{/state}"),
        over: words(&["closed"]),
        ..List::default()
    }
}

/// GitHub lists pull requests among issues.
fn github_issues() -> List {
    List {
        leave_out: at("/pull_request"),
        ..github()
    }
}

fn github_pulls() -> List {
    List {
        only: at("/pull_request"),
        ..github()
    }
}

/// The releases on Codeberg, whose feed of them holds all there ever were and never says that it is as it
/// was, and those on GitHub that are too long for a feed.
fn releases() -> List {
    List {
        id: "{/id}".to_owned(),
        title: "{/name|/tag_name}".to_owned(),
        link: at("{/html_url}"),
        author: at("{/author/login}"),
        text: at("{/body}"),
        written: at("{/published_at|/created_at}"),
        ..List::default()
    }
}

fn gitlab() -> List {
    List {
        id: "{/iid}".to_owned(),
        title: "{/title}".to_owned(),
        link: at("{/web_url}"),
        author: at("{/author/username}"),
        text: at("{/description}"),
        written: at("{/created_at}"),
        state: at("{/state}"),
        over: words(&["closed", "merged"]),
        ..List::default()
    }
}

fn status_page() -> List {
    List {
        items: "/incidents".to_owned(),
        id: "{/id}".to_owned(),
        title: "{/name}".to_owned(),
        link: at("{/shortlink}"),
        text: at("{/incident_updates/0/body}"),
        written: at("{/created_at}"),
        state: at("{/status}"),
        over: words(&["resolved", "postmortem"]),
        ..List::default()
    }
}

/// `cards` alone holds only those that were not put away, so one that is would never be told.
fn trello() -> List {
    List {
        id: "{/id}".to_owned(),
        title: "{/name}".to_owned(),
        link: at("{/shortUrl}"),
        text: at("{/desc}"),
        at: at("{/due}"),
        state: at("{/closed}"),
        over: words(&["true"]),
        ..List::default()
    }
}

/// A card alone also says whether what it asks for is done, and it is over with that or once it is put away.
fn trello_card() -> List {
    List {
        state: at("{/dueComplete}{/closed}"),
        over: words(&["truefalse", "falsetrue", "truetrue"]),
        ..trello()
    }
}

/// An address of the web as its steps, the host the first of them, and its query.
fn steps(address: &str) -> (Vec<&str>, &str) {
    let address = address.split('#').next().unwrap_or_default();
    let (place, query) = address.split_once('?').unwrap_or((address, ""));
    let place = place.strip_prefix("www.").unwrap_or(place);
    (place.trim_end_matches('/').split('/').collect(), query)
}

/// What each name of a known address stands for in this one, or none where it is another. An address that
/// asks for more than the known one, such as issues of one label, is another.
fn named<'a>(known_as: &'a str, address: &str) -> Option<Vec<(&'a str, String)>> {
    let ((known, known_query), (given, query)) = (steps(known_as), steps(address));
    let name = |step: &'a str| step.strip_prefix('{')?.strip_suffix('}');
    let mut named = Vec::new();
    let mut given = given.into_iter();
    let known_steps = known.len();
    for (at, step) in known.into_iter().enumerate() {
        let said = given.next().filter(|said| !said.is_empty())?;
        match name(step) {
            None if said == step => {}
            None => return None,
            Some(name) => match name.strip_suffix("..") {
                None => named.push((name, said.to_owned())),
                Some(name) => {
                    let steps_after = known_steps - at - 1;
                    let more = given.len().checked_sub(steps_after)?;
                    let several = std::iter::once(said).chain(given.by_ref().take(more));
                    named.push((name, several.collect::<Vec<_>>().join("%2F")));
                }
            },
        }
    }
    if given.next().is_some() {
        return None;
    }
    match known_query.split_once('=') {
        None => query.is_empty().then_some(named),
        Some((asked, name_of)) => {
            let mut asks = query.split('&').filter_map(|ask| ask.split_once('='));
            let (_, said) = asks.find(|(name, _)| *name == asked)?;
            named.push((name(name_of)?, said.to_owned()));
            Some(named)
        }
    }
}

/// What is read in place of an address, where a service that is known here has it.
pub(crate) fn known(url: &str) -> Option<Found> {
    let address = url.strip_prefix("https://")?;
    SERVICES.iter().find_map(|(known_as, at, list)| {
        let names = named(known_as, address)?;
        let at = names
            .into_iter()
            .fold((*at).to_owned(), |at, (name, said)| {
                at.replace(&format!("{{{name}}}"), &said)
            });
        let how = list.map_or(How::Standard, |list| How::List(list().into()));
        Some(Found { at, how })
    })
}

/// What is read in place of a page that is longer than one is read. GitHub's feed holds ten releases with all
/// they say, which in some repositories is more. A feed is read as long as it fits, since GitHub counts
/// how often a computer asks for the other.
pub(crate) fn shorter(page: &str) -> Option<Found> {
    let page = page.strip_prefix("https://github.com/")?;
    let repo = page.strip_suffix("/releases.atom")?;
    Some(Found {
        at: format!("https://api.github.com/repos/{repo}/releases?per_page=5"),
        how: How::List(releases().into()),
    })
}

/// What is read of a site that lacks this page. The makers of status pages all have their history at one
/// address, and only some of them the list of incidents, which says how each stands.
pub(crate) fn where_it_lacks(page: &str) -> Option<Found> {
    let site = page.strip_suffix("/api/v2/incidents.json")?;
    Some(Found {
        at: format!("{site}/history.atom"),
        how: How::Standard,
    })
}

/// Whether whoever has an address can read by it what is not open to all: everybody here reads each
/// address that is followed.
pub(crate) fn is_a_key(url: &str) -> bool {
    let (_, address) = url.split_once("://").unwrap_or(("", url));
    let host = address.split(['/', '?', '#']).next().unwrap_or_default();
    let is_a_private_calendar = host == "calendar.google.com" && address.contains("/private-");
    let after_the_page = address.split(['?', '#', '&']).skip(1);
    let mut asks = after_the_page.filter_map(|ask| ask.split_once('='));
    host.contains('@') || is_a_private_calendar || asks.any(|(name, _)| names_a_key(name))
}

/// Whether a value goes by one of the names services take a key or a password under.
fn names_a_key(name: &str) -> bool {
    const ENDS: [&str; 7] = [
        "token",
        "secret",
        "password",
        "apikey",
        "api_key",
        "api-key",
        "accesskey",
    ];
    let name = name.to_ascii_lowercase();
    name == "key" || ENDS.iter().any(|ends| name.ends_with(ends))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::may_be_read_by;

    fn read_at(url: &str) -> Option<String> {
        known(url).map(|found| found.at)
    }

    #[test]
    fn an_address_people_know_leads_to_the_page_that_is_read() {
        let leads = [
            (
                "https://github.com/acme/shop-kit",
                "https://github.com/acme/shop-kit/releases.atom",
            ),
            (
                "https://www.github.com/acme/shop-kit/issues/#new",
                "https://api.github.com/repos/acme/shop-kit/issues?state=all&sort=updated&per_page=20",
            ),
            (
                "https://github.com/acme/shop-kit/pull/7",
                "https://api.github.com/repos/acme/shop-kit/issues/7",
            ),
            (
                "https://gitlab.acme.org/shop/front/kit/-/merge_requests/7",
                "https://gitlab.acme.org/api/v4/projects/shop%2Ffront%2Fkit/merge_requests/7",
            ),
            (
                "https://status.acme.org/history.atom",
                "https://status.acme.org/api/v2/incidents.json",
            ),
            (
                "https://trello.com/b/nC8QJJoZ/roadmap",
                "https://api.trello.com/1/boards/nC8QJJoZ/cards/all?fields=name,desc,closed,due,shortUrl",
            ),
            (
                "https://calendar.google.com/calendar/embed?ctz=Pacific%2FAuckland&src=acme%40group.calendar.google.com",
                "https://calendar.google.com/calendar/ical/acme%40group.calendar.google.com/public/basic.ics",
            ),
        ];
        for (url, at) in leads {
            assert_eq!(read_at(url).as_deref(), Some(at), "{url}");
        }
        let others = [
            "https://github.com/acme/shop-kit/issues?q=label%3Abug",
            "https://github.com/acme/shop-kit/releases.atom",
            "https://gitlab.acme.org/shop",
            "https://gitlab.acme.org/-/issues",
            "https://calendar.google.com/calendar/embed",
            "http://github.com/acme/shop-kit",
            "https://example.org",
        ];
        for url in others {
            assert_eq!(read_at(url), None, "{url}");
        }
    }

    #[test]
    fn each_service_leaves_no_name_open_and_says_where_every_part_stands() {
        for (known_as, at, list) in SERVICES {
            let (steps, query) = steps(known_as);
            let names = steps.iter().chain([&query]).filter_map(|step| {
                let (_, name) = step.split_once('{')?;
                Some(name.trim_end_matches('}').trim_end_matches(".."))
            });
            let left = names.fold((*at).to_owned(), |at, name| {
                at.replace(&format!("{{{name}}}"), "")
            });
            assert!(!left.contains('{'), "{known_as}: {left}");
            if let Some(list) = list {
                assert_eq!(may_be_read_by(&list()), Ok(()), "{known_as}");
            }
        }
    }

    #[test]
    fn an_address_that_opens_what_is_not_open_is_a_key() {
        let keys = [
            "https://mina:word@example.org/feed",
            "https://calendar.google.com/calendar/ical/mina%40example.org/private-3f9a/basic.ics",
            "https://gitlab.acme.org/shop/kit/-/issues.atom?state=all&feed_token=glft-3f9a",
            "https://api.example.org/orders?limit=20&Key=3f9a",
            "https://example.org/welcome#access_token=3f9a&state=7",
            "https://example.org/#/orders?api_key=3f9a",
        ];
        assert!(keys.iter().all(|url| is_a_key(url)));
        let open = [
            "https://calendar.google.com/calendar/ical/mina%40example.org/public/basic.ics",
            "https://medium.com/feed/@mina",
            "https://example.org/orders?q=lost+key&sort=token_count",
            "https://example.org/orders#keys",
        ];
        assert!(!open.iter().any(|url| is_a_key(url)));
    }
}
