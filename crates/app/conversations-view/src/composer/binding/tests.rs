use super::super::Send;
use super::super::draft::host;
use super::*;
use serde::{Deserialize, Serialize};
use view::testing::{self, TestAppContext};
use view::{Keystroke, Modifiers};
use wire::keyboard::{Key, Named};

mod placement;

#[derive(Default, Serialize, Deserialize)]
struct ComposerView {
    draft: Draft,
    choices: Vec<MentionChoice>,
    #[serde(skip)]
    events: Vec<String>,
}

impl View for ComposerView {
    const NAME: &'static str = "ComposerView";
    // the composer moves focus back to its editor and asks it for edits
    // (`host.widget`)
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
    const SHORTCUTS: &'static [view::Shortcut] = crate::shortcuts::SHORTCUTS;
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self {
            draft: Draft::from_body("hello", &[]),
            ..Self::default()
        }
    }
}

impl Render for ComposerView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let draft = self.draft.clone();
        let choices = self.choices.clone();
        view(
            &draft,
            "c",
            "New message",
            "Message #general",
            Commit::Send,
            true,
            false,
            &choices,
            &|_| None,
            nothing_beside(),
            cx,
            |view, event, window, cx| {
                view.events.push(match &event {
                    Event::Action(tag) => format!("action:{tag}"),
                    Event::Changed(_) => "changed".into(),
                    Event::Key(..) => "key".into(),
                    Event::Dropped(_) => "dropped".into(),
                    Event::Attach(_) => "attach".into(),
                });
                let choices = view.choices.clone();
                if let Outcome::Action(tag) = view.draft.handle(event, "c", &choices, window) {
                    view.events.push(format!("outcome:{tag}"));
                }
                cx.notify();
            },
        )
    }
}

fn walk(node: &wire::Node, seen: &mut impl FnMut(&wire::Node)) {
    seen(node);
    for child in node.children() {
        walk(child, seen);
    }
}

/// The composer's tree, audited, and the table its nodes' styles are in.
fn drawn_styled(draft: &Draft) -> (wire::Node, wire::Styles) {
    let (tree, styles) = lowered_styled(draft, "c", &[]);
    testing::assert_accessible(&tree);
    (tree, styles)
}

/// The composer's tree, held to the audit as a view's tests hold it.
fn drawn_with(draft: &Draft, key: &str, choices: &[MentionChoice]) -> wire::Node {
    let tree = lowered(draft, key, choices);
    testing::assert_accessible(&tree);
    tree
}

fn nothing_beside() -> Pieces<'static> {
    Pieces {
        ladder: design::POINTER,
        share: Share::OfThePane,
        shows: Default::default(),
        chips: BTreeMap::new(),
        strip: None,
        tools: Vec::new(),
        tokens: Vec::new(),
        seen: None,
        is_bare: false,
    }
}

// The composer's tree, unaudited.
fn lowered(draft: &Draft, key: &str, choices: &[MentionChoice]) -> wire::Node {
    lowered_styled(draft, key, choices).0
}

fn lowered_styled(
    draft: &Draft,
    key: &str,
    choices: &[MentionChoice],
) -> (wire::Node, wire::Styles) {
    let (tree, styles, _) = testing::lower(|cx| {
        view(
            draft,
            key,
            "New message",
            "Message #general",
            Commit::Send,
            true,
            false,
            choices,
            &|_| None,
            nothing_beside(),
            cx,
            |_: &mut ComposerView, _, _, _| {},
        )
    });
    (tree, styles)
}

fn find_field(root: &wire::Node) -> Option<&wire::Node> {
    if matches!(root, wire::Node::Field { .. }) {
        return Some(root);
    }
    root.children().iter().find_map(find_field)
}

fn field_node(root: &wire::Node) -> &wire::Node {
    find_field(root).expect("composer includes one field")
}

fn node<'a>(root: &'a wire::Node, key: &str) -> Option<&'a wire::Node> {
    if root.key() == Some(key) {
        return Some(root);
    }
    root.children().iter().find_map(|child| node(child, key))
}

fn clickable(root: &wire::Node, key: &str) -> Option<u32> {
    let Some(wire::Node::Container(wire::ContainerNode {
        interactivity: Some(interactivity),
        ..
    })) = node(root, key)
    else {
        return None;
    };
    interactivity.on_click
}

fn roster() -> Vec<MentionChoice> {
    vec![MentionChoice {
        token: "<@1>".into(),
        label: "Ada".into(),
        hint: None,
        picture: None,
        offered: true,
        sigil: '@',
        typed: false,
        group: None,
        network: None,
        logo: None,
    }]
}

fn caret(body: &str, at: usize) -> Draft {
    let draft = Draft::from_body(body, &roster());
    host::selects(&draft.field, at..at);
    draft
}

