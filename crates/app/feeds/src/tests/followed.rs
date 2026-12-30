//! A feed from the op that follows it to the one that ends it.
use super::*;
use store::labels::LinkPreviews;

fn pair(kind: &str, text: &str) -> (String, String) {
    (kind.to_owned(), text.to_owned())
}

#[test]
fn what_stands_there_is_kept_in_silence_and_what_comes_later_is_news_once() {
    let world = world();
    world.hears("/library-releases");
    world.submit(MINA, &follow(KIT)).unwrap();
    assert_eq!(world.kit().read, None);
    world.web(page([2, 1]));
    let kit = world.kit();
    assert_eq!((kit.came, kit.newest, kit.read), (0, Some(2), Some(START)));
    assert_eq!(kit.next, Some(START + 10 * MINUTE));
    assert_eq!(world.heard(), []);

    world.minutes_later(10);
    world.web(page([5, 4, 3, 2]));
    world.minutes_later(10);
    world.web(page([5, 4, 3, 2]));
    let kit = world.kit();
    assert_eq!((kit.came, kit.newest, kit.overflowed), (3, Some(5), None));
    let news = format!("3 new at {KIT}: v5; v4; v3");
    assert_eq!(world.heard(), [pair(CAME, &news)], "it is told once");
    let numbered: Vec<u64> = world.entries().into_iter().map(|(n, _)| n).collect();
    assert_eq!(numbered, [5, 4, 3, 2, 1]);
    let after_the_third = Query::Since {
        name: KIT.into(),
        n: 3,
        page: first_page(),
    };
    let after: Vec<u64> = (world.headlines(&after_the_third).into_iter())
        .map(|(n, _)| n)
        .collect();
    assert_eq!(after, [4, 5]);

    let entry = world.entry(5).unwrap();
    assert_eq!(entry.text, "Fixes 5");
    assert_eq!(entry.head.link, "https://example.org/v5");
    assert_eq!(entry.head.written, Some(1_798_571_220_000));
}

#[test]
fn a_page_of_nothing_but_news_may_have_lost_some() {
    let world = World::following([1]);
    world.minutes_later(10);
    world.web(page([9]));
    assert_eq!(world.kit().overflowed, Some(world.now()));
    assert_eq!(world.kit().trouble, None);
}

#[test]
fn whoever_follows_hears_once_the_page_was_read_or_why_it_cannot_be() {
    let address = ducklink::path(PROGRAM, &["library-releases", "shop-kit"]);
    let world = world();
    world.calls(follow(KIT));
    assert_eq!(world.ends(), []);
    world.web(page([2, 1]));
    let said =
        format!("{KIT} is followed: 2 entries stand there, and what comes after them is news");
    let followed = WorkEnd::done(said).at(address.clone());
    assert_eq!(world.ends(), std::slice::from_ref(&followed));

    world.caller(&Called::Sends(unfollow(KIT)));
    world.calls(follow(KIT));
    world.web(answer(404, &[], "gone"));
    let failed = WorkEnd::failed(format!("{KIT} can't be read: the server answered 404"));
    assert_eq!(world.ends(), [followed.clone(), failed.at(address.clone())]);
    let kit = world.kit();
    assert_eq!(kit.next, None, "it is looked at no more");
    assert_eq!(kit.trouble.unwrap().why, Why::Status { status: 404 });
    world.minutes_later(60);
    assert_eq!(world.asked(), []);

    world.calls(look_again(KIT));
    world.calls(look_again(KIT));
    let withdrawn = format!("{KIT}: it was changed again before it was read");
    let last = world.ends().pop();
    assert_eq!(last, Some(WorkEnd::withdrawn(withdrawn).at(address)));
    assert_eq!((world.asked().len(), world.taken_back()), (1, 1));
    world.web(page([1]));
    assert_eq!(world.ends().len(), 4);
    assert_eq!(world.kit().trouble, None);
}

#[test]
fn another_address_is_read_anew_in_silence() {
    let world = World::following([1]);
    world.hears("");
    let elsewhere = Op::Change {
        name: KIT.into(),
        url: Some("https://example.org/news.atom".into()),
        every: Some(60),
        how: None,
    };
    world.submit(MINA, &elsewhere).unwrap();
    world.web(page([8, 7]));
    let kit = world.kit();
    assert_eq!((kit.every, kit.came, kit.newest), (60, 0, Some(3)));
    assert_eq!(world.heard(), []);
}

