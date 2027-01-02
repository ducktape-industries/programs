use std::collections::BTreeSet;

use view::methods::{
    AnswerEnded, AnswerList, AnswerTitles, BlobGet, HostLog, HostSession, ListAsked, ListRow,
    Listing, Query, TitleAnswer, TitleAsked, WatchEndingAsks, WatchListAsks, WatchTitleAsks,
    refusal,
};
use view::testing::{FakeHost, TestNotifier};

use super::{FilesLists, page_title};
use crate::state::Place;
use crate::tests::{commit, put, seeded};
use crate::words;

const PLAY: &str = "shared/games/robot/play.html";
const UNTITLED_PAGE: &str = "shared/games/robot/bare.html";
const README: &str = "shared/readme.txt";
const GONE: &str = "shared/games/robot/nothing.html";

fn row(item: &str, title: &str) -> (String, String) {
    (item.to_owned(), title.to_owned())
}

fn told(host: &FakeHost) -> BTreeSet<(String, String)> {
    (host.requests::<AnswerTitles>().into_iter())
        .inspect(|answer| assert_eq!(answer.ask, 1, "only ask 1 is open"))
        .flat_map(|answer| answer.rows)
        .map(|row| (row.item, row.title))
        .collect()
}

fn page(title: &str) -> Vec<u8> {
    format!(
        "<!DOCTYPE html>\n<html><head>\n<TITLE>\n  {title}\n</TITLE></head><body></body></html>"
    )
    .into_bytes()
}

#[test]
fn an_asked_path_is_titled_a_page_by_its_title_and_anything_else_by_its_name_then_again_as_files_writes()
 {
    let net = seeded();
    let dev = net.me();
    commit(
        &net,
        dev,
        "Ship the game",
        vec![
            put(&net, &format!("/{PLAY}"), &page("Robot &amp; Co &#183; v1")),
            put(
                &net,
                &format!("/{UNTITLED_PAGE}"),
                b"<html><body>no title</body></html>",
            ),
        ],
    );
    let mut notifier = TestNotifier::<FilesLists>::new();
    let host = notifier.host();
    net.back(&host);
    let sessions = host.stream::<HostSession>();
    let title_asks = host.stream::<WatchTitleAsks>();
    notifier.start();
    sessions.send(net.session());
    notifier.run_until_parked();
    title_asks.send(TitleAsked::Open {
        ask: 1,
        items: vec![
            PLAY.into(),
            UNTITLED_PAGE.into(),
            README.into(),
            GONE.into(),
            "shared".into(),
        ],
    });
    notifier.run_until_parked();
    let shared = words::place(Place::Shared).0;
    assert_eq!(
        told(&host),
        BTreeSet::from([
            row(PLAY, "Robot & Co · v1"),
            row(UNTITLED_PAGE, "bare.html"),
            row(README, "readme.txt"),
            row("shared", shared),
        ]),
        "a page by its title, a page without one and any other file by its name, a place as Files lists it, and a path files does not hold untold"
    );
    let told = host.requests::<AnswerTitles>().into_iter();
    let only_here = told.flat_map(|told| told.rows).filter(|row| row.only_here);
    let only_here: Vec<String> = only_here.map(|row| row.item).collect();
    assert_eq!(
        only_here,
        [PLAY],
        "files itself holds names, and no page's title"
    );

    commit(
        &net,
        dev,
        "Ship the next build",
        vec![put(
            &net,
            &format!("/{PLAY}"),
            &page("Robot &amp; Co &#183; v2"),
        )],
    );
    notifier.run_until_parked();
    assert_eq!(
        host.requests::<AnswerTitles>().last(),
        Some(&TitleAnswer {
            ask: 1,
            rows: vec![ListRow {
                item: PLAY.to_owned(),
                title: "Robot & Co · v2".to_owned(),
                only_here: true,
            }],
        }),
        "a page written again at its path is told by its new title, and nothing else is told again"
    );
}

#[test]
fn a_path_whose_read_fails_is_titled_by_its_name_and_the_others_are_still_told() {
    let net = seeded();
    let dev = net.me();
    commit(
        &net,
        dev,
        "Ship the game",
        vec![put(&net, &format!("/{PLAY}"), &page("Robot v1"))],
    );
    net.handle::<BlobGet>(|_| Ok(None));
    let mut notifier = TestNotifier::<FilesLists>::new();
    let host = notifier.host();
    net.back(&host);
    let sessions = host.stream::<HostSession>();
    let title_asks = host.stream::<WatchTitleAsks>();
    notifier.start();
    sessions.send(net.session());
    notifier.run_until_parked();
    title_asks.send(TitleAsked::Open {
        ask: 1,
        items: vec![PLAY.into(), README.into()],
    });
    notifier.run_until_parked();
    assert_eq!(
        told(&host),
        BTreeSet::from([row(PLAY, "play.html"), row(README, "readme.txt")]),
        "a page whose blobs this node does not hold is titled by its name, and the other paths are told"
    );
}