fn claimed(draft: &Draft) -> Vec<wire::KeyClaim> {
    // the key claims, with the menu open or shut
    let root = lowered(draft, "c", &roster());
    let wire::Node::Field { claims, .. } = field_node(&root) else {
        unreachable!()
    };
    claims.to_vec()
}

fn bare(key: Named) -> wire::KeyClaim {
    wire::KeyClaim {
        key: Key::Named(key),
        modifiers: Modifiers::default(),
        command: false,
    }
}

/// One edit the view asked of the host: target, revision, range, text, token.
type Replace = (
    wire::ElementIdWire,
    u64,
    std::ops::Range<usize>,
    String,
    Option<String>,
);

/// The edits the view asked of the host, in order.
fn replaces(cx: &TestAppContext) -> Vec<Replace> {
    cx.host()
        .requests::<HostWidget>()
        .into_iter()
        .filter_map(|command| match command {
            wire::WidgetCommand::Replace {
                target,
                revision,
                range,
                text,
                token,
                ..
            } => Some((
                target.last().cloned().unwrap(),
                revision,
                range.range(),
                text,
                token,
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn every_mark_is_the_same_square_and_the_field_writes_at_body_size() {
    let draft = Draft::from_body("hello", &roster());
    host::selects(&draft.field, 0..5);
    let (root, styles) = drawn_styled(&draft);
    let mut marks = Vec::new();
    let mut body_size = None;
    let mut editor_bounds = None;
    walk(&root, &mut |node| match node {
        wire::Node::Container(wire::ContainerNode {
            style,
            interactivity: Some(interactivity),
            ..
        }) if interactivity.role == Some(Role::Button) => {
            let style = &styles[*style];
            let side = view::design::rem(design::height::CONTROL);
            if style.size.width == Some(side.into()) && style.size.height == Some(side.into()) {
                marks.push(interactivity.aria.label.clone());
            }
        }
        wire::Node::Field { style, .. } => {
            let style = &styles[*style];
            body_size = style.text.font_size;
            editor_bounds = Some((style.min_size.height, style.max_size.height));
        }
        _ => {}
    });
    assert_eq!(
        marks.len(),
        7,
        "attach, Send and, over a selection, bold, italic, code, link and quote are control-high squares"
    );
    assert_eq!(
        body_size,
        Some(view::design::rem(design::type_scale::BODY).into())
    );
    // the field grows with what is written, between a floor and a ceiling
    assert!(
        matches!(editor_bounds, Some((Some(_), Some(_)))),
        "{editor_bounds:?}"
    );
}

/// A draft restored from a body carries its mention as one span of the
/// field, and is a document the host has not seen.
#[test]
fn a_restored_mention_draft_is_a_new_document_with_its_mention_as_a_span() {
    let choices = roster();
    let before = Draft::default().field.generation();
    let draft = Draft::from_body("Hi <@1>", &choices);
    let root = drawn_with(&draft, "c", &choices);
    let wire::Node::Field {
        value,
        tokens,
        generation,
        ..
    } = field_node(&root)
    else {
        unreachable!()
    };
    assert_eq!(value, "Hi @Ada");
    assert_eq!(
        &tokens[..],
        &[wire::TextToken {
            range: wire::TextRange::from(3..7),
            id: "<@1>".into(),
        }]
    );
    assert!(*generation > before);
}

#[test]
fn toolbar_mention_and_restore_actions_have_reachable_aria_routes() {
    let choices = roster();
    let mut draft = caret("@A", 2);
    draft.failed_send = Some(Send {
        body: "older".into(),
        quote: None,
        to_channel: false,
        over: None,
    });
    let root = lowered(&draft, "c", &choices);
    let picked = caret("hello", 0);
    host::selects(&picked.field, 0..5);
    let over_a_selection = lowered(&picked, "c", &choices);
    for (tree, key, label) in [
        (&over_a_selection, "c/bold", "Bold"),
        (&over_a_selection, "c/italic", "Italic"),
        (&over_a_selection, "c/code", "Code"),
        (&over_a_selection, "c/link", "Link"),
        (&over_a_selection, "c/quote", "Quote"),
        (&root, "c/restore", "Restore"),
    ] {
        let Some(wire::Node::Container(wire::ContainerNode {
            interactivity: Some(interactivity),
            ..
        })) = node(tree, key)
        else {
            panic!("missing composer action {key}");
        };
        assert!(interactivity.on_click.is_some(), "{key} has no route");
        assert!(interactivity.focusable, "{key} takes no focus");
        assert_eq!(interactivity.aria.label.as_deref(), Some(label));
    }
    let Some(wire::Node::Container(wire::ContainerNode {
        interactivity: Some(interactivity),
        ..
    })) = node(&root, "c/mention/<@1>")
    else {
        panic!("missing mention action");
    };
    assert!(interactivity.on_click.is_some());
    assert_eq!(interactivity.role, Some(Role::ListBoxOption));
    assert_eq!(interactivity.aria.label.as_deref(), Some("@Ada"));
    // with the menu open, and shut, the whole composer passes the audit
    drawn_with(&draft, "c", &choices);
    host::selects(&draft.field, 0..0);
    drawn_with(&draft, "c", &choices);
}

#[test]
fn the_mention_menu_is_a_list_whose_picked_person_is_heard_from_the_field() {
    let root = drawn_with(&caret("@A", 2), "c", &roster());
    let held = |key| match node(&root, key) {
        Some(wire::Node::Container(wire::ContainerNode {
            interactivity: Some(interactivity),
            ..
        })) => Some(interactivity.clone()),
        _ => None,
    };
    let menu = held("c/mention-menu").expect("the menu is open");
    assert_eq!(menu.role, Some(Role::ListBox));
    assert!(menu.focusable, "one stop for the whole list");
    let row = held("c/mention/<@1>").expect("Ada is offered");
    assert_eq!(row.role, Some(Role::ListBoxOption));
    assert!(!row.focusable && row.on_click.is_some());
    assert_eq!(row.aria.selected, Some(true));
    let place = (row.aria.position_in_set, row.aria.size_of_set);
    assert_eq!(place, (Some(1), Some(1)));
    assert!(row.aria.active_descendant, "the field is heard to be on it");
    let field = crate::composer::draft::editor_id("c");
    let Some(wire::Node::Field { options, .. }) = node(&root, &field) else {
        panic!("the field")
    };
    let list = wire::ElementIdWire::Name("c/mention-menu".into());
    assert_eq!(options.walks, Some(list));
}

#[test]
fn under_a_finger_return_is_the_keyboards_newline_unless_it_picks_a_mention() {
    let enter = bare(Named::Enter);
    assert!(!caret("hello", 5).claims(&roster(), true).contains(&enter));
    assert!(caret("@A", 2).claims(&roster(), true).contains(&enter));
    assert!(caret("hello", 5).claims(&roster(), false).contains(&enter));
    let shut = caret("hello", 5);
    assert_eq!(shut.key_tag(&key("enter"), false, &roster(), true), None);
    assert_eq!(
        shut.key_tag(&key("enter"), false, &roster(), false)
            .as_deref(),
        Some("send")
    );
}

#[test]
fn the_arrows_are_claimed_only_while_the_menu_is_open() {
    let closed = claimed(&caret("hello", 5));
    for key in [Named::ArrowUp, Named::ArrowDown, Named::Escape] {
        assert!(!closed.contains(&bare(key)), "{key:?} belongs to the host");
    }
    let word = claimed(&caret("#tag", 4));
    assert!(!word.contains(&bare(Named::ArrowUp)), "a # no room answers");
    let open = claimed(&caret("@A", 2));
    for key in [Named::ArrowUp, Named::ArrowDown, Named::Escape] {
        assert!(open.contains(&bare(key)), "{key:?} belongs to the menu");
    }
}

/// Editing and history are the engine's: no state of the draft claims
/// Backspace, Delete, undo or redo, and a read-only composer claims
/// nothing.
#[test]
fn no_claim_is_on_a_key_the_engine_owns() {
    for draft in [
        Draft::default(),
        caret("hello", 2),
        caret("hello", 5),
        caret("@A", 2),
    ] {
        let claims = claimed(&draft);
        assert!(claims.contains(&bare(Named::Enter)));
        assert!(
            claims.iter().all(|claim| !claim.engine_owned()),
            "{claims:?}"
        );
    }
    let (root, _, _) = testing::lower(|cx| {
        view(
            &caret("@A", 2),
            "c",
            "New message",
            "Message #general",
            Commit::Send,
            false,
            false,
            &roster(),
            &|_| None,
            nothing_beside(),
            cx,
            |_: &mut ComposerView, _, _, _| {},
        )
    });
    let wire::Node::Field {
        claims,
        options,
        on_key,
        ..
    } = field_node(&root)
    else {
        unreachable!()
    };
    assert!(claims.is_empty() && on_key.is_none() && options.read_only);
}

#[test]
fn a_link_is_the_shifted_k_and_the_plain_k_stays_the_apps_search() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<ComposerView>();
    assert!(claims_a_press(&cx, "ctrl-shift-k"));
    assert!(!claims_a_press(&cx, "ctrl-k"));
    cx.simulate_focus("c/editor");
    cx.simulate_field_key("c/editor", "ctrl-shift-k");
    view.read(|view| assert_eq!(view.events[0], "action:link"));
}

#[test]
fn a_mark_is_made_by_the_key_the_person_gave_it() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<ComposerView>();
    cx.simulate_shortcut(view::Shortcut::BOLD, &["alt-b"]);
    assert!(claims_a_press(&cx, "alt-b"));
    assert!(!claims_a_press(&cx, "ctrl-b"), "the engine's again");
    cx.simulate_focus("c/editor");
    cx.simulate_field_key("c/editor", "alt-b");
    view.read(|view| assert_eq!(view.events[0], "action:bold"));
}

fn claims_a_press(cx: &TestAppContext, keystroke: &'static str) -> bool {
    let wire::Node::Field { claims, .. } = cx.node("c/editor") else {
        unreachable!()
    };
    let is_a_mac = false;
    claims
        .iter()
        .any(|claim| claim.matches(&key(keystroke), is_a_mac))
}

fn key(keystroke: &'static str) -> wire::keyboard::KeyState {
    (&Keystroke::parse(keystroke).unwrap()).into()
}

/// A `:` and one letter is a face like `:D`, so Enter sends it; a second letter opens the emoji
/// menu, where Enter picks the best match.
#[test]
fn a_colon_and_one_letter_is_sent_and_two_letters_offer_emoji() {
    let emoji = |token: &str, label: &str, typed| MentionChoice {
        token: token.into(),
        label: label.into(),
        hint: None,
        picture: None,
        offered: true,
        sigil: ':',
        typed,
        group: None,
        network: None,
        logo: None,
    };
    let choices = vec![
        emoji(":duckdance:", "duckdance", false),
        emoji("🦆", "duck", true),
    ];
    for face in ["sounds good :d", "sounds good :D", "sounds good :3"] {
        let draft = caret(face, face.len());
        assert_eq!(
            draft
                .key_tag(&key("enter"), false, &choices, false)
                .as_deref(),
            Some("send"),
            "{face}"
        );
    }
    let draft = caret("sounds good :du", 15);
    assert_eq!(
        draft
            .key_tag(&key("enter"), false, &choices, false)
            .as_deref(),
        Some("mention")
    );
}

/// Down picks the second name and Enter takes it as one span with a space
/// after; Escape shuts the menu and Enter then sends, once per press.
/// Every edit is asked of the host at the revision the draft knows, never
/// applied here.
#[test]
fn menu_navigation_then_enter_picks_a_stable_identity_and_escape_leaves_enter_to_send() {
    let choices = vec![
        MentionChoice {
            token: "<@1>".into(),
            label: "Ada".into(),
            hint: None,
            picture: None,
            offered: true,
            sigil: '@',
            typed: false,
            group: None,
            network: None,
            logo: None,
        },
        MentionChoice {
            token: "<@2>".into(),
            label: "Alan".into(),
            hint: None,
            picture: None,
            offered: true,
            sigil: '@',
            typed: false,
            group: None,
            network: None,
            logo: None,
        },
    ];
    let mut draft = caret("@A", 2);
    let press = |draft: &mut Draft, keystroke: &'static str, repeat: bool| {
        let tag = draft.key_tag(&key(keystroke), repeat, &choices, false)?;
        Some(draft.act(&tag, "c/editor", &choices))
    };
    press(&mut draft, "down", false).unwrap();
    assert_eq!(draft.highlight.picked(choices.len()), Some(1));
    let (edits, _) = press(&mut draft, "enter", false).unwrap();
    assert_eq!(
        edits
            .iter()
            .map(|edit| match edit {
                wire::WidgetCommand::Replace {
                    range, text, token, ..
                } => (range.range(), text.clone(), token.clone()),
                other => panic!("{other:?}"),
            })
            .collect::<Vec<_>>(),
        [
            (0..2, "@Alan".into(), Some("<@2>".into())),
            (2..2, " ".into(), None)
        ]
    );
    // the keys the menu owns go back to the engine once it is shut
    press(&mut draft, "escape", false).unwrap();
    assert!(draft.menu_dismissed && draft.query().is_none());
    assert!(press(&mut draft, "down", false).is_none());
    assert!(
        press(&mut draft, "enter", true).is_none(),
        "a held Enter sends nothing"
    );
    let (edits, outcome) = press(&mut draft, "enter", false).unwrap();
    assert!(matches!(outcome, Outcome::Action(tag) if tag == "send"));
    assert_eq!(edits.len(), 1, "one clear of the field");
    assert_eq!(draft.submitted.take().unwrap().body, "@A");
}

#[test]
fn enter_sends_and_the_host_clears_the_field() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<ComposerView>();
    assert!(clickable(cx.root(), "c/send").is_some(), "text to send");
    cx.simulate_field_key("c/editor", "enter");
    view.read(|view| {
        assert!(view.events.iter().any(|event| event == "outcome:send"));
        assert_eq!(view.draft.field.text(), "", "the host cleared the field");
        assert_eq!(host::revision(&view.draft.field), 1);
    });
    let field = wire::ElementIdWire::Name("c/editor".into());
    assert_eq!(replaces(&cx), [(field, 0, 0..5, String::new(), None)]);
    cx.simulate_click("c/send");
    view.read(|view| {
        let actions = view.events.iter().filter(|tag| *tag == "outcome:send");
        assert_eq!(actions.count(), 1);
    });
    let empty_edit = lowered(&Draft::default(), "edit-message", &[]);
    assert!(clickable(&empty_edit, "edit-message/send").is_none());
}

/// An `@` whose name no one in the roster has is text: Enter sends it as
/// it sends a draft with no `@`. `meet @ 5pm` holds an open query, and so
/// does `hi @Ada` before the roster arrives.
#[test]
fn enter_sends_when_no_name_matches_the_name_being_typed() {
    for (choices, typed) in [(roster(), "meet @ 5pm"), (Vec::new(), "hi @Ada")] {
        let mut cx = TestAppContext::new();
        let view = cx.open::<ComposerView>();
        cx.update(&view, |view, _, cx| {
            view.choices = choices;
            cx.notify();
        });
        cx.simulate_input("c/editor", typed);
        view.read(|view| assert!(view.draft.query().is_some(), "{typed:?} opens a query"));
        cx.simulate_field_key("c/editor", "enter");
        view.read(|view| {
            assert!(
                view.events.iter().any(|event| event == "outcome:send"),
                "{typed:?}: {:?}",
                view.events
            );
            assert_eq!(view.draft.submitted.as_ref().unwrap().body, typed);
            assert_eq!(view.draft.field.text(), "", "the host cleared {typed:?}");
        });
    }
}

/// A press on a mark focuses the field again and asks the host to wrap
/// the selection; the host's answer comes back as a change.
#[test]
fn a_mark_pressed_asks_the_host_for_the_edit_and_hands_the_keys_back() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<ComposerView>();
    view.read(|view| host::selects(&view.draft.field, 0..5));
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    cx.simulate_click("c/bold");
    view.read(|view| assert!(view.events.iter().any(|event| event == "action:bold")));
    // the press focused the mark; the keys go back to the editor, named
    // by its whole path
    let editor = cx.find("c/editor").and_then(wire::Node::identity).cloned();
    assert!(
        cx.host()
            .requests::<HostWidget>()
            .iter()
            .any(|command| matches!(
                command,
                wire::WidgetCommand::Focus { target }
                    if target.len() > 1 && target.last() == editor.as_ref()
            )),
        "{:?}",
        cx.host().requests::<HostWidget>()
    );
    assert_eq!(cx.focused().and_then(wire::Node::key), Some("c/editor"));
    let field = wire::ElementIdWire::Name("c/editor".into());
    assert_eq!(
        replaces(&cx),
        [
            (field.clone(), 0, 0..0, "**".into(), None),
            (field, 0, 5..5, "**".into(), None)
        ],
        "the selected `hello` is wrapped"
    );
    view.read(|view| {
        assert!(view.events.iter().any(|event| event == "changed"));
        assert_eq!(view.draft.field.text(), "**hello**");
    });
}

