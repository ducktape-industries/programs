//! A view's tests: [`TestAppContext`] drives one view as the app does, over
//! a [`FakeHost`] that answers its requests by their shape, and holds every
//! frame to the host's rules: its sanitizer, the accessibility audit, a
//! repeating motion the host can play without the view's pane, the
//! per-frame request budget, and keys delivered only along the focus path.
//! [`Relay`] links two or more of them as one node's live tracks, so what
//! one view publishes the others hear.
//!
//! ```
//! # use serde::{Deserialize, Serialize};
//! # use view::prelude::*;
//! # use view::{View, testing::TestAppContext};
//! #[derive(Default, Serialize, Deserialize)]
//! struct Rows;
//! impl View for Rows {
//!     const NAME: &'static str = "Rows";
//! }
//! impl Render for Rows {
//!     fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
//!         uniform_list("rows", 100, |range, _, _| {
//!             range.map(|row| div().id(row).child(format!("row {row}"))).collect()
//!         })
//!     }
//! }
//! let mut cx = TestAppContext::new();
//! cx.open::<Rows>();
//! // the first frame holds a screenful: the rows that fill the pane the
//! // host opened the view in, and a margin past them
//! assert!(cx.texts().len() > 20);
//! // a scroll to rows the window does not hold moves the window to them
//! cx.simulate_range("rows", 80..90);
//! assert!(cx.texts().contains(&"row 89".to_owned()));
//! ```

use crate::wire::{Node, TooltipResponse};

pub(crate) fn shapes(node: &Node) -> usize {
    let within = node.children().iter().map(shapes);
    1 + within.sum::<usize>()
}

pub(crate) fn texts(root: Option<&Node>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(root) = root {
        collect_texts(root, &mut out);
    }
    out
}

fn collect_texts(node: &Node, out: &mut Vec<String>) {
    match node {
        Node::RichText { text, .. } => out.push(text.clone()),
        Node::Text(crate::wire::TextNode { content, .. }) => out.push(content.clone()),
        Node::Field {
            value: text,
            placeholder,
            ..
        } => out.push(if text.is_empty() {
            placeholder.clone()
        } else {
            text.clone()
        }),
        _ => node
            .children()
            .iter()
            .for_each(|child| collect_texts(child, out)),
    }
}

pub(crate) fn reading(root: &Node) -> Vec<String> {
    let mut out = Vec::new();
    collect_reading(root, &mut out);
    out
}

fn collect_reading(node: &Node, out: &mut Vec<String>) {
    let busy = node.interactivity().filter(|said| said.aria.busy);
    let said = busy.and_then(|said| said.aria.label.as_ref().or(said.aria.value.as_ref()));
    out.extend(said.map(|said| said.to_string()));
    let children = node.children().iter();
    children.for_each(|child| collect_reading(child, out));
}

pub(crate) fn left_in_english(root: &Node, given: &[&str]) -> Vec<String> {
    let mut said = texts(Some(root));
    collect_named(root, &mut said);
    said.retain(|words| {
        let own = (given.iter()).fold(words.clone(), |words, name| words.replace(name, " "));
        own.split(|letter: char| !letter.is_ascii_alphabetic())
            .any(|word| word.len() > 1)
    });
    said
}

fn collect_named(node: &Node, out: &mut Vec<String>) {
    match node {
        Node::Image { label, .. }
        | Node::Svg { label, .. }
        | Node::Overlay { label, .. }
        | Node::Sheet { label, .. } => out.extend(label.clone()),
        Node::Field { options, .. } => out.push(options.label.clone()),
        _ => {}
    }
    if let Some(own) = node.interactivity() {
        let aria = &own.aria;
        let named = [
            &aria.label,
            &aria.description,
            &aria.value,
            &aria.placeholder,
        ];
        out.extend(named.into_iter().flatten().map(ToString::to_string));
    }
    (node.children().iter()).for_each(|child| collect_named(child, out));
}