#[test]
fn a_name_is_a_path_of_its_own() {
    let world = World::following([1]);
    let too_long = "n".repeat(NAME_AT_MOST + 1);
    for name in [
        too_long.as_str(),
        "two\nlines",
        "",
        "/",
        "library-releases/",
        "a/../b",
        "library-releases",
        KIT,
        "library-releases/shop-kit/beta",
        "library-releases/14",
    ] {
        let refused = world.submit(MINA, &follow(name)).unwrap_err();
        let expected = [code::INVALID_INPUT, code::WRONG_STATE];
        assert!(
            expected.contains(&refused.code.as_str()),
            "{name}: {refused:?}"
        );
    }
    for name in ["library-releases/shop-kit-2", "보안 소식/러스트"] {
        world.submit(MINA, &follow(name)).unwrap();
        assert_eq!(world.under(name), [name]);
    }
    assert_eq!(
        world.under("library-releases"),
        [KIT, "library-releases/shop-kit-2"]
    );
    assert_eq!(world.under("library"), [""; 0]);
    let every = |every| Op::Follow {
        name: "news".into(),
        url: "ftp://example.org/news".into(),
        every,
        how: None,
    };
    for wrong in [every(60), every(LEAST_EVERY - 1)] {
        world.submit(MINA, &wrong).unwrap_err();
    }
}

#[test]
fn whoever_followed_it_and_an_owner_change_and_end_it() {
    let world = World::following([1]);
    for op in [look_again(KIT), unfollow(KIT)] {
        let refused = world.submit(OTHER, &op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
    world.submit(OWNER, &look_again(KIT)).unwrap();
    world.submit(MINA, &unfollow(KIT)).unwrap();
    world.submit(OTHER, &follow(KIT)).unwrap();
    world.submit(OWNER, &unfollow(KIT)).unwrap();
}

#[test]
fn what_a_feed_leaves_is_cleared_and_its_name_counts_on() {
    let world = World::following((1..=450).rev());
    world.hears("/library-releases/shop-kit");
    assert!(!state::KNOWN.all(&world.rows()).unwrap().is_empty());
    world.submit(MINA, &unfollow(KIT)).unwrap();
    assert_eq!(world.feed(KIT), None);
    world.settles();
    let ended = format!("{KIT} is followed no more");
    assert_eq!(world.heard(), [pair(ENDED, &ended)]);
    let rows = world.rows();
    assert!(state::KNOWN.all(&rows).unwrap().is_empty());
    assert!(state::ENTRIES.all(&rows).unwrap().is_empty());
    assert!(state::ENDED.all(&rows).unwrap().is_empty());
    assert!(state::CALLED.all(&rows).unwrap().is_empty());
    assert_eq!(world.asked(), []);

    world.submit(OTHER, &follow(KIT)).unwrap();
    world.web(page([1]));
    assert_eq!(world.entries(), [(451, "v1".to_owned())]);
}

#[test]
fn the_newest_are_kept_whole_and_no_id_is_news_twice() {
    let world = World::following((1..=300).rev());
    world.minutes_later(10);
    world.web(page((300..=700).rev()));
    assert_eq!((world.entry(200), world.entry(201).is_some()), (None, true));
    assert_eq!(world.kit().came, 400);
    world.minutes_later(10);
    world.web(page([700, 1]));
    assert_eq!((world.kit().came, world.kit().newest), (400, Some(700)));
}

#[test]
fn a_link_is_called_by_what_it_opens_and_waits_for_what_comes() {
    let world = World::following([1]);
    let paths = ["", "library-releases", KIT, "library-releases/shop-kit/1"];
    let nothing = ["library", "library-releases/shop-kit/2", "1"];
    let ends = |path: &str| {
        let steps = path.split('/').filter(|step| !step.is_empty());
        let paths = vec![steps.map(str::to_owned).collect()];
        let page = first_page();
        let ask = Query::LinkEnds(LinkEnds {
            paths: paths.clone(),
            page: page.clone(),
        });
        let Reply::LinkEnds(ends) = world.ask(&ask) else {
            panic!("LinkEnds answers ends");
        };
        let Reply::LinkPreviews(called) =
            world.ask(&Query::LinkPreviews(LinkPreviews { paths, page }))
        else {
            panic!("LinkPreviews answers labels");
        };
        let end = ends.items.into_iter().next().unwrap().1;
        let called = called.items.into_iter().next().unwrap().1;
        (called, end.map(|end| end.read().unwrap()))
    };
    let expected = [
        (None, WaitEnd::Comes),
        (Some("library-releases"), WaitEnd::Comes),
        (Some(KIT), WaitEnd::Comes),
        (Some("v1"), WaitEnd::Came { text: "v1".into() }),
    ];
    for (path, (called, end)) in paths.into_iter().zip(expected) {
        assert_eq!(ends(path), (called.map(str::to_owned), Some(end)), "{path}");
    }
    for path in nothing {
        assert_eq!(ends(path), (None, None), "{path}");
    }
}
