//! A link's change, `blob/<ref>/<path>` and `tree/<ref>/<path>`: every form forge's previews read,
//! a ref with `/` in it, a tag, a commit, a branch that no longer exists, and the Copy link.
use super::*;

const MANUAL: &str = "0000000000000000000000000000000000000002";
const TAGGED: &str = "0000000000000000000000000000000000000003";
const COMMIT: &str = "26607f522099476177a45a8058a93108fba5a84d";
const FEATURE: &str = "0000000000000000000000000000000000000004";
const FEATURE_SRC: &str = "0000000000000000000000000000000000000005";
const V1_TAG: &str = "0000000000000000000000000000000000000006";
const V1_BRANCH: &str = "0000000000000000000000000000000000000007";

fn with_refs(cx: &mut TestAppContext) {
    cx.host().handle::<Ask>(|query| {
        let more = [
            ("refs/heads/j-177/manual", MANUAL),
            ("refs/tags/j-177", TAGGED),
            ("refs/heads/feature", FEATURE),
            ("refs/heads/feature/src", FEATURE_SRC),
            ("refs/tags/v1", V1_TAG),
            ("refs/heads/v1", V1_BRANCH),
        ];
        let more = more.map(|(name, target)| forge::RefInfo {
            name: name.as_bytes().to_vec(),
            target: target.into(),
        });
        let mut held = refs("default");
        held.retain(|info| more.iter().all(|new| new.name != info.name));
        held.extend(more);
        Ok(match &query {
            Query::RefsUnder { .. } | Query::RefsNamed { .. } => of_refs(held, &query),
            _ => answer(&query, "default"),
        })
    });
}

fn route(cx: &mut TestAppContext, view: &Entity<Forge>, to: &str) {
    cx.update(view, |forge, _, cx| forge.open_route(to, cx));
    cx.run_until_parked();
}

fn trees_at(cx: &TestAppContext) -> Vec<(String, Vec<u8>)> {
    cx.host()
        .requests::<Ask>()
        .into_iter()
        .filter_map(|query| match query {
            Query::Tree { at, path, .. } => Some((at, path)),
            _ => None,
        })
        .collect()
}

fn desktop() -> (TestAppContext, Entity<Forge>) {
    let (mut cx, view) = booted("default");
    with_refs(&mut cx);
    (cx, view)
}

fn phone() -> (TestAppContext, Entity<Forge>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "default");
    with_refs(&mut cx);
    let props = cx.host().stream::<HostSession>();
    let view = cx.open::<Forge>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    props.send(seat(b"owner", Some(1)));
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn a_blob_link_opens_its_path_on_the_longest_ref_it_names() {
    let (mut cx, view) = desktop();
    route(&mut cx, &view, "project/blob/j-177/manual/src");
    view.read(|forge| {
        assert_eq!(
            forge.nav().rev.as_deref(),
            Some(&b"refs/heads/j-177/manual"[..])
        );
        assert!(forge.nav().gone.is_none());
        assert!(forge.nav().expanded.contains(b"src".as_slice()));
    });
    assert!(
        trees_at(&cx).contains(&(MANUAL.into(), b"src".to_vec())),
        "{:?}",
        trees_at(&cx)
    );
    assert!(!cx.has_text("No blob/j-177/manual/src on this ref."));
}

#[test]
fn a_tree_link_opens_a_tag_and_a_commit() {
    let (mut cx, view) = desktop();
    route(&mut cx, &view, "project/tree/j-177/src");
    view.read(|forge| assert_eq!(forge.nav().rev.as_deref(), Some(&b"refs/tags/j-177"[..])));
    assert!(trees_at(&cx).contains(&(TAGGED.into(), b"src".to_vec())));
    route(&mut cx, &view, &format!("project/blob/{COMMIT}/src"));
    view.read(|forge| assert_eq!(forge.nav().rev.as_deref(), Some(COMMIT.as_bytes())));
    assert!(trees_at(&cx).contains(&(COMMIT.into(), b"src".to_vec())));
}