pub(crate) fn heard(root: &Node, styles: &crate::wire::Styles) -> Vec<String> {
    let mut out = Vec::new();
    collect_heard(root, styles, &mut out);
    out
}

fn collect_heard(node: &Node, styles: &crate::wire::Styles, out: &mut Vec<String>) {
    if is_unseen(&[node], styles) {
        return;
    }
    let live = (node.interactivity()).filter(|said| said.aria.live.is_some());
    let Some(said) = live else {
        return node
            .children()
            .iter()
            .for_each(|child| collect_heard(child, styles, out));
    };
    out.push(
        match said.aria.label.as_ref().or(said.aria.value.as_ref()) {
            Some(said) => said.to_string(),
            None => texts(Some(node)).join(" "),
        },
    );
}

pub fn lies_over_content(root: &Node, styles: &crate::wire::Styles, key: &str) -> bool {
    let chain = chain_to(root, key).unwrap_or_else(|| panic!("no node {key:?}"));
    let over = chain
        .iter()
        .rposition(|node| matches!(node, Node::Deferred { .. }));
    let style = |above: usize| {
        let node = over
            .and_then(|at| at.checked_sub(above))
            .map(|at| chain[at]);
        node.and_then(Node::style).map(|style| &styles[style])
    };
    let nothing = Some(gpui::px(0.).into());
    let takes_no_height =
        style(1).is_some_and(|room| room.size.height == Some(gpui::px(0.).into()));
    let gap = style(2).and_then(|content| content.gap.height);
    takes_no_height && (gap.is_none() || gap == nothing)
}

pub fn cut(root: &Node, styles: &crate::wire::Styles) -> Vec<String> {
    let mut out = Vec::new();
    collect_cut(root, styles, &mut out);
    out
}

fn collect_cut(node: &Node, styles: &crate::wire::Styles, out: &mut Vec<String>) {
    let cuts = node.style().is_some_and(|style| {
        let words = &styles[style].text;
        words.text_overflow.is_some() | words.line_clamp.is_some()
    });
    match cuts {
        true => collect_texts(node, out),
        false => (node.children().iter()).for_each(|child| collect_cut(child, styles, out)),
    }
}

pub(crate) fn assert_taken_whole(taken: Result<crate::wire::SanitizeReport, crate::wire::Refused>) {
    match taken {
        Err(refused) => panic!("the host refuses this frame: {refused}"),
        Ok(cut) if !cut.is_empty() => {
            panic!("the host would cut this frame, it is past a frame budget: {cut:?}")
        }
        Ok(_) => {}
    }
}

/// The patches of a frame put into `tree` as the host puts them in.
pub(crate) fn take_patches(
    tree: &mut Node,
    patches: Vec<crate::wire::Patch>,
    styles: &crate::wire::Styles,
) -> Result<crate::wire::SanitizeReport, crate::wire::Refused> {
    let held = crate::wire::Held::new(std::mem::replace(tree, Node::empty()));
    let (held, _, cuts) = held.apply(patches, styles)?;
    *tree = held.into_root();
    Ok(cuts)
}

pub(crate) fn assert_frame_accessible(root: Option<&Node>, tooltips: &[TooltipResponse]) {
    let tooltips = tooltips
        .iter()
        .filter_map(|response| response.content.as_deref());
    root.into_iter().chain(tooltips).for_each(assert_accessible);
    root.into_iter().for_each(assert_leads_somewhere);
}

/// Panics on a node carried by an address the app cannot open where the person lets it go.
fn assert_leads_somewhere(node: &Node) {
    let carried = node.interactivity().and_then(|own| own.resource.as_deref());
    let unread = carried.filter(|address| !fake_host::the_app_reads(address));
    assert_eq!(
        unread,
        None,
        "a resource the app cannot read, at {:?}",
        node.key()
    );
    node.children().iter().for_each(assert_leads_somewhere);
}