/// A view that draws its composer from a draft that is not in its state:
/// it keeps a draft only once something is typed, and until then lowers a
/// temporary one made in `render`. The mistake chat made for a room nobody
/// wrote in yet; no view may make it.
#[derive(Default, Serialize, Deserialize)]
struct LazyDraft {
    draft: Option<Draft>,
}

impl View for LazyDraft {
    const NAME: &'static str = "LazyDraft";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
    const SHORTCUTS: &'static [view::Shortcut] = crate::shortcuts::SHORTCUTS;
}

impl Render for LazyDraft {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = Draft::default();
        let draft = self.draft.as_ref().unwrap_or(&empty);
        view(
            draft,
            "c",
            "New message",
            "Message #general",
            Commit::Send,
            true,
            false,
            &[],
            &|_| None,
            nothing_beside(),
            cx,
            |view: &mut LazyDraft, event, window, cx| {
                let draft = view.draft.get_or_insert_default();
                draft.handle(event, "c", &[], window);
                cx.notify();
            },
        )
    }
}

/// A change is the host's word on the document the frame lowered, and no
/// other document takes it: the SDK keeps that, since a document the view
/// reset must not take a word on the one it left. So what is typed into a
/// field that is not in the view's state is lost. The binding lands the
/// change in the temporary draft the editor was drawn from, which went with
/// its frame; the draft the view makes in its listener is another document
/// and refuses it. The next frame shows that draft's document, empty, and
/// the host takes its text from it: to the writer the first thing typed is
/// gone. Every change from that frame on is the draft's. (The `"hi"` below
/// is the whole field typed again, not an `i` after the `h`.)
#[test]
fn what_is_typed_into_a_draft_made_in_render_is_lost() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<LazyDraft>();
    view.read(|view| assert!(view.draft.is_none()));
    cx.simulate_input("c/editor", "h");
    view.read(|view| {
        let draft = view.draft.as_ref().expect("the listener made the draft");
        assert_eq!(draft.field.text(), "", "a word on the temporary's document");
    });
    let wire::Node::Field { value, .. } = field_node(cx.root()) else {
        panic!("the editor")
    };
    assert_eq!(value, "", "and the host's text is the new draft's");
    cx.simulate_input("c/editor", "hi");
    view.read(|view| assert_eq!(view.draft.as_ref().unwrap().field.text(), "hi"));
    let wire::Node::Field { value, .. } = field_node(cx.root()) else {
        panic!("the editor")
    };
    assert_eq!(value, "hi");
}

