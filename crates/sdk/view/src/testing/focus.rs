//! Where the keyboard is, by the host's rules, and where a test, a press, the view
//! (`Window::focus`), Tab, a dialog or a node that goes moves it. The README's "Testing" says
//! those rules, and `render/heirs.rs` of the app's host has them.

use super::{authored_path, chain, chain_at, is_unseen};
use crate::Role;
use crate::wire::{ElementIdWire, Event, Node, Styles, WidgetCommand};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Focus {
    Path(Vec<ElementIdWire>),
    Handle(u64),
    Dialog(Vec<ElementIdWire>),
}

impl Focus {
    pub(super) fn chain<'a>(&self, root: &'a Node) -> Option<Vec<&'a Node>> {
        match self {
            Self::Path(path) => chain_at(root, path, |node| node.identity().is_some()),
            Self::Handle(handle) => chain(root, &mut |chain| {
                let own = chain.last().unwrap().interactivity();
                own.is_some_and(|own| own.focus_handle == Some(*handle))
            }),
            Self::Dialog(path) => chain_at(root, path, |node| modal_layer(&[node])),
        }
    }

    pub(super) fn is_field(&self, root: &Node) -> bool {
        let chain = self.chain(root);
        chain.is_some_and(|chain| matches!(chain.last(), Some(Node::Field { .. })))
    }

    fn within(self, root: &Node) -> Option<Self> {
        self.chain(root).is_some().then_some(self)
    }

    pub(super) fn at(chain: &[&Node]) -> Self {
        let node = chain.last().expect("a node");
        match node.interactivity().and_then(|i| i.focus_handle) {
            Some(handle) => Self::Handle(handle),
            None => Self::Path(authored_path(chain)),
        }
    }

    pub(super) fn moved_by(
        command: &WidgetCommand,
        root: &Node,
        styles: &Styles,
        focus: Option<&Self>,
    ) -> Option<Self> {
        match command {
            WidgetCommand::Focus { target } => {
                let focus = Self::Path(target.clone());
                let Some(chain) = focus.chain(root) else {
                    let mut named = Vec::new();
                    super::chain(root, &mut |chain| {
                        let ends = authored_path(chain).ends_with(target);
                        if chain.last().unwrap().identity().is_some() && ends {
                            named.push(authored_path(chain));
                        }
                        false
                    });
                    panic!(
                        "the host refuses to focus {target:?}: no node has that path ({} end \
                         with it: {named:?}; `Window::focus_path` names one)",
                        named.len()
                    )
                };
                assert!(
                    matches!(
                        chain.last().unwrap(),
                        Node::Container(_) | Node::Field { .. }
                    ),
                    "the host refuses to focus {target:?}: it focuses a container or a field"
                );
                Some(focus)
            }
            WidgetCommand::FocusHandle { handle } => {
                let focus = Self::Handle(*handle);
                focus.chain(root).is_some().then_some(focus)
            }
            WidgetCommand::FocusNext => tab(root, styles, focus, true),
            WidgetCommand::FocusPrevious => tab(root, styles, focus, false),
            _ => None,
        }
    }
}

pub(super) fn holds_focus(node: &Node) -> bool {
    match node {
        Node::Field { .. } => true,
        _ => node.interactivity().is_some_and(|interactivity| {
            interactivity.focusable || interactivity.focus_handle.is_some()
        }),
    }
}

fn tab_stop(chain: &[&Node], styles: &Styles) -> bool {
    let node = chain.last().unwrap();
    let stops = match node {
        Node::Field { .. } => true,
        _ => node.interactivity().is_some_and(|interactivity| {
            interactivity
                .tab_stop
                .unwrap_or(interactivity.tab_index.is_some())
                && holds_focus(node)
        }),
    };
    let is_passed = || walked_rows(chain).any(|(_, row)| !claims(chain[row]));
    stops && !is_unseen(chain, styles) && !is_passed()
}