/// Lowers the one element `build` makes under a view's context, with no
/// host behind it: the tree, the table its nodes' styles are in, and the
/// presses [`design::dense`](crate::design::dense) marked in it (what
/// [`assert_fits`] takes beside the two).
pub fn lower<V, E: crate::IntoElement>(
    build: impl FnOnce(&mut crate::Context<V>) -> E,
) -> (
    Node,
    crate::wire::Styles,
    Vec<Vec<crate::wire::ElementIdWire>>,
) {
    let mut app = crate::App::for_driver();
    let entity = crate::Entity::reserve(&app);
    let mut window = app.window();
    let element = build(&mut crate::Context {
        app: &mut app,
        entity,
    });
    let mut lowering = crate::Lowering::new(&mut window, &mut app);
    let tree = lowering.lower(element);
    let mut dense = lowering.held().dense;
    dense.extend(app.inner.scopes.borrow().dense());
    let styles = app.styles();
    assert_taken_whole(crate::wire::sanitize_tree(&mut tree.clone(), &styles));
    (tree, styles, dense)
}

/// Panics listing each node assistive technology cannot name, place or
/// reach, by its key path and fault.
pub fn assert_accessible(tree: &Node) {
    let faults = crate::wire::audit(tree);
    assert!(
        faults.is_empty(),
        "{} accessibility fault(s):\n{}",
        faults.len(),
        faults
            .iter()
            .map(|fault| format!("  {:?} at {}", fault.kind, fault.path.join(" > ")))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

pub(crate) fn chain<'a>(
    root: &'a Node,
    matches: &mut dyn FnMut(&[&'a Node]) -> bool,
) -> Option<Vec<&'a Node>> {
    fn walk<'a>(
        node: &'a Node,
        chain: &mut Vec<&'a Node>,
        matches: &mut dyn FnMut(&[&'a Node]) -> bool,
    ) -> bool {
        chain.push(node);
        if matches(chain)
            || node
                .children()
                .iter()
                .any(|child| walk(child, chain, matches))
        {
            return true;
        }
        chain.pop();
        false
    }
    let mut out = Vec::new();
    walk(root, &mut out, matches).then_some(out)
}

pub(crate) fn chain_to<'a>(root: &'a Node, key: &str) -> Option<Vec<&'a Node>> {
    chain(root, &mut |chain| chain.last().unwrap().key() == Some(key))
}

/// The chain to the first node filed under `path` that `is_it` takes, by going down only where the path
/// leads: every tick asks for some, and a tree may hold a thousand rows.
pub(crate) fn chain_at<'a>(
    root: &'a Node,
    path: &[crate::wire::ElementIdWire],
    is_it: fn(&Node) -> bool,
) -> Option<Vec<&'a Node>> {
    fn walk<'a>(
        node: &'a Node,
        row: Option<usize>,
        path: &[crate::wire::ElementIdWire],
        is_it: fn(&Node) -> bool,
        chain: &mut Vec<&'a Node>,
    ) -> bool {
        let rest = match crate::wire::identity::segment(node.identity().cloned(), row) {
            Some(own) => match path.split_first() {
                Some((next, rest)) if *next == own => rest,
                _ => return false,
            },
            None => path,
        };
        chain.push(node);
        let mut children = node.children().iter().enumerate();
        let is_found = (rest.is_empty() && is_it(node))
            || children.any(|(at, child)| {
                let row = crate::wire::identity::row(node, at);
                walk(child, row, rest, is_it, chain)
            });
        if !is_found {
            chain.pop();
        }
        is_found
    }
    let mut out = Vec::new();
    walk(root, None, path, is_it, &mut out).then_some(out)
}

pub(crate) fn authored_path(chain: &[&Node]) -> Vec<crate::wire::ElementIdWire> {
    let row = |at: usize| {
        let parent = chain[at.checked_sub(1)?];
        let index = parent
            .children()
            .iter()
            .position(|child| std::ptr::eq(child, chain[at]))?;
        crate::wire::identity::row(parent, index)
    };
    let segment = |at: usize| {
        let own = chain[at].identity().cloned();
        let row = own.is_none().then(|| row(at)).flatten();
        crate::wire::identity::segment(own, row)
    };
    (0..chain.len()).filter_map(segment).collect()
}