#[test]
fn a_link_to_a_deleted_branch_says_so_and_opens_the_path_on_the_default_branch() {
    let (mut cx, view) = desktop();
    let before = trees_at(&cx).len();
    route(&mut cx, &view, "project/blob/j-9/gone/src/lib.rs");
    assert!(
        cx.has_text("Branch j-9/gone doesn’t exist; it may have merged."),
        "{:?}",
        cx.texts()
    );
    view.read(|forge| {
        assert_eq!(
            forge.nav().gone,
            Some(("j-9/gone".into(), "src/lib.rs".into()))
        );
        assert_eq!(forge.nav().rev, None);
    });
    let default = view
        .read(|forge| forge.head_oid())
        .expect("the default head");
    assert!(
        trees_at(&cx)[before..].iter().all(|(at, _)| *at == default),
        "only the default branch is read: {:?}",
        trees_at(&cx)
    );
    cx.simulate_click("forge-gone-open");
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(forge.nav().gone, None);
        assert_eq!(forge.nav().rev, None);
        assert!(forge.nav().expanded.contains(b"src".as_slice()));
    });
    assert!(!cx.has_text("Branch j-9/gone doesn’t exist; it may have merged."));
}

#[test]
fn new_navigation_after_a_dead_link_drops_its_gone_branch() {
    let (mut cx, view) = desktop();
    let gone = "Branch j-9/gone doesn’t exist; it may have merged.";
    route(&mut cx, &view, "project/blob/j-9/gone/src/lib.rs");
    assert!(cx.has_text(gone), "{:?}", cx.texts());
    cx.update(&view, |forge, _, cx| {
        forge.open_file(
            b"empty.txt".to_vec(),
            "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391".into(),
            cx,
        )
    });
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.nav().gone, None));
    assert!(!cx.has_text(gone), "{:?}", cx.texts());
    assert!(cx.find("forge-blob-header").is_some(), "{:?}", cx.texts());
    route(&mut cx, &view, "project/blob/j-9/gone/src/lib.rs");
    assert!(cx.has_text(gone));
    cx.update(&view, |forge, _, cx| {
        forge.pick_ref(b"refs/heads/feature".to_vec(), cx)
    });
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.nav().gone, None));
    assert!(!cx.has_text(gone));
}

#[test]
fn a_copied_link_that_would_name_another_ref_names_the_commit() {
    let (mut cx, view) = desktop();
    route(&mut cx, &view, "project/blob/feature/empty.txt");
    view.read(|forge| {
        assert_eq!(forge.nav().rev.as_deref(), Some(&b"refs/heads/feature"[..]));
        assert_eq!(
            forge.blob_route("empty.txt"),
            ["blob", "feature", "empty.txt"]
        );
    });
    cx.update(&view, |forge, _, cx| {
        forge.open_file(
            b"src/lib.rs".to_vec(),
            "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391".into(),
            cx,
        )
    });
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(
            forge.blob_route("src/lib.rs"),
            ["blob", FEATURE, "src", "lib.rs"],
            "feature/src is a branch of its own"
        );
    });
    route(&mut cx, &view, "project/blob/v1/empty.txt");
    view.read(|forge| {
        assert_eq!(forge.nav().rev.as_deref(), Some(&b"refs/heads/v1"[..]));
        assert_eq!(forge.blob_route("empty.txt"), ["blob", "v1", "empty.txt"]);
    });
    cx.update(&view, |forge, _, cx| {
        forge.pick_ref(b"refs/tags/v1".to_vec(), cx);
        forge.open_path(b"empty.txt".to_vec(), cx);
    });
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(
            forge.blob_route("empty.txt"),
            ["blob", V1_TAG, "empty.txt"],
            "branch v1 would take the tag's name"
        );
    });
    for (copied, rev) in [
        (format!("project/blob/{FEATURE}/src/lib.rs"), FEATURE),
        (format!("project/blob/{V1_TAG}/empty.txt"), V1_TAG),
    ] {
        route(&mut cx, &view, &copied);
        view.read(|forge| assert_eq!(forge.nav().rev.as_deref(), Some(rev.as_bytes())));
    }
}

#[test]
fn a_phone_says_a_branch_is_gone_on_its_own_page() {
    let (mut cx, view) = phone();
    route(&mut cx, &view, "project/blob/j-9/gone/src/lib.rs");
    assert!(cx.find("forge-page-missing").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("Branch j-9/gone doesn’t exist; it may have merged."));
    assert!(cx.find("forge-gone-open").is_some());
}