// An agent that would not answer the writer says so beside its name, a
// warning badge the item's name carries too; a choice with no hint draws
// none, and the menu with its badge passes the audit.
#[test]
fn a_mention_choice_carries_its_hint() {
    let choices = vec![
        MentionChoice {
            token: "<@1>".into(),
            label: "Ada".into(),
            hint: None,
            picture: None,
            offered: true,
            sigil: '@',
            typed: false,
            group: None,
            network: None,
            logo: None,
        },
        MentionChoice {
            token: "<@2>".into(),
            label: "Scout".into(),
            hint: Some("Answers its manager only".into()),
            picture: None,
            offered: true,
            sigil: '@',
            typed: false,
            group: None,
            network: None,
            logo: None,
        },
    ];
    let root = drawn_with(&caret("@", 1), "c", &choices);
    let label = |key| match node(&root, key) {
        Some(wire::Node::Container(wire::ContainerNode {
            interactivity: Some(interactivity),
            ..
        })) => interactivity.aria.label.as_deref().map(str::to_owned),
        _ => None,
    };
    assert_eq!(
        label("c/mention/<@2>").as_deref(),
        Some("@Scout, Answers its manager only")
    );
    assert_eq!(label("c/mention/<@1>").as_deref(), Some("@Ada"));
    assert!(node(&root, "c/mention/<@2>/hint").is_some());
    assert!(clickable(&root, "c/mention/<@2>").is_some(), "still picked");
    assert!(node(&root, "c/mention/<@1>/hint").is_none());
}