pub(crate) fn is_unseen(chain: &[&Node], styles: &crate::wire::Styles) -> bool {
    let hidden = Some(gpui::Visibility::Hidden);
    let mut drawn = chain.iter().filter_map(|node| styles.get(node.style()?));
    drawn.any(|style| style.visibility == hidden)
}

const BUNDLED_ICONS: &str = include_str!("testing/icons.txt");

fn unbundled_here(node: &Node) -> Option<&str> {
    let Node::Svg {
        source: crate::wire::SvgSource::Asset(path),
        ..
    } = node
    else {
        return None;
    };
    (!bundled(path)).then_some(path.as_str())
}

pub(crate) fn bundled(path: &str) -> bool {
    path.strip_prefix("icons/")
        .and_then(|name| name.strip_suffix(".svg"))
        .is_some_and(|name| BUNDLED_ICONS.lines().any(|icon| icon == name))
}

pub(crate) fn unbundled_icon(root: &Node) -> Option<&str> {
    unbundled_here(root).or_else(|| root.children().iter().find_map(unbundled_icon))
}

pub(crate) fn pieces(root: &Node) -> Vec<(Vec<crate::wire::ElementIdWire>, &Node)> {
    fn walk<'a>(
        chain: &mut Vec<&'a Node>,
        out: &mut Vec<(Vec<crate::wire::ElementIdWire>, &'a Node)>,
    ) {
        let node = *chain.last().unwrap();
        if matches!(
            node,
            Node::Camera { .. }
                | Node::Microphone { .. }
                | Node::Remote { .. }
                | Node::Screen { .. }
                | Node::Video { .. }
                | Node::Sound { .. }
                | Node::Image { plays: Some(_), .. }
        ) {
            out.push((authored_path(chain), node));
        }
        for child in node.children() {
            chain.push(child);
            walk(chain, out);
            chain.pop();
        }
    }
    let mut out = Vec::new();
    walk(&mut vec![root], &mut out);
    out
}

pub(crate) fn button<'a>(root: &'a Node, name: &str) -> Option<Vec<&'a Node>> {
    chain(root, &mut |chain| match chain.last().unwrap() {
        node @ (Node::Container(crate::wire::ContainerNode {
            interactivity: Some(interactivity),
            ..
        })
        | Node::ResizeHandle {
            interactivity: Some(interactivity),
            ..
        }) if interactivity.on_click.is_some() => {
            let mut labels = Vec::new();
            collect_texts(node, &mut labels);
            node.key() == Some(name)
                || interactivity.aria.label.as_deref() == Some(name)
                || labels.iter().any(|label| label == name)
        }
        _ => false,
    })
}

pub(crate) fn input<'a>(root: &'a Node, name: &str) -> Option<Vec<&'a Node>> {
    chain(root, &mut |chain| match chain.last().unwrap() {
        Node::Field {
            id, placeholder, ..
        } => id.name() == Some(name) || placeholder == name,
        _ => false,
    })
}

pub(crate) fn keys(root: Option<&Node>) -> Vec<String> {
    fn collect(node: &Node, out: &mut Vec<String>) {
        if let Some(key) = node.key() {
            out.push(key.to_string());
        }
        node.children().iter().for_each(|child| collect(child, out));
    }
    let mut out = Vec::new();
    if let Some(root) = root {
        collect(root, &mut out);
    }
    out
}

/// The phone widths a view is swept at (`(width, height)` in logical px):
/// the narrowest, the common and the widest phone.
pub const PHONES: [(f32, f32); 3] = [(360., 780.), (390., 844.), (430., 932.)];

