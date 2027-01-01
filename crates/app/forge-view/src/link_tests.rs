//! A link's change, `blob/<ref>/<path>` and `tree/<ref>/<path>`: every form forge's previews read,
//! a ref with `/` in it, a tag, a commit, a branch that no longer exists, and the Copy link. And
//! the place each page is named by, which the window's Back shows again.
use super::*;
use view::methods::{HostBefore, HostNavigate, HostReturn, HostRoute, Navigation};

const MANUAL: &str = "0000000000000000000000000000000000000002";
const TAGGED: &str = "0000000000000000000000000000000000000003";
const COMMIT: &str = "26607f522099476177a45a8058a93108fba5a84d";
const FEATURE: &str = "0000000000000000000000000000000000000004";
const FEATURE_SRC: &str = "0000000000000000000000000000000000000005";
const V1_TAG: &str = "0000000000000000000000000000000000000006";
const V1_BRANCH: &str = "0000000000000000000000000000000000000007";

fn with_refs(cx: &mut TestAppContext) {
    with_refs_and(cx, |_| None);
}

fn with_refs_and(cx: &mut TestAppContext, said: impl Fn(&Query) -> Option<Reply> + 'static) {
    cx.host().handle::<Ask>(move |query| {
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
            _ => said(&query).unwrap_or_else(|| answer(&query, "default")),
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
        forge.open_path(b"empty.txt".to_vec(), None, cx);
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

fn carries(cx: &TestAppContext, key: &str) -> Option<String> {
    let address = cx.interactivity(key).resource.as_deref();
    address.map(|address| {
        let of_forge = "duck://testnet-0a1b2c3d/@ducktape-industries/forge/";
        address.replacen(of_forge, "", 1)
    })
}

fn leads_to(cx: &TestAppContext, key: &str) -> Vec<String> {
    let wire::Node::RichText { marks, .. } = cx.node(key) else {
        panic!("{key} is no rich text");
    };
    let links = marks.iter().filter_map(|mark| match &mark.mark {
        wire::Mark::Link(to) => Some(to.clone()),
        _ => None,
    });
    links.collect()
}

#[test]
fn a_repository_pressed_with_the_key_held_is_the_hosts_to_open_and_the_list_stays() {
    let (mut cx, _view) = desktop();
    cx.simulate_click_with("forge-repo-project-open", view::Modifiers::control());
    cx.run_until_parked();
    let project = "duck://testnet-0a1b2c3d/@ducktape-industries/forge/project";
    assert_eq!(cx.opened_by_the_host(), [project]);
    assert!(cx.find("forge-repo-project-open").is_some());
}

#[test]
fn a_file_carried_off_a_page_names_the_commit_where_its_copied_link_does() {
    let (mut cx, view) = desktop();
    route(&mut cx, &view, "project/tree/feature");
    press(&mut cx, "forge-tree-src");
    let named = |cx: &TestAppContext, row: &str| carries(cx, &format!("forge-tree-{row}"));
    assert_eq!(
        named(&cx, "empty.txt").as_deref(),
        Some("project/blob/feature/empty.txt")
    );
    assert_eq!(
        named(&cx, "src"),
        Some(format!("project/tree/{FEATURE}/src")),
        "feature/src is a branch of its own"
    );
    assert_eq!(
        named(&cx, "src/lib.rs"),
        Some(format!("project/blob/{FEATURE}/src/lib.rs"))
    );
    cx.update(&view, |forge, _, cx| {
        forge.pick_ref(b"refs/tags/v1".to_vec(), cx)
    });
    cx.run_until_parked();
    assert_eq!(
        named(&cx, "empty.txt"),
        Some(format!("project/blob/{V1_TAG}/empty.txt")),
        "branch v1 would take the tag's name"
    );
    route(&mut cx, &view, "project/tree/v1");
    assert_eq!(
        named(&cx, "empty.txt").as_deref(),
        Some("project/blob/v1/empty.txt")
    );
    route(&mut cx, &view, "project/tree/main");
    assert_eq!(
        named(&cx, "empty.txt").as_deref(),
        Some("project/empty.txt")
    );
}

#[test]
fn a_document_s_link_leads_to_the_file_at_the_commit_where_a_ref_would_take_its_name() {
    let (mut cx, view) = booted("default");
    with_refs_and(&mut cx, |query| match query {
        Query::Blob { oid, .. } => Some(text_blob(oid, "[a](empty.txt) [b](src/lib.rs)")),
        _ => None,
    });
    route(&mut cx, &view, "project");
    cx.update(&view, |forge, _, cx| {
        forge.pick_ref(b"refs/heads/feature".to_vec(), cx)
    });
    cx.run_until_parked();
    let at = |path: &str| format!("duck://testnet-0a1b2c3d/@ducktape-industries/forge/{path}");
    assert_eq!(
        leads_to(&cx, "forge-readme-body-0"),
        [
            at("project/blob/feature/empty.txt"),
            at(&format!("project/blob/{FEATURE}/src/lib.rs")),
        ]
    );
}

fn on_the_refs() -> TestAppContext {
    let (mut cx, view) = desktop();
    route(&mut cx, &view, "project");
    press(&mut cx, "forge-tab-refs");
    cx
}

#[test]
fn a_branch_pressed_with_the_key_held_is_the_hosts_to_open_and_the_list_stays() {
    let mut cx = on_the_refs();
    let pressed = "forge-ref-row-refs/heads/feature/src-open";
    cx.simulate_click_with(pressed, view::Modifiers::control());
    cx.run_until_parked();
    let branch = "duck://testnet-0a1b2c3d/@ducktape-industries/forge/project/tree/feature/src";
    assert_eq!(cx.opened_by_the_host(), [branch]);
    assert!(cx.find(pressed).is_some(), "{:?}", cx.texts());
}

#[test]
fn a_listed_tag_a_branch_shares_its_name_with_is_carried_by_its_commit() {
    let cx = on_the_refs();
    let of = |name: &str| carries(&cx, &format!("forge-ref-row-{name}-open")).expect("an address");
    assert_eq!(of("refs/heads/main"), "project");
    assert_eq!(of("refs/heads/feature/src"), "project/tree/feature/src");
    assert_eq!(of("refs/heads/v1"), "project/tree/v1");
    assert_eq!(of("refs/tags/v1"), format!("project/tree/{V1_TAG}"));
    assert_eq!(of("refs/tags/j-177"), "project/tree/j-177");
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
    let routes = cx.host().stream::<HostRoute>();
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
    let commit = forge_contract::commit_path("project", COMMIT).join("/");
    for link in [check, commit] {
        routes.send("project".into());
        cx.run_until_parked();
        routes.send(link.clone());
        cx.run_until_parked();
        view.read(|forge| {
            assert_eq!(forge.nav().change, None);
            assert_eq!(forge.nav().commit.as_deref(), Some(COMMIT));
        });
        assert!(
            cx.find("forge-commit-detail").is_some(),
            "{link} opens the commit: {:?}",
            cx.texts()
        );
    }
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

const TAG_IS_GONE: &str = "Tag testflight doesn’t exist; it may have been deleted or not made yet.";

fn a_ref(name: &str) -> String {
    let name = name.to_owned();
    forge::Named::Ref { name }.path("project").join("/")
}

fn holding(cx: &mut TestAppContext, more: &'static str, is_held: bool) {
    cx.host().handle::<Ask>(move |query| {
        let mut held = refs("default");
        held.retain(|info| info.name != more.as_bytes());
        held.extend(is_held.then(|| forge::RefInfo {
            name: more.as_bytes().to_vec(),
            target: TAGGED.into(),
        }));
        Ok(match &query {
            Query::RefsUnder { .. } | Query::RefsNamed { .. } => of_refs(held, &query),
            _ => answer(&query, "default"),
        })
    });
    cx.host().stand::<forge::Forge>().moved();
    cx.run_until_parked();
}

#[test]
fn a_link_to_a_branch_or_a_tag_opens_its_files() {
    for (mut cx, view) in [desktop(), phone()] {
        for (name, target) in [
            ("refs/tags/j-177", TAGGED),
            ("refs/heads/feature/src", FEATURE_SRC),
        ] {
            follow(&mut cx, &a_ref(name));
            view.read(|forge| {
                assert_eq!(forge.nav().rev.as_deref(), Some(name.as_bytes()));
                assert_eq!(forge.nav().tab, RepoTab::Code);
            });
            let files = (target.to_owned(), Vec::new());
            assert!(trees_at(&cx).contains(&files), "{:?}", trees_at(&cx));
            assert!(cx.find("forge-gone").is_none(), "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_link_to_a_ref_that_is_not_there_says_so_and_offers_the_default_branch() {
    for (mut cx, view) in [desktop(), phone()] {
        for (name, why) in [
            ("refs/tags/testflight", TAG_IS_GONE),
            (
                "refs/heads/j-9/gone",
                "Branch j-9/gone doesn’t exist; it may have merged.",
            ),
            ("refs/notes/build", "refs/notes/build doesn’t exist."),
        ] {
            follow(&mut cx, &a_ref(name));
            assert!(cx.has_text(why), "{:?}", cx.texts());
            assert!(!cx.has_text("No commits yet"), "{:?}", cx.texts());
            assert!(cx.find("forge-tree-search").is_none(), "no file to filter");
            let showing = cx.host().requests::<view::methods::HostShowing>().pop();
            assert_eq!(showing, Some(a_ref(name)));
            press(&mut cx, "forge-gone-open");
            assert!(!cx.has_text(why), "{:?}", cx.texts());
            view.read(|forge| {
                assert_eq!(forge.nav().rev, None);
                assert_eq!(forge.nav().tab, RepoTab::Code);
            });
        }
    }
}

#[test]
fn a_file_is_edited_on_a_branch_and_only_read_on_a_tag_or_a_commit() {
    let (mut cx, view) = desktop();
    for (link, is_a_branch) in [
        (a_ref("refs/heads/feature"), true),
        (a_ref("refs/tags/j-177"), false),
        (format!("project/tree/{COMMIT}"), false),
    ] {
        follow(&mut cx, &link);
        cx.update(&view, |forge, _, cx| {
            let file = b"src/config.rs".to_vec();
            forge.open_file(file, screen_tests::RUST_OID.to_owned(), cx);
        });
        cx.run_until_parked();
        assert!(cx.find("forge-editor-find").is_some(), "{link} is read");
        let offered = cx.find("forge-editor-edit").is_some();
        assert_eq!(offered, is_a_branch, "{link}");
    }
}

#[test]
fn a_tag_a_reader_waits_for_shows_its_files_once_it_is_pushed() {
    let tag = "refs/tags/testflight";
    for (mut cx, _view) in [desktop(), phone()] {
        follow(&mut cx, &a_ref(tag));
        assert!(cx.has_text(TAG_IS_GONE), "{:?}", cx.texts());
        holding(&mut cx, tag, true);
        assert!(!cx.has_text(TAG_IS_GONE), "{:?}", cx.texts());
        assert!(trees_at(&cx).contains(&(TAGGED.into(), Vec::new())));
    }
}

#[test]
fn a_branch_deleted_while_it_is_browsed_says_so_and_not_that_nothing_was_pushed() {
    for (mut cx, _view) in [desktop(), phone()] {
        holding(&mut cx, "refs/heads/j-9", true);
        follow(&mut cx, "project/tree/j-9");
        assert!(cx.find("forge-gone").is_none(), "{:?}", cx.texts());
        holding(&mut cx, "refs/heads/j-9", false);
        let why = "Branch j-9 doesn’t exist; it may have merged.";
        assert!(cx.has_text(why), "{:?}", cx.texts());
        assert!(!cx.has_text("No commits yet"), "{:?}", cx.texts());
    }
}

#[test]
fn every_address_a_ref_that_is_no_branch_and_no_tag_gives_opens_it_again() {
    let notes = "refs/notes/build";
    let root = a_ref(notes);
    let showing = |cx: &TestAppContext| {
        let shown = cx.host().requests::<view::methods::HostShowing>().pop();
        shown.expect("a route on screen")
    };
    for (mut cx, view) in [desktop(), phone()] {
        holding(&mut cx, notes, true);
        follow(&mut cx, &root);
        assert_eq!(showing(&cx), root);
        assert!(cx.find("forge-gone").is_none(), "{:?}", cx.texts());
        cx.update(&view, |forge, _, cx| {
            forge.open_path(b"empty.txt".to_vec(), None, cx)
        });
        cx.run_until_parked();
        let file = format!("project/blob/{TAGGED}/empty.txt");
        assert_eq!(showing(&cx), file);
        view.read(|forge| {
            assert_eq!(forge.blob_route("src/lib.rs")[..2], ["blob", TAGGED]);
        });
        for (address, rev) in [(&file, TAGGED), (&root, notes)] {
            follow(&mut cx, "project");
            follow(&mut cx, address);
            view.read(|forge| assert_eq!(forge.nav().rev.as_deref(), Some(rev.as_bytes())));
            assert!(cx.find("forge-gone").is_none(), "{:?}", cx.texts());
        }
    }
    let (mut cx, view) = desktop();
    holding(&mut cx, notes, true);
    route(&mut cx, &view, "project/ref");
    let row = format!("forge-ref-row-{notes}-open");
    assert_eq!(carries(&cx, &row), Some(root));
}

#[test]
fn a_link_to_every_branch_or_every_tag_opens_their_list() {
    for (mut cx, view) in [desktop(), phone()] {
        for (link, are_tags) in [
            ("project/ref/refs/tags", true),
            ("project/ref/refs/heads", false),
            ("project/ref", false),
        ] {
            follow(&mut cx, link);
            view.read(|forge| {
                assert_eq!(forge.nav().tab, RepoTab::Refs, "{link}");
                assert_eq!(forge.refs_tags, are_tags, "{link}");
            });
            assert!(cx.find("forge-refs").is_some(), "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_file_in_a_folder_called_as_a_kind_of_link_is_named_with_its_branch() {
    let (mut cx, view) = desktop();
    route(&mut cx, &view, "project/empty.txt");
    view.read(|forge| {
        for word in forge::Named::WORDS {
            let named = forge.blob_route(&format!("{word}/refs/7"));
            assert_eq!(named, ["blob", "main", word, "refs", "7"]);
        }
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
    let expected = [change, change, change, change, "project", "project"];
    assert_eq!(items, expected);
}

fn steps(cx: &TestAppContext) -> Vec<Navigation> {
    cx.host().requests::<HostNavigate>()
}

fn visits(cx: &TestAppContext) -> usize {
    let steps = steps(cx).into_iter();
    steps
        .filter(|step| matches!(step, Navigation::Visit(_)))
        .count()
}

fn place(cx: &TestAppContext) -> Vec<u8> {
    match steps(cx).pop() {
        Some(Navigation::Visit(place) | Navigation::Replace(place)) => place,
        other => panic!("the page shown is named to the window: {other:?}"),
    }
}

fn follow(cx: &mut TestAppContext, link: &str) {
    cx.host().stream::<HostRoute>().send(link.into());
    cx.run_until_parked();
}

fn back_to(cx: &mut TestAppContext, place: &[u8]) {
    cx.host().stream::<HostReturn>().send(place.to_vec());
    cx.run_until_parked();
    let stands = Navigation::Replace(place.to_vec());
    assert_eq!(steps(cx).last(), Some(&stands), "Back stands in its visit");
}

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

#[test]
fn a_route_names_the_place_it_opens_and_a_place_returned_to_opens_again() {
    let (mut cx, view) = desktop();
    follow(&mut cx, "project/change/1");
    assert_eq!(visits(&cx), 1);
    let change = place(&cx);
    follow(&mut cx, "project");
    assert_eq!(visits(&cx), 2);
    back_to(&mut cx, &change);
    view.read(|forge| assert_eq!(forge.nav().change, Some(1)));
}

#[test]
fn a_link_that_names_no_repository_says_so_over_the_list_until_the_reader_goes_on() {
    for (mut cx, _view) in [desktop(), phone()] {
        let said = "This link opens nothing here: .hidden";
        follow(&mut cx, "project");
        follow(&mut cx, ".hidden");
        cx.simulate_seconds(15);
        assert!(cx.has_text(said), "{:?}", cx.texts());
        assert!(cx.lies_over_content("forge-notice"));
        follow(&mut cx, "");
        assert!(!cx.has_text(said), "the list itself");
    }
}

#[test]
fn back_from_a_link_shows_the_tab_the_commit_or_the_file_it_was_pressed_in() {
    for (mut cx, view) in [desktop(), phone()] {
        follow(&mut cx, "project");
        cx.simulate_turn("forge-tab-commits");
        let log = place(&cx);
        press(&mut cx, &format!("forge-commit-{COMMIT}"));
        assert_eq!(visits(&cx), 2, "a commit opened from the list is one step");
        let commit = place(&cx);
        back_to(&mut cx, &log);
        assert!(cx.find("forge-commit-diff").is_none());
        view.read(|forge| assert_eq!(forge.nav().tab, RepoTab::Commits));
        press(&mut cx, "forge-tab-code");
        press(&mut cx, "forge-tree-README.md");
        let file = place(&cx);
        follow(&mut cx, "project/change/1");
        back_to(&mut cx, &file);
        view.read(|forge| {
            let nav = forge.nav();
            let (path, _) = nav.blob.as_ref().expect("the file is open");
            assert_eq!((nav.change, path.as_slice()), (None, &b"README.md"[..]));
        });
        back_to(&mut cx, &commit);
        assert!(cx.find("forge-commit-diff").is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn links_to_two_commits_of_one_repository_are_two_places() {
    let (mut cx, view) = desktop();
    let link = |commit: &str| forge::check_path("project", commit, "gates#tests").join("/");
    follow(&mut cx, &link(COMMIT));
    let first = place(&cx);
    follow(&mut cx, &link(MANUAL));
    assert_eq!(visits(&cx), 2);
    assert_ne!(place(&cx), first);
    back_to(&mut cx, &first);
    view.read(|forge| assert_eq!(forge.nav().commit.as_deref(), Some(COMMIT)));
}

#[test]
fn back_from_a_change_shows_the_tab_and_the_file_a_link_was_pressed_in() {
    let (mut cx, view) = phone();
    follow(&mut cx, "project/change/1");
    cx.simulate_turn("forge-change-tab-files");
    let files = place(&cx);
    press(&mut cx, "forge-file-src/lib.rs");
    assert_eq!(visits(&cx), 2, "a file is a page over the change");
    let file = place(&cx);
    follow(&mut cx, "project");
    back_to(&mut cx, &file);
    view.read(|forge| assert_eq!(forge.nav().diff_path.as_deref(), Some(&b"src/lib.rs"[..])));
    back_to(&mut cx, &files);
    view.read(|forge| {
        let nav = forge.nav();
        assert_eq!((nav.change, nav.change_tab), (Some(1), ChangeTab::Files));
        assert_eq!(nav.diff_path, None);
    });
}

fn answers(cx: &mut TestAppContext, answer: impl Fn(&Query) -> Reply + 'static) {
    cx.host().handle::<Ask>(move |query| Ok(answer(&query)));
    cx.host().stand::<forge::Forge>().moved();
    cx.run_until_parked();
}

fn readme_links_to(cx: &mut TestAppContext, file: &'static str) {
    let Reply::Tree { page, .. } = reply("tree") else {
        panic!("the root is a page of its tree");
    };
    let mut entries = page.items.into_iter();
    let readme = entries.find(|entry| entry.name == b"README.md");
    let readme = readme.expect("the root holds a README").oid;
    answers(cx, move |query| match query {
        Query::Blob { oid, .. } if *oid == readme => text_blob(oid, &format!("[the file]({file})")),
        _ => answer(query, "default"),
    });
}

fn follow_the_readme_s_link(cx: &mut TestAppContext) {
    cx.simulate_rich_click("forge-readme-body-0", 0);
    cx.run_until_parked();
}

fn open_file(view: &Entity<Forge>) -> Option<Vec<u8>> {
    view.read(|forge| forge.nav().blob.as_ref().map(|(path, _)| path.clone()))
}

fn scrolls_to(cx: &TestAppContext) -> Option<usize> {
    fn asked(node: &wire::Node) -> Option<usize> {
        let here = match node {
            wire::Node::UniformList { scroll_request, .. } => {
                scroll_request.as_ref().map(|request| request.index)
            }
            wire::Node::List { commands, .. } => {
                commands.iter().rev().find_map(|command| match command {
                    wire::ListCommand::ScrollTo(to) => Some(to.item_ix),
                    _ => None,
                })
            }
            _ => None,
        };
        here.or_else(|| node.children().iter().find_map(asked))
    }
    asked(cx.find("forge-blob-lines").expect("the file is drawn"))
}

#[test]
fn a_link_followed_in_a_document_is_one_visit_and_back_shows_the_document() {
    for (mut cx, view) in [desktop(), phone()] {
        readme_links_to(&mut cx, "empty.txt");
        follow(&mut cx, "project");
        let readme = place(&cx);
        follow_the_readme_s_link(&mut cx);
        assert_eq!(open_file(&view), Some(b"empty.txt".to_vec()));
        assert_eq!(visits(&cx), 2);
        assert_eq!(cx.back_handler(), None, "Back from it is the window's");
        back_to(&mut cx, &readme);
        view.read(|forge| assert_eq!(forge.nav().tab, RepoTab::Readme));
    }
}

#[test]
fn a_file_returned_to_is_read_as_it_is_by_then() {
    for (mut cx, _view) in [desktop(), phone()] {
        follow(&mut cx, "project");
        press(&mut cx, "forge-tab-code");
        press(&mut cx, "forge-tree-empty.txt");
        assert!(cx.has_text("one"), "{:?}", cx.texts());
        let file = place(&cx);
        follow(&mut cx, "project/change/1");
        answers(&mut cx, |query| match query {
            Query::RefsUnder { .. } | Query::RefsNamed { .. } => {
                let moved = |info: forge::RefInfo| forge::RefInfo {
                    target: MANUAL.into(),
                    ..info
                };
                of_refs(refs("default").into_iter().map(moved).collect(), query)
            }
            Query::Tree { at, .. } if at == MANUAL => {
                let mut tree = answer(query, "default");
                if let Reply::Tree { page, .. } = &mut tree {
                    for entry in &mut page.items {
                        entry.oid = FEATURE.into();
                    }
                }
                tree
            }
            Query::Blob { oid, .. } if oid == FEATURE => text_blob(oid, "written since"),
            _ => answer(query, "default"),
        });
        back_to(&mut cx, &file);
        assert!(cx.has_text("written since"), "{:?}", cx.texts());
    }
}

#[test]
fn back_opens_a_file_whose_folder_was_closed_over_it() {
    let (mut cx, view) = desktop();
    follow(&mut cx, "project");
    press(&mut cx, "forge-tab-code");
    press(&mut cx, "forge-tree-src");
    press(&mut cx, "forge-tree-src/lib.rs");
    press(&mut cx, "forge-tree-src");
    assert!(
        cx.find("forge-tree-src/lib.rs").is_none(),
        "{:?}",
        cx.texts()
    );
    let file = place(&cx);
    follow(&mut cx, "project/change/1");
    back_to(&mut cx, &file);
    assert_eq!(open_file(&view), Some(b"src/lib.rs".to_vec()));
    assert!(
        cx.find("forge-tree-src/lib.rs").is_none(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn back_keeps_the_marked_lines_and_leaves_where_the_file_stands_to_the_window() {
    let link = format!("project/blob/{COMMIT}/src/lib.rs/L2-L3");
    for (mut cx, view) in [desktop(), phone()] {
        follow(&mut cx, &link);
        assert_eq!(scrolls_to(&cx), Some(1), "the link goes to its lines");
        let file = place(&cx);
        follow(&mut cx, "project/empty.txt");
        back_to(&mut cx, &file);
        view.read(|forge| assert_eq!(forge.marked_lines(b"src/lib.rs"), Some((2, 3))));
        assert_eq!(scrolls_to(&cx), None);
    }
}

fn no_visit_is_before(cx: &mut TestAppContext) {
    cx.host().stream::<HostBefore>().send(false);
    cx.run_until_parked();
}

#[test]
fn a_folder_is_one_place_whatever_lines_were_marked_in_the_file_over_it() {
    let (mut cx, view) = phone();
    no_visit_is_before(&mut cx);
    let folders = ["", "/L2-L3"].map(|lines| {
        let link = format!("project/blob/{COMMIT}/src/lib.rs{lines}");
        follow(&mut cx, &link);
        assert!(open_file(&view).is_some());
        cx.simulate_back();
        cx.run_until_parked();
        assert_eq!(open_file(&view), None);
        place(&cx)
    });
    assert_eq!(folders[0], folders[1]);
}

#[test]
fn a_link_that_names_no_lines_marks_none_in_a_file_marked_before() {
    for (mut cx, view) in [desktop(), phone()] {
        readme_links_to(&mut cx, "src/lib.rs");
        no_visit_is_before(&mut cx);
        follow(&mut cx, &format!("project/blob/{COMMIT}/src/lib.rs/L2-L3"));
        if cx.find("forge-tab-readme").is_none() {
            cx.simulate_back();
            cx.run_until_parked();
            press(&mut cx, "forge-crumb-0");
        }
        press(&mut cx, "forge-tab-readme");
        follow_the_readme_s_link(&mut cx);
        assert_eq!(open_file(&view), Some(b"src/lib.rs".to_vec()));
        view.read(|forge| assert_eq!(forge.marked_lines(b"src/lib.rs"), None));
    }
}

#[test]
fn a_file_is_one_page_under_a_finger_whichever_of_its_lines_a_link_marked() {
    for (touch, (mut cx, _view)) in [(false, desktop()), (true, phone())] {
        let [whole, marked] = ["", "/L2-L3"].map(|lines| {
            follow(&mut cx, &format!("project/blob/{COMMIT}/src/lib.rs{lines}"));
            place(&cx)
        });
        assert_eq!(whole == marked, touch);
    }
}

#[test]
fn back_to_a_link_whose_branch_is_gone_says_so_again() {
    for (mut cx, _view) in [desktop(), phone()] {
        let gone = "Branch j-9/gone doesn’t exist; it may have merged.";
        follow(&mut cx, "project/blob/j-9/gone/src/lib.rs");
        let dead = place(&cx);
        follow(&mut cx, "project/change/1");
        assert!(!cx.has_text(gone), "{:?}", cx.texts());
        back_to(&mut cx, &dead);
        assert!(cx.has_text(gone), "{:?}", cx.texts());
    }
}

#[test]
fn settings_changed_and_not_saved_stay_their_own_repository_s() {
    let (mut cx, _view) = booted_as("default", 1);
    let picked = |cx: &TestAppContext| {
        ["force", "delete"].map(|name| {
            let switch = cx.interactivity(&format!("forge-settings-{name}"));
            switch.aria.toggled == Some(view::Toggled::True)
        })
    };
    follow(&mut cx, "project");
    press(&mut cx, "forge-tab-settings");
    press(&mut cx, "forge-settings-force");
    let project = place(&cx);
    follow(&mut cx, "other");
    press(&mut cx, "forge-tab-settings");
    assert_eq!(picked(&cx), [false, false]);
    press(&mut cx, "forge-settings-delete");
    let other = place(&cx);
    back_to(&mut cx, &project);
    assert_eq!(picked(&cx), [true, false]);
    back_to(&mut cx, &other);
    assert_eq!(picked(&cx), [false, true]);
    press(&mut cx, "forge-settings-save");
    let sent = cx.host().requests::<SubmitForge>();
    let saved = Op::SettingsEdit {
        repo: "other".into(),
        head: None,
        allow_force: None,
        allow_delete: Some(true),
    };
    assert_eq!(sent, [saved], "one repository is saved");
}

#[test]
fn a_place_an_older_view_named_by_its_route_alone_still_opens() {
    let (mut cx, view) = desktop();
    follow(&mut cx, "project");
    let returns = cx.host().stream::<HostReturn>();
    returns.send(b"project/change/1".to_vec());
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.nav().change, Some(1)));
    returns.send(Vec::new());
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.nav().repo, None));
}

#[test]
fn a_route_that_names_the_item_on_screen_leaves_the_reader_where_they_stand() {
    let (mut cx, view) = desktop();
    follow(&mut cx, "project/empty.txt");
    let (file, before) = (place(&cx), visits(&cx));
    follow(&mut cx, "project");
    assert_eq!((place(&cx), visits(&cx)), (file, before + 1));
    follow(&mut cx, "project/change/1");
    press(&mut cx, "forge-change-tab-files");
    follow(&mut cx, "project/change/1");
    view.read(|forge| assert_eq!(forge.nav().change_tab, crate::state::ChangeTab::Files));
    follow(&mut cx, "project");
    view.read(|forge| assert_eq!(forge.nav().change, None));
}

#[test]
fn back_from_a_change_its_link_opened_leads_to_the_changes() {
    let (mut cx, view) = desktop();
    follow(&mut cx, "project/change/1");
    press(&mut cx, "forge-change-back");
    view.read(|forge| {
        let nav = forge.nav();
        assert_eq!(
            (nav.change, nav.tab),
            (None, crate::state::RepoTab::Changes)
        );
    });
}

#[test]
fn a_code_link_is_one_visit_from_the_press_on_and_its_file_is_put_where_it_stands() {
    let (mut cx, view) = phone();
    cx.host().never::<Ask>();
    follow(&mut cx, &format!("project/blob/{COMMIT}/src/lib.rs/L2-L3"));
    assert!(cx.has_text("lib.rs"), "{:?}", cx.texts());
    let depth = |cx: &TestAppContext, page: &str| cx.interactivity(page).page;
    assert_eq!(depth(&cx, "forge-page-landing"), None, "not known yet");
    assert_eq!(visits(&cx), 1);
    assert_eq!(cx.back_handler(), None, "Back leads to the link");
    let on_its_way = place(&cx);
    with_refs(&mut cx);
    cx.host().answer_held::<Ask>();
    cx.run_until_parked();
    assert_eq!(open_file(&view), Some(b"src/lib.rs".to_vec()));
    assert_eq!(depth(&cx, "forge-page-blob"), Some(3));
    assert_eq!((visits(&cx), cx.back_handler()), (1, None));
    let file = place(&cx);
    follow(&mut cx, "project/change/1");
    cx.host().stream::<HostReturn>().send(on_its_way);
    cx.run_until_parked();
    assert_eq!((place(&cx), visits(&cx)), (file, 2));
}

#[test]
fn a_code_link_whose_ref_could_not_be_read_says_why_and_is_read_again_where_it_stands() {
    let (mut cx, view) = phone();
    cx.host().handle::<Ask>(|query| match &query {
        Query::RefsNamed { names, .. }
            if names.iter().any(|name| name.ends_with(COMMIT.as_bytes())) =>
        {
            Err(view::host::Error::new("unavailable", "the node is away"))
        }
        _ => Ok(answer(&query, "default")),
    });
    follow(&mut cx, &format!("project/blob/{COMMIT}/src/lib.rs"));
    assert!(cx.find("forge-page-landing").is_some());
    assert!(
        cx.find("forge-landing-refused").is_some(),
        "{:?}",
        cx.texts()
    );
    with_refs(&mut cx);
    press(&mut cx, "forge-landing-retry");
    assert_eq!(open_file(&view), Some(b"src/lib.rs".to_vec()));
    assert_eq!(visits(&cx), 1);
}

#[test]
fn a_code_link_whose_ref_is_gone_shows_its_reading_until_the_root_tells_where_its_path_begins() {
    let is_the_root = |query: &Query| matches!(query, Query::Tree { .. });
    let is_the_head = |query: &Query| match query {
        Query::RefsNamed { names, .. } => !names.iter().any(|name| name.ends_with(b"j-9")),
        _ => false,
    };
    let holds: [fn(&Query) -> bool; 2] = [is_the_root, is_the_head];
    for is_held in holds {
        let (mut cx, view) = phone();
        cx.host().handle_or_hold::<Ask>(move |query| {
            (!is_held(&query)).then(|| Ok(answer(&query, "default")))
        });
        follow(&mut cx, "project/blob/j-9/gone/src/lib.rs");
        assert!(cx.find("forge-page-landing").is_some());
        assert!(
            cx.is_reading(&crate::words::READING_TREE.said),
            "{:?}",
            cx.texts()
        );
        with_refs(&mut cx);
        cx.host().answer_held::<Ask>();
        cx.run_until_parked();
        let gone = Some(("j-9/gone".into(), "src/lib.rs".into()));
        view.read(|forge| assert_eq!(forge.nav().gone, gone));
        assert!(cx.find("forge-page-missing").is_some());
        assert_eq!(visits(&cx), 1);
    }
}

/// Forge's account and the program it acts as, on a network that runs forge under a name of its own.
fn known_where_forge_is(
    name: &'static str,
) -> impl Fn(identity_role::Query) -> identity_role::Reply {
    let mut accounts = accounts();
    for account in accounts
        .iter_mut()
        .filter(|account| account.number == FORGE)
    {
        account.control = identity_role::Control::System {
            program: name.into(),
        };
    }
    move |query| {
        identity_role::mock::held(&accounts, &query).expect("an identity query of the view's")
    }
}

#[test]
fn where_forge_runs_under_another_name_all_the_view_writes_names_it_by_that_one() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1180., 760.);
    configure(&mut cx, "default");
    let known = known_where_forge_is("forge");
    cx.host()
        .handle::<ProgramQuery<Identity>>(move |query| Ok(known(query)));
    let sessions = cx.host().stream::<HostSession>();
    let view = cx.open::<Forge>();
    cx.run_until_parked();
    sessions.send(Session {
        runs_as: vec![(forge::PROGRAM.into(), "forge".into())],
        ..seat(b"reviewer", Some(1))
    });
    cx.run_until_parked();
    press(&mut cx, "forge-repo-project-open");
    let of_forge = "duck://testnet-0a1b2c3d/forge/project";
    view.read(|forge| {
        assert_eq!(forge.repo_link("project"), of_forge);
        let file = forge.browsed().link("blob", b"empty.txt");
        assert!(
            file.as_ref().is_some_and(|link| link.starts_with(of_forge)),
            "{file:?}"
        );
    });
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-change-1");
    view.read(|forge| {
        let change = forge.change_link(1);
        assert!(
            change
                .as_ref()
                .is_some_and(|link| link.starts_with(of_forge)),
            "{change:?}"
        );
    });

    let talked = cx.host().requests::<ProgramQuery<messaging_trait::Asked>>();
    let addresses: Vec<_> = (talked.into_iter())
        .filter_map(|query| match query {
            messaging_trait::Query::Messages { at, .. } => Some(at.resource.program),
            _ => None,
        })
        .collect();
    assert!(
        !addresses.is_empty(),
        "the change's conversation is asked for"
    );
    assert!(
        addresses.iter().all(|program| program == "forge"),
        "{addresses:?}"
    );
    assert!(cx.has_text("Reading it now"), "{:?}", cx.texts());
    assert!(
        !cx.has_text("raw forge text"),
        "forge's own lines are read as events: {:?}",
        cx.texts()
    );

    let owned = cx
        .host()
        .requests::<ProgramQuery<ownership_role::Contract>>();
    let policies: Vec<_> = (owned.into_iter())
        .filter_map(|query| match query {
            ownership_role::Query::Rule {
                of: ownership_role::Of::Item { program, .. },
                ..
            } => Some(program),
            _ => None,
        })
        .collect();
    assert!(!policies.is_empty(), "who may write is asked for");
    assert!(
        policies.iter().all(|program| program == "forge"),
        "{policies:?}"
    );
}