fn assert_the_text_then_its_controls(row: &wire::Node) {
    let [column, controls] = row.children() else {
        panic!("two parts: {:?}", row.children().len());
    };
    let within: Vec<Option<&str>> = column.children().iter().map(wire::Node::key).collect();
    assert_eq!(within, [Some("c/text")], "no file, so the text alone");
    assert_eq!(controls.key(), Some("c/controls"));
}

#[test]
fn the_field_and_its_controls_are_one_row_with_send_last() {
    let (root, styles) = drawn_styled(&caret("hello", 5));
    let row = parent_of(&root, "c/controls").expect("the controls sit in a row");
    assert_the_text_then_its_controls(row);
    let style = &styles[row.style().expect("a styled row")];
    assert_eq!(style.flex_direction, None, "a row, not a column");
    let controls = node(&root, "c/controls").unwrap();
    let order: Vec<Option<&str>> = controls.children().iter().map(wire::Node::key).collect();
    assert_eq!(order, [Some("c/attach"), Some("c/send")]);
    assert!(node(&root, "c/armor").is_none(), "no lock");
}

#[test]
fn send_is_lit_only_while_the_draft_can_go_and_takes_a_press_either_way() {
    let ground = |body: &str| {
        let (root, styles) = drawn_styled(&caret(body, body.len()));
        assert!(clickable(&root, "c/send").is_some(), "{body:?}");
        let ground = &node(&root, "c/send").unwrap().children()[0];
        styles[ground.style().expect("a ground")].background.clone()
    };
    let lit = Some(Theme::default().primary.into());
    assert_eq!(ground("h"), lit);
    assert_ne!(ground(""), lit);
}