#[test]
fn copy_link_names_the_ref_only_off_the_default_branch() {
    let (mut cx, view) = phone();
    let copied = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let seen = copied.clone();
    cx.host()
        .handle::<view::methods::ClipboardWrite>(move |text| {
            *seen.borrow_mut() = text;
            Ok(())
        });
    route(&mut cx, &view, "project/blob/j-177/manual/empty.txt");
    cx.simulate_click("forge-blob-copy-link");
    cx.run_until_parked();
    assert_eq!(
        *copied.borrow(),
        "duck://testnet-0a1b2c3d/@ducktape-industries/forge/project/blob/j-177/manual/empty.txt"
    );
    route(&mut cx, &view, "project/empty.txt");
    cx.simulate_click("forge-blob-copy-link");
    cx.run_until_parked();
    assert_eq!(
        *copied.borrow(),
        "duck://testnet-0a1b2c3d/@ducktape-industries/forge/project/empty.txt"
    );
}

#[test]
fn a_blob_link_ending_in_lines_opens_the_file_with_those_lines_marked() {
    let (mut cx, view) = desktop();
    route(
        &mut cx,
        &view,
        &format!("project/blob/{COMMIT}/src/lib.rs/L2-L3"),
    );
    view.read(|forge| {
        assert_eq!(forge.nav().rev.as_deref(), Some(COMMIT.as_bytes()));
        let open = forge.nav().blob.as_ref().map(|(path, _)| path.clone());
        assert_eq!(open, Some(b"src/lib.rs".to_vec()));
        assert_eq!(forge.marked_lines(b"src/lib.rs"), Some((2, 3)));
        assert_eq!(forge.editor().and_then(|editor| editor.line), Some(2));
    });
    route(&mut cx, &view, &format!("project/blob/{COMMIT}/src/lib.rs"));
    view.read(|forge| assert_eq!(forge.marked_lines(b"src/lib.rs"), None));
}

#[test]
fn a_phone_opens_a_linked_line_range_on_the_file_page() {
    let (mut cx, view) = phone();
    route(
        &mut cx,
        &view,
        &format!("project/blob/{COMMIT}/src/lib.rs/L4"),
    );
    view.read(|forge| {
        let open = forge.nav().blob.as_ref().map(|(path, _)| path.clone());
        assert_eq!(open, Some(b"src/lib.rs".to_vec()));
        assert_eq!(forge.marked_lines(b"src/lib.rs"), Some((4, 4)));
    });
    assert!(cx.find("forge-page-blob").is_some());
}

#[test]
fn the_route_on_screen_is_the_one_that_opens_it() {
    let (mut cx, view) = desktop();
    let showing = |cx: &TestAppContext| {
        cx.host()
            .requests::<view::methods::HostShowing>()
            .last()
            .cloned()
    };
    for to in [
        "project/blob/j-177/manual/empty.txt",
        "project/tree/feature",
        "project/tree/j-177",
        format!("project/tree/{COMMIT}").as_str(),
        "project/empty.txt",
        "project/change/1",
        "project",
    ] {
        route(&mut cx, &view, to);
        assert_eq!(showing(&cx).as_deref(), Some(to));
    }
    route(&mut cx, &view, "project");
    cx.update(&view, |forge, _, cx| {
        forge.pick_ref(b"refs/heads/feature".to_vec(), cx)
    });
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.nav().tab, RepoTab::Readme));
    assert_eq!(
        showing(&cx).as_deref(),
        Some("project/blob/feature/README.md"),
        "the Readme tab at a picked ref names that ref's README"
    );
    route(&mut cx, &view, "project/blob/feature/README.md");
    view.read(|forge| assert_eq!(forge.nav().rev.as_deref(), Some(&b"refs/heads/feature"[..])));
    assert_eq!(
        showing(&cx).as_deref(),
        Some("project/blob/feature/README.md"),
        "the link opens that README at that ref"
    );
    route(&mut cx, &view, "project/tree/feature");
    cx.update(&view, |forge, _, cx| {
        forge.pick_ref(b"refs/tags/v1".to_vec(), cx)
    });
    cx.run_until_parked();
    assert_eq!(
        showing(&cx),
        Some(format!("project/tree/{V1_TAG}")),
        "branch v1 would take the tag's name"
    );
    cx.update(&view, |forge, _, cx| forge.open_repos(cx));
    cx.run_until_parked();
    assert_eq!(showing(&cx).as_deref(), Some(""));
    route(&mut cx, &view, "project/empty.txt");
    view.read(|forge| {
        assert_eq!(forge.blob_route("src/lib.rs"), ["src", "lib.rs"]);
        assert_eq!(forge.blob_route("7")[0], "blob");
        assert_eq!(forge.blob_route("tree/lib.rs")[0], "blob");
    });
}