fn walked_rows<'a>(chain: &'a [&Node]) -> impl DoubleEndedIterator<Item = (usize, usize)> + 'a {
    let role = |at: usize| chain[at].interactivity().and_then(|it| it.role);
    let holds_rows = move |at: usize| {
        let rows = [Role::Grid, Role::Table, Role::ListBox, Role::Tree];
        role(at).is_some_and(|role| rows.contains(&role))
    };
    let is_a_row = move |at: usize| {
        let rows = [Role::Row, Role::ListBoxOption, Role::TreeItem];
        role(at).is_some_and(|role| rows.contains(&role)) && !holds_focus(chain[at])
    };
    let lists = (0..chain.len()).filter(move |at| holds_rows(*at));
    lists.filter_map(move |list| {
        let next = |at: usize| (at + 1..chain.len()).find(|at| is_a_row(*at) || holds_rows(*at));
        let row = next(list).filter(|row| is_a_row(*row))?;
        holds_focus(chain[list]).then_some((list, row))
    })
}

fn claims(node: &Node) -> bool {
    let itself = node.interactivity();
    itself.is_some_and(|it| it.aria.active_descendant) || node.children().iter().any(claims)
}

pub(super) fn tab(
    root: &Node,
    styles: &Styles,
    focus: Option<&Focus>,
    forward: bool,
) -> Option<Focus> {
    let trap = trap(root, focus);
    let mut stops = order(root, styles);
    stops.retain(|stop| trap.is_none() || stop.dialogs.contains(trap.as_ref().unwrap()));
    let at = focus.and_then(|focus| stops.iter().position(|stop| stop.at == *focus));
    let (behind, ahead) = match at {
        Some(at) => (&stops[..at], &stops[at + 1..]),
        None => (&stops[..], &[][..]),
    };
    let next = match forward {
        true => ahead.iter().chain(behind).find(|stop| stop.takes_tab),
        false => (behind.iter().rev())
            .chain(ahead.iter().rev())
            .find(|stop| stop.takes_tab),
    };
    let next = next.map(|stop| stop.at.clone());
    next.or_else(|| focus.cloned())
}

/// A node that can hold the keys, or held them and is drawn on at its place without being focusable
/// (a button under way): whether Tab stops at it and the dialogs it stands in, the outermost first.
#[derive(Clone, Debug)]
pub(super) struct Stand {
    at: Focus,
    takes_tab: bool,
    dialogs: Vec<Vec<ElementIdWire>>,
    list: Option<Focus>,
}

pub(super) fn order(root: &Node, styles: &Styles) -> Vec<Stand> {
    let dialogs = open_dialogs(root);
    let mut out = Vec::new();
    chain(root, &mut |chain| {
        let node = chain.last().unwrap();
        let takes_the_keys = node.identity().is_some() || holds_focus(node);
        if takes_the_keys {
            let holds = |dialog: &&Vec<ElementIdWire>| in_modal_layer(chain, dialog);
            out.push(Stand {
                at: Focus::at(chain),
                takes_tab: tab_stop(chain, styles),
                dialogs: dialogs.iter().filter(holds).cloned().collect(),
                list: walked_rows(chain)
                    .next_back()
                    .map(|(list, _)| Focus::at(&chain[..=list])),
            });
        }
        false
    });
    out
}

fn parts_panes(chain: &[&Node]) -> bool {
    let itself = chain.last().and_then(|node| node.interactivity());
    itself.is_some_and(|itself| itself.role == Some(Role::Splitter))
}