#[test]
fn a_reply_shares_to_the_channel_on_its_own_row_under_the_field() {
    let (root, _, _) = testing::lower(|cx| {
        view(
            &caret("hello", 5),
            "c",
            "Reply",
            "Reply in thread",
            Commit::Send,
            true,
            true,
            &[],
            &|_| None,
            nothing_beside(),
            cx,
            |_: &mut ComposerView, _, _, _| {},
        )
    });
    let controls = node(&root, "c/controls").expect("the controls are drawn");
    let order: Vec<Option<&str>> = controls.children().iter().map(wire::Node::key).collect();
    assert_eq!(order, [Some("c/attach"), Some("c/send")]);
    let field_row = parent_of(&root, "c/controls").expect("the field's row");
    assert_the_text_then_its_controls(field_row);
    let column = parent_of(&root, "c/to-channel").expect("the share row is drawn");
    let rows = column.children();
    let field_at = rows
        .iter()
        .position(|row| std::ptr::eq(row, field_row))
        .expect("the field's row and the share row are rows of one column");
    assert_eq!(rows[field_at + 1].key(), Some("c/to-channel"));
    assert!(format!("{root:?}").contains("Share to channel"));
}

#[test]
fn the_box_alone_insets_the_text_and_one_line_stands_as_tall_as_its_controls() {
    let (root, styles, _) = testing::lower(|cx| {
        view(
            &caret("hello", 5),
            "c",
            "Reply",
            "Reply in thread",
            Commit::Send,
            true,
            true,
            &[],
            &|_| None,
            nothing_beside(),
            cx,
            |_: &mut ComposerView, _, _, _| {},
        )
    });
    let style_of = |node: &wire::Node| styles[node.style().expect("a styled node")].clone();
    let the_box = style_of(keyed(&root, "c/box").expect("the composer's one box"));
    let edges = [
        the_box.padding.top,
        the_box.padding.right,
        the_box.padding.bottom,
        the_box.padding.left,
    ];
    assert!(
        edges
            .iter()
            .all(|edge| *edge == Some(design::space::SM.into())),
        "the box insets what it holds by SM on every side: {edges:?}"
    );
    let field = style_of(field_node(&root));
    assert_eq!(
        (field.padding.left, field.padding.right),
        (None, None),
        "the text takes no inset of its own beside the box's"
    );
    let share = style_of(keyed(&root, "c/to-channel").expect("the share row"));
    assert_eq!(
        (share.padding.left, share.padding.right),
        (None, None),
        "Share to channel lines up with the text"
    );
    let controls = style_of(keyed(&root, "c/controls").expect("the controls"));
    assert_eq!(controls.size.height, Some(design::size::CONTROL.into()));
    assert_eq!(
        field.min_size.height,
        Some(design::size::CONTROL.into()),
        "an empty field stands as tall as its controls"
    );
    assert_eq!(
        (field.padding.top, field.padding.bottom),
        (
            Some(design::space::XXS.into()),
            Some(design::space::XXS.into())
        )
    );
    assert_eq!(
        field.text.line_height,
        Some(rems(design::size::CONTROL.0 - design::space::XXS.0 * 2.).into()),
        "one line and its padding fill a control's height"
    );
}