#[test]
fn every_link_form_forge_previews_opens_the_screen_it_names() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1180., 760.);
    configure(&mut cx, "default");
    with_refs(&mut cx);
    let props = cx.host().stream::<HostSession>();
    let routes = cx.host().stream::<view::methods::HostRoute>();
    let view = cx.open::<Forge>();
    cx.run_until_parked();
    props.send(seat(b"reviewer", Some(2)));
    cx.run_until_parked();
    let tail = |route: &str| route.split('/').map(str::to_owned).collect::<Vec<_>>();
    for change in ["project/1", "project/change/1"] {
        assert_eq!(
            forge::change_link(&tail(change)),
            Some(("project".to_owned(), 1)),
            "{change} is a form forge previews"
        );
        routes.send("project".into());
        cx.run_until_parked();
        routes.send(change.into());
        cx.run_until_parked();
        view.read(|forge| {
            assert_eq!(
                (forge.nav().repo.as_deref(), forge.nav().change),
                (Some("project"), Some(1)),
                "{change}"
            )
        });
        assert!(
            cx.find("forge-change-header").is_some(),
            "{change} opens the change screen: {:?}",
            cx.texts()
        );
        assert!(!cx.has_text("No change/1 on this ref."), "{change}");
    }
    let check = forge::check_path("project", COMMIT, "stable#testflight").join("/");
    assert!(
        forge::check_link(&tail(&check)).is_some(),
        "{check} is a form forge previews"
    );
    routes.send(check);
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(forge.nav().change, None);
        assert_eq!(forge.nav().commit.as_deref(), Some(COMMIT));
    });
    assert!(
        cx.find("forge-commit-detail").is_some(),
        "a check opens its commit: {:?}",
        cx.texts()
    );
    let code = format!("project/blob/{COMMIT}/src/lib.rs/L2-L3");
    assert!(
        forge::code_link(&tail(&code)).is_some(),
        "{code} is a form forge previews"
    );
    routes.send(code);
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(forge.nav().change, None);
        assert_eq!(forge.nav().rev.as_deref(), Some(COMMIT.as_bytes()));
        let open = forge.nav().blob.as_ref().map(|(path, _)| path.clone());
        assert_eq!(open, Some(b"src/lib.rs".to_vec()));
        assert_eq!(forge.marked_lines(b"src/lib.rs"), Some((2, 3)));
    });
}

#[test]
fn every_route_to_a_change_is_asked_as_one_item() {
    let (mut cx, _view) = desktop();
    let asks = cx.host().stream::<view::methods::WatchItemAsks>();
    let asked = [
        "project/1",
        "project/change/1",
        "change:project:1/4",
        "project:1",
        "project/tree/feature",
        "project",
    ];
    for (ask, route) in (0u64..).zip(asked) {
        let route = route.to_owned();
        asks.send(view::methods::ItemAsk { ask, route });
    }
    cx.run_until_parked();
    let items: Vec<String> = (cx.host().requests::<view::methods::AnswerItem>())
        .into_iter()
        .map(|answer| answer.item)
        .collect();
    let change = "project/change/1";
    let expected = [
        change,
        change,
        change,
        change,
        "project/tree/feature",
        "project",
    ];
    assert_eq!(items, expected);
}

#[test]
fn a_route_names_the_place_it_opens_and_a_place_returned_to_opens_again() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1180., 760.);
    configure(&mut cx, "default");
    with_refs(&mut cx);
    let props = cx.host().stream::<HostSession>();
    let routes = cx.host().stream::<view::methods::HostRoute>();
    let returns = cx.host().stream::<view::methods::HostReturn>();
    let view = cx.open::<Forge>();
    cx.run_until_parked();
    props.send(seat(b"reviewer", Some(2)));
    cx.run_until_parked();
    let last = |cx: &TestAppContext| cx.host().requests::<view::methods::HostNavigate>().pop();
    routes.send("project/change/1".into());
    cx.run_until_parked();
    let change = view.read(|forge| forge.shown_route()).into_bytes();
    let named = view::methods::Navigation::Visit(change.clone());
    assert_eq!(last(&cx), Some(named));
    routes.send("project".into());
    cx.run_until_parked();
    returns.send(change.clone());
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.nav().change, Some(1)));
    let stands = view::methods::Navigation::Replace(change);
    assert_eq!(last(&cx), Some(stands));
}