pub(super) fn left_to(
    stood: &[Stand],
    lost: &Focus,
    root: &Node,
    styles: &Styles,
) -> Option<Focus> {
    let at = stood.iter().position(|stand| stand.at == *lost)?;
    let dialog = stood[at].dialogs.last();
    let takes_them = |chain: Vec<&Node>| tab_stop(&chain, styles) && !parts_panes(&chain);
    let stands = |stand: &&Stand| {
        let heir = stand.at.chain(root).is_some_and(takes_them);
        stand.dialogs.last() == dialog && heir
    };
    let next = stood[at + 1..]
        .iter()
        .find(stands)
        .or_else(|| stood[..at].iter().rev().find(stands));
    let dialog = || Focus::Dialog(dialog?.clone()).within(root);
    let list = stood[at].list.clone().and_then(|list| list.within(root));
    list.or_else(|| next.map(|stand| stand.at.clone()))
        .or_else(dialog)
}

pub(super) fn trap(root: &Node, focus: Option<&Focus>) -> Option<Vec<ElementIdWire>> {
    let held = focus?.chain(root)?;
    open_dialogs(root)
        .into_iter()
        .rev()
        .find(|dialog| in_modal_layer(&held, dialog))
}

fn in_modal_layer(chain: &[&Node], dialog: &[ElementIdWire]) -> bool {
    (0..chain.len()).any(|at| modal_layer(&chain[at..]) && authored_path(&chain[..=at]) == dialog)
}

pub(super) fn modal_layer(chain: &[&Node]) -> bool {
    let layer = match chain.first() {
        Some(Node::Overlay { children, .. }) => children.get(1),
        Some(Node::Sheet { child, .. }) => Some(&**child),
        _ => None,
    };
    layer.is_some_and(|layer| {
        chain
            .get(1)
            .is_none_or(|inside| std::ptr::eq(layer, *inside))
    })
}

pub(super) fn pressed(chain: &[&Node]) -> Option<Focus> {
    (1..=chain.len())
        .rev()
        .find(|end| holds_focus(chain[end - 1]))
        .map(|end| Focus::at(&chain[..end]))
}

pub(super) fn open_dialogs(root: &Node) -> Vec<Vec<ElementIdWire>> {
    let mut out = Vec::new();
    chain(root, &mut |chain| {
        match chain.last().unwrap() {
            Node::Overlay {
                label: Some(_),
                children,
                ..
            } if children.len() == 2 => out.push(authored_path(chain)),
            Node::Sheet { label: Some(_), .. } => out.push(authored_path(chain)),
            _ => {}
        }
        false
    });
    out
}

pub(super) fn entered(
    root: &Node,
    styles: &Styles,
    dialog: &[ElementIdWire],
    focus: Option<&Focus>,
    touch: bool,
) -> Option<Focus> {
    let inside = |chain: &[&Node]| in_modal_layer(chain, dialog);
    if focus
        .and_then(|focus| focus.chain(root))
        .is_some_and(|chain| inside(&chain))
    {
        return None;
    }
    let stop = chain(root, &mut |chain| {
        !touch && inside(chain) && tab_stop(chain, styles)
    });
    Some(stop.map_or_else(|| Focus::Dialog(dialog.to_vec()), |chain| Focus::at(&chain)))
}

pub(super) fn within(root: &Node, focus: Option<&Focus>) -> Vec<Vec<ElementIdWire>> {
    let Some(held) = focus.and_then(|focus| focus.chain(root)) else {
        return Vec::new();
    };
    let ends = (1..=held.len()).filter(|end| hears(held[end - 1]).is_some());
    ends.map(|end| authored_path(&held[..end])).collect()
}

pub(super) fn told(
    root: &Node,
    was: &[Vec<ElementIdWire>],
    now: &[Vec<ElementIdWire>],
) -> Vec<Event> {
    let mut told = Vec::new();
    if was == now {
        return told;
    }
    chain(root, &mut |chain| {
        if let Some(handler) = hears(chain.last().unwrap()) {
            let path = authored_path(chain);
            let within = now.contains(&path);
            if within != was.contains(&path) {
                told.push(Event::FocusWithin { handler, within });
            }
        }
        false
    });
    told
}

fn hears(node: &Node) -> Option<u32> {
    node.interactivity()?.on_focus_within
}