fn parent_of<'a>(root: &'a wire::Node, key: &str) -> Option<&'a wire::Node> {
    if root.children().iter().any(|child| child.key() == Some(key)) {
        return Some(root);
    }
    root.children()
        .iter()
        .find_map(|child| parent_of(child, key))
}

fn keyed<'a>(node: &'a wire::Node, key: &str) -> Option<&'a wire::Node> {
    if node.key() == Some(key) {
        return Some(node);
    }
    node.children().iter().find_map(|child| keyed(child, key))
}

fn path_to<'a>(node: &'a wire::Node, key: &str) -> Option<Vec<&'a wire::Node>> {
    if node.key() == Some(key) {
        return Some(vec![node]);
    }
    node.children().iter().find_map(|child| {
        let mut path = path_to(child, key)?;
        path.insert(0, node);
        Some(path)
    })
}

#[test]
fn one_box_holds_field_and_controls_and_lights_while_focus_is_inside_it() {
    let mut accent = None;
    let (root, styles, _) = testing::lower(|cx| {
        accent = Some(cx.global::<Theme>().accent);
        let mut draft = caret("hello", 5);
        draft.box_focus = Some(cx.focus_handle());
        view(
            &draft,
            "c",
            "New message",
            "Message #general",
            Commit::Send,
            true,
            false,
            &[],
            &|_| None,
            nothing_beside(),
            cx,
            |_: &mut ComposerView, _, _, _| {},
        )
    });
    testing::assert_accessible(&root);
    let the_box = keyed(&root, "c/box").expect("the composer's one box");
    assert!(
        keyed(the_box, "c/controls").is_some(),
        "Attach and Send sit inside the box"
    );
    let path = path_to(the_box, "c/editor").expect("the field sits in the box");
    for inner in &path[1..path.len() - 1] {
        let wire::Node::Container(wire::ContainerNode { style, .. }) = inner else {
            continue;
        };
        let drawn = styles.get(*style).expect("a node's style is in the table");
        let edges = &drawn.border_widths;
        assert!(
            [&edges.top, &edges.right, &edges.bottom, &edges.left]
                .iter()
                .all(|edge| edge.is_none()),
            "no box inside the box: nothing between it and the field draws an edge"
        );
    }
    let wire::Node::Container(wire::ContainerNode {
        interactivity: Some(interactivity),
        ..
    }) = the_box
    else {
        panic!("the box is a container that hears focus")
    };
    assert!(
        interactivity.focus_handle.is_some(),
        "it tracks the draft's handle"
    );
    assert_eq!(
        interactivity.in_focus, None,
        "in_focus lights a node inside the focused one, never the box around it"
    );
    let lit = interactivity
        .focus_within
        .and_then(|style| styles.get(style))
        .expect("a look while focus is inside the box");
    assert_eq!(lit.border_color, accent, "its edge takes the accent");
    let marks: Vec<_> = lit
        .box_shadow
        .iter()
        .flatten()
        .map(|shadow| (shadow.spread_radius, shadow.inset))
        .collect();
    assert_eq!(
        marks,
        [(px(1.), true)],
        "a field's mark one pixel inside its edge, not a control's ring"
    );
    let wire::Node::Field { options, .. } = field_node(&root) else {
        panic!("the editor")
    };
    assert!(
        options.caret_only,
        "the host draws no ring of its own inside the box"
    );
}