/// The width sweep (SPEC §8.1d-1): the open view is told the device is
/// touch-first, laid out at each of [`PHONES`], and `drive` runs there (the
/// states the view's §10 row lists), with every frame held to
/// [`assert_accessible`] and [`assert_fits`] at that width under the touch
/// ladder; then a resize 390 -> 360 -> 390 must give the 390 layout again
/// (no sticky size state). A view's `tests/sweep.rs` is one call.
pub fn sweep(cx: &mut TestAppContext, mut drive: impl FnMut(&mut TestAppContext)) {
    let ladder = crate::design::ladder(true);
    cx.simulate_touch(true);
    for (width, height) in PHONES {
        cx.fits = Some((width, ladder));
        cx.simulate_resize(width, height);
        drive(cx);
    }
    let (narrow, common) = (PHONES[0], PHONES[1]);
    cx.fits = Some((common.0, ladder));
    cx.simulate_resize(common.0, common.1);
    let before = cx.root().clone();
    cx.fits = Some((narrow.0, ladder));
    cx.simulate_resize(narrow.0, narrow.1);
    cx.fits = Some((common.0, ladder));
    cx.simulate_resize(common.0, common.1);
    assert_eq!(
        cx.root(),
        &before,
        "a resize {} -> {} -> {} did not give the {} layout again: size state is sticky",
        common.0,
        narrow.0,
        common.0,
        common.0
    );
    cx.fits = None;
}

enum Press {
    Declared(f32),
    Reaches(f32),
    Undeclared,
    ReachesPastAnUndeclaredParent,
}

/// Panics listing each node that does not fit a body `width` wide under
/// `ladder`: a fixed or minimum width past `width`; a pressable node (a
/// click route, a field) whose height is under `ladder.hit`, or that is
/// invisible. Its height is its own declared one, else the nearest row
/// above it that declares one; for a node pinned absolute to its parent's
/// top and bottom, that row's less the two insets. A node that reaches
/// past its parent (negative insets, `design::hit`) is measured off its
/// parent alone, which must declare its height: the reach is sized to
/// that parent, so a taller row further up says nothing about the box.
/// An absolute box is placed inside its parent's border, so it is the
/// parent's height less the border, and the reach.
/// Also a many-line field with an `on_submit` (the software Return is a
/// newline); the root's `on_back` not exactly when there is somewhere to
/// go back to (a sheet open, or a Back control drawn: a node named "Back",
/// as `design::page` names it for [`Nav::Back`](crate::design::Nav::Back)).
/// A long press has no wire signal of its own, so its custom-action twin
/// (rule 5) is the review's.
///
/// It reads declared sizes only: the harness has no layout engine, so a
/// width or height left to layout is not judged here (the qa phone-layout
/// goldens are). So it trusts a press box under 44 when the box takes its
/// height from a declared row above it that is 44 or more:
/// - a `design::hit` told its parent is 44 or more each way, so it
///   reaches nowhere;
/// - a box pinned by insets that add up to zero (`top(-12)`,
///   `bottom(12)`);
/// - a box pinned by one inset only;
/// - a press with no declared height of its own.
///
/// And it refuses a `design::hit` whose parent's height is left to
/// layout (`h_full`, `size_full`) even where the box fits.
///
/// A press filed under one of the paths in `dense` (the presses
/// [`design::dense`](crate::design::dense) marked as `tree` lowered) may be
/// under a finger's height: a dense list keeps its row's own press box, as
/// the Expo app's does. A press inside it is held to the height as any.
pub fn drawn_px(length: Option<gpui::Length>) -> Option<f32> {
    let root = gpui::px(crate::design::ROOT as f32);
    match length {
        Some(gpui::Length::Definite(gpui::DefiniteLength::Absolute(length))) => {
            Some((f32::from(length.to_pixels(root)) * 100.).round() / 100.)
        }
        _ => None,
    }
}