#[test]
fn many_pages_are_titled_as_soon_as_one() {
    let waited = |pages: usize| {
        let net = seeded();
        let paths = (0..pages).map(|page| format!("shared/games/{page}.html"));
        let paths: Vec<String> = paths.collect();
        let puts = paths
            .iter()
            .map(|path| put(&net, &format!("/{path}"), &page("Robot")));
        commit(&net, net.me(), "Ship the games", puts.collect());
        let mut notifier = TestNotifier::<FilesLists>::new();
        let host = notifier.host();
        net.back(&host);
        let sessions = host.stream::<HostSession>();
        let title_asks = host.stream::<WatchTitleAsks>();
        notifier.start();
        sessions.send(net.session());
        notifier.run_until_parked();
        let before = notifier.ticks();
        title_asks.send(TitleAsked::Open {
            ask: 1,
            items: paths,
        });
        notifier.run_until_parked();
        assert_eq!(told(&host).len(), pages);
        notifier.ticks() - before
    };
    assert_eq!(
        waited(1),
        waited(8),
        "each page is read while the others answer"
    );
}

#[test]
fn a_path_nothing_stands_at_any_more_has_ended_and_a_place_files_lists_never_does() {
    const HARBOR: &str = "shared/harbor";
    let net = seeded();
    let dev = net.me();
    let plan = vec![put(&net, "/shared/harbor/plan.md", b"# Plan")];
    commit(&net, dev, "Start the harbor", plan);
    let mut notifier = TestNotifier::<FilesLists>::new();
    let host = notifier.host();
    net.back(&host);
    let sessions = host.stream::<HostSession>();
    let ending_asks = host.stream::<WatchEndingAsks>();
    notifier.start();
    ending_asks.send(TitleAsked::Open {
        ask: 1,
        items: [HARBOR, "home/dev", "home", "shared"]
            .map(str::to_owned)
            .to_vec(),
    });
    notifier.run_until_parked();
    let ended = || {
        let answers = host.requests::<AnswerEnded>().into_iter();
        answers.map(|answer| answer.items).collect::<Vec<_>>()
    };
    assert!(ended().is_empty(), "nothing is read yet");
    sessions.send(net.session());
    notifier.run_until_parked();
    let (none, gone) = (Vec::<String>::new(), vec![HARBOR.to_owned()]);
    assert_eq!(ended(), std::slice::from_ref(&none));
    let remove = files::Change::Remove {
        path: format!("/{HARBOR}"),
    };
    commit(&net, dev, "Drop the harbor", vec![remove]);
    notifier.run_until_parked();
    assert_eq!(ended(), [none.clone(), gone.clone()]);
    let plan = vec![put(&net, "/shared/harbor/plan.md", b"# Plan")];
    commit(&net, dev, "Start the harbor again", plan);
    notifier.run_until_parked();
    assert_eq!(ended(), [none.clone(), gone, none]);
}

#[test]
fn a_place_files_lists_is_titled_as_its_list_row_names_it() {
    let net = seeded();
    let mut notifier = TestNotifier::<FilesLists>::new();
    let host = notifier.host();
    net.back(&host);
    let sessions = host.stream::<HostSession>();
    let list_asks = host.stream::<WatchListAsks>();
    let title_asks = host.stream::<WatchTitleAsks>();
    notifier.start();
    sessions.send(net.session());
    list_asks.send(ListAsked::Open { ask: 2, limit: 10 });
    title_asks.send(TitleAsked::Open {
        ask: 1,
        items: vec!["home/dev".into(), "shared".into()],
    });
    notifier.run_until_parked();
    let shared = words::place(Place::Shared).0;
    assert_eq!(
        told(&host),
        BTreeSet::from([row("home/dev", say!(home)), row("shared", shared)])
    );
}

#[test]
fn an_app_that_asks_for_no_list_is_no_refusal_to_log_and_a_list_unread_says_why() {
    let net = seeded();
    let mut notifier = TestNotifier::<FilesLists>::new();
    let host = notifier.host();
    host.refuse::<WatchListAsks>(refusal::UNKNOWN_REQUEST, "unknown request `notify.lists`");
    notifier.start();
    notifier.run_until_parked();
    let logged = host.requests::<HostLog>();
    assert!(logged.is_empty(), "{logged:?}");

    let mut notifier = TestNotifier::<FilesLists>::new();
    let host = notifier.host();
    host.refuse::<Query<files::Contract>>("wrong_state", "Files is starting.");
    let sessions = host.stream::<HostSession>();
    let list_asks = host.stream::<WatchListAsks>();
    notifier.start();
    sessions.send(net.session());
    list_asks.send(ListAsked::Open { ask: 2, limit: 10 });
    notifier.run_until_parked();
    let told = host.requests::<AnswerList>().pop();
    let told = told.map(|answer| answer.listing);
    let words = "Files is starting.".to_owned();
    assert_eq!(told, Some(Listing::Failed(words)));
}

#[test]
fn a_page_title_is_its_title_element_with_spaces_folded_and_references_read() {
    let title = |html: &str| page_title("a.html", html.as_bytes(), true);
    assert_eq!(
        title("<head><title lang=\"ko\">거대로봇\n  2인3각 &lt;main&gt; &#x41;&quot;</title>"),
        Some("거대로봇 2인3각 <main> A\"".to_owned())
    );
    assert_eq!(title("<title>  </title>"), None);
    assert_eq!(title("<title>unclosed"), None);
    assert_eq!(
        title("<title>Tom &amp Jerry &unknown;</title>"),
        Some("Tom &amp Jerry &unknown;".to_owned())
    );
    assert_eq!(
        page_title("a.txt", b"<title>not a page</title>", true),
        None
    );
}