fn stands(view: &Entity<ComposerView>) -> (String, usize) {
    view.read(|view| (view.draft.field.text(), view.draft.field.selection().start))
}

fn sent(view: &Entity<ComposerView>) -> usize {
    view.read(|view| {
        (view.events.iter())
            .filter(|event| *event == "outcome:send")
            .count()
    })
}

#[test]
fn enter_on_ticks_opens_a_block_goes_on_in_it_and_sends_only_once_it_is_left() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<ComposerView>();
    cx.simulate_input("c/editor", "```rust");
    cx.simulate_field_key("c/editor", "enter");
    assert_eq!(stands(&view), ("```rust\n\n```".into(), 8));
    cx.simulate_field_key("c/editor", "enter");
    assert_eq!(stands(&view), ("```rust\n\n\n```".into(), 9));
    cx.simulate_field_key("c/editor", "enter");
    assert_eq!(stands(&view), ("```rust\n\n```\n".into(), 13));
    assert_eq!(sent(&view), 0, "Enter in code breaks its line");
    cx.simulate_field_key("c/editor", "enter");
    assert_eq!(sent(&view), 1);

    let mut cx = TestAppContext::new();
    let view = cx.open::<ComposerView>();
    cx.simulate_input("c/editor", "```ls -la```");
    cx.simulate_field_key("c/editor", "enter");
    assert_eq!(sent(&view), 1, "one line of code is written whole");
}

#[test]
fn a_return_the_keyboard_made_opens_the_block_as_enter_does() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<ComposerView>();
    cx.simulate_input("c/editor", "```rust");
    cx.simulate_input("c/editor", "```rust\n");
    assert_eq!(stands(&view), ("```rust\n\n```".into(), 8));
    let field = wire::ElementIdWire::Name("c/editor".into());
    let asked = replaces(&cx);
    let asked: Vec<_> = (asked.into_iter())
        .map(|(target, _, range, text, token)| (target, range, text, token))
        .collect();
    assert_eq!(asked, [(field, 8..8, "\n```".into(), None)]);
}

#[test]
fn in_code_the_command_keys_enter_sends_and_the_keyboard_corrects_nothing() {
    let corrects = |draft: &Draft| {
        let root = lowered(draft, "c", &[]);
        let wire::Node::Field { options, .. } = field_node(&root) else {
            unreachable!()
        };
        options.text_input.autocorrect
    };
    let commands = wire::KeyClaim {
        command: true,
        ..bare(Named::Enter)
    };
    let code = caret("```\nls\n```", 6);
    assert!(claimed(&code).contains(&commands));
    let tag = code.key_tag(&key("cmd-enter"), false, &[], false);
    assert_eq!(tag.as_deref(), Some("send"));
    let held = code.key_tag(&key("enter"), true, &[], false);
    assert_eq!(held.as_deref(), Some("code-enter"));
    assert!(!corrects(&code) & !corrects(&caret("```rust", 7)));
    let words = caret("```\nls\n```\nwords", 12);
    assert!(!claimed(&words).contains(&commands));
    assert!(corrects(&words));
}

#[test]
fn a_name_is_offered_in_words_and_not_in_code() {
    assert!(caret("see @A", 6).query().is_some());
    for (code, at) in [("```\n@A\n```", 6), ("`@A`", 3), ("```ls\n#A", 8)] {
        assert_eq!(caret(code, at).query(), None, "{code:?}");
    }
}