pub fn assert_fits(
    tree: &Node,
    styles: &crate::wire::Styles,
    dense: &[Vec<crate::wire::ElementIdWire>],
    width: f32,
    ladder: &crate::design::Ladder,
) {
    let mut faults = Vec::new();
    let mut sheet_open = false;
    let mut back_drawn = false;
    let root = gpui::px(crate::design::ROOT as f32);
    let hit = f32::from(ladder.hit.to_pixels(root));
    let px_of = |length: &Option<gpui::Length>| match length {
        Some(gpui::Length::Definite(gpui::DefiniteLength::Absolute(length))) => {
            Some(f32::from(length.to_pixels(root)))
        }
        _ => None,
    };
    let declared = |id: Option<crate::wire::StyleId>| id.and_then(|id| styles.get(id));
    let height_of = |node: &Node| {
        let style = declared(node.style())?;
        px_of(&style.size.height).or_else(|| px_of(&style.min_size.height))
    };
    let border_of = |node: &Node| {
        let edge = |width: Option<gpui::AbsoluteLength>| {
            width.map_or(0., |width| f32::from(width.to_pixels(root)))
        };
        declared(node.style()).map_or(0., |style| {
            edge(style.border_widths.top) + edge(style.border_widths.bottom)
        })
    };
    let pinned = |node: &Node| {
        let style = declared(node.style())?;
        if style.position != Some(gpui::Position::Absolute) {
            return None;
        }
        Some(px_of(&style.inset.top)? + px_of(&style.inset.bottom)?)
    };
    let press_height = |chain: &[&Node]| {
        let node = *chain.last().expect("a chain ends at its node");
        if let Some(own) = height_of(node) {
            return Press::Declared(own);
        }
        let reach = pinned(node).filter(|insets| *insets < 0.).map(f32::abs);
        if let Some(reach) = reach {
            let parent = chain.iter().rev().nth(1).copied();
            let inside = parent.and_then(|parent| Some(height_of(parent)? - border_of(parent)));
            return inside.map_or(Press::ReachesPastAnUndeclaredParent, |inside| {
                Press::Reaches(inside + reach)
            });
        }
        let height = chain
            .iter()
            .rev()
            .skip(1)
            .find_map(|node| height_of(node))
            .map(|above| above - pinned(node).unwrap_or(0.));
        height.map_or(Press::Undeclared, Press::Declared)
    };
    chain(tree, &mut |chain| {
        let node = *chain.last().unwrap();
        let path = || {
            chain
                .iter()
                .filter_map(|node| node.key().map(str::to_owned))
                .collect::<Vec<_>>()
                .join(" > ")
        };
        if let Some(style) = declared(node.style()) {
            for (what, length) in [
                ("width", &style.size.width),
                ("min width", &style.min_size.width),
            ] {
                if let Some(px) = px_of(length)
                    && px > width
                {
                    faults.push(format!("{what} {px} past the body's {width} at {}", path()));
                }
            }
        }
        let pressable = matches!(node, Node::Field { .. })
            || node.interactivity().is_some_and(|i| i.on_click.is_some());
        if pressable {
            let invisible = declared(node.style())
                .is_some_and(|style| style.visibility == Some(gpui::Visibility::Hidden));
            if invisible {
                faults.push(format!("a pressable node is invisible at {}", path()));
            }
            let marked = dense.contains(&authored_path(chain));
            match press_height(chain) {
                _ if marked => {}
                Press::Declared(height) | Press::Reaches(height) if height >= hit => {}
                Press::Reaches(height) => faults.push(format!(
                    "a press box reaching past its parent comes to {height} (the parent inside its border, and the reach), under {hit}, at {}: tell `design::hit` the parent's true size and border (`edge`)",
                    path()
                )),
                Press::ReachesPastAnUndeclaredParent => faults.push(format!(
                    "a press box reaches past a parent that declares no height at {}: declare the parent's height (`.h(..)` or `.min_h(..)`); one left to layout (`h_full`, `size_full`) is not read",
                    path()
                )),
                Press::Declared(_) | Press::Undeclared => faults.push(format!(
                    "a pressable node declares no height of at least {hit} (itself or the nearest row above it that declares one) at {}",
                    path()
                )),
            }
        }
        if let Node::Field {
            multiline: true,
            on_submit: Some(_),
            ..
        } = node
        {
            faults.push(format!("a many-line field submits on Return at {}", path()));
        }
        sheet_open |= matches!(node, Node::Sheet { .. });
        back_drawn |= node
            .interactivity()
            .is_some_and(|i| i.aria.label.as_deref() == Some(&*crate::design::BACK));
        false
    });
    let somewhere_back = sheet_open || back_drawn;
    let on_back = tree.interactivity().and_then(|i| i.on_back).is_some();
    if somewhere_back && !on_back {
        faults.push(match sheet_open {
            true => "a sheet is open and the root has no on_back".into(),
            false => "a Back control is drawn and the root has no on_back".into(),
        });
    }
    if on_back && !somewhere_back {
        faults.push("the root has on_back with no sheet open and no Back control drawn: the phone's Back would pop nothing".into());
    }
    assert!(
        faults.is_empty(),
        "{} node(s) do not fit {width} px under touch:\n{}",
        faults.len(),
        faults
            .iter()
            .map(|fault| format!("  {fault}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

mod alike;
mod answers;
mod beside;
mod called;
mod context;
mod fake_host;
mod felt;
mod focus;
#[cfg(feature = "laid")]
pub mod laid;
mod motion;
mod notifier;
mod relay;
#[cfg(feature = "scenario")]
mod replay;
mod screens;
mod seen;
mod sensed;
mod wheel;
pub(crate) use alike::assert_rows_alike;
pub use answers::TestAnswers;
pub(crate) use beside::assert_widths_stand_in_rows;
pub(crate) use called::assert_controls_show_their_names;
pub use context::{TestAppContext, TickReport, VIEWPORT};
pub use screens::{Screen, export_screens, screens};
pub(crate) use seen::assert_words_seen;
pub(crate) use sensed::assert_sensors_have_a_height;
pub(crate) use wheel::assert_boxes_leave_the_wheel;

/// What a test host answers an `op.submit` it took: [`Submitted::Applied`]
/// with `output`, under a frame identity no test reads.
pub fn applied(output: Vec<u8>) -> crate::methods::Submitted {
    crate::methods::Submitted::Applied {
        frame: [0; 32],
        until: 0,
        output,
    }
}
/// An op's answer where its program refused it, as a host says it. [`FakeHost::refuse`] is a host that
/// never sent it.
pub fn refused(code: &str, message: &str) -> crate::methods::Submitted {
    crate::methods::Submitted::Refused {
        frame: [0; 32],
        until: 0,
        refusal: crate::host::Error::new(code, message),
    }
}
/// What the network says of the views listed with no program behind them, where none is.
pub fn no_view_alone() -> programs_contract::Reply {
    programs_contract::Reply::ListedViews(programs_contract::PageRows {
        items: Vec::new(),
        next: None,
    })
}
/// The manifest section of a view of this name that offers these screens, each a route and its name.
pub fn manifest_naming(name: &str, screens: &[(&str, &str)]) -> Vec<u8> {
    let screens = screens.iter();
    let screens = screens.map(|(route, called)| format!("{route} icons/clock.svg {called},"));
    let screens: String = screens.collect();
    let lines = crate::wire::manifest::LINES.map(|line| match line {
        "ducktape.view.manifest" => line,
        "name" => name,
        "min_width" | "wire_id" => "1",
        "places" => screens.as_str(),
        _ => "",
    });
    lines.join("\n").into_bytes()
}
pub use fake_host::WeakHost;
pub use fake_host::{FakeHost, Standings, StreamSender};
pub(crate) use felt::assert_rows_tick;
pub use motion::assert_repeats_paint;
pub(crate) use motion::{
    EasedLengths, Played, assert_frame_repeats_paint, assert_lengths_ease, eased_lengths,
};
pub use notifier::TestNotifier;
pub use relay::Relay;
#[cfg(feature = "scenario")]
pub use replay::Replay;

#[cfg(test)]
pub(crate) struct Probe;
#[cfg(test)]
impl crate::methods::Program for Probe {
    const NAME: &'static str = "probe";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
        unreachable!()
    }

    fn query(_: &program::QueryCtx, _: Self::Query) -> Result<Self::Reply, program::Error> {
        unreachable!()
    }
}
