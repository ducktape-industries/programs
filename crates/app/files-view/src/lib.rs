//! Files: duckfs (the `files` program) as a file browser: folders, files, the snapshot history,
//! and the writes a path's guard lets the reader make (`policies.rs`). State `state.rs`,
//! reads `queries.rs`/`load.rs`/`watch.rs`, writes `write.rs`, words `words.rs`, pages `ui/`.

#[macro_use(say)]
extern crate view as _;

mod actions;
mod again;
mod aloud;
mod card;
mod code;
mod finding;
mod found;
mod keys;
mod labels;
mod lists;
mod load;
mod menu;
mod out;
mod picture;
mod policies;
mod queries;
mod save;
mod schemas;
mod sealed;
mod sealing;
mod searching;
mod sharing;
mod standing;
mod state;
mod ui;
mod upload;
mod video;
mod watch;
mod words;
mod write;
mod zips;

pub use state::Files;

use view::design::Ladder;
use view::prelude::*;

pub(crate) type Cx<'a, 'b> = &'a mut Context<'b, Files>;

#[derive(Clone, Copy)]
pub(crate) struct Kit {
    pub(crate) theme: Theme,
    pub(crate) ladder: Ladder,
}

impl View for Files {
    const NAME: &'static str = "Files";
    const ORDER: Option<u32> = Some(5);
    const DESCRIPTION: &'static str =
        "The network's files: your home, what is shared, and every snapshot.";
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/folder.svg";
    const TINT: Tint = Tint::Amber;
    const SHORTCUTS: &'static [view::Shortcut] = keys::SHORTCUTS;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Store,
        Capability::Blob,
        Capability::Key,
        Capability::File,
        Capability::Link,
        Capability::Clipboard,
        Capability::Artifact,
        Capability::Lane,
        Capability::Sound,
        Capability::Text,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.fences = fence_view::Fences::new(cx);
        self.follow_accounts(cx);
        self.watch(cx);
        self.hear_what_frames_it(cx);
        cx.follow_running(self, actions::PAGES, |view| &mut view.edits_in, |_, _| {});
        self.learn_hosted(cx);
        self.read_all(cx);
        cx.observe_self(Self::settle).detach();
    }
}

impl Files {
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_field();
        self.settle_keys(window);
        self.settle_policy(cx);
        self.settle_showing(cx);
        self.settle_labels(cx);
        self.settle_card(cx);
    }
}

impl Render for Files {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let k = &Kit {
            theme: *cx.global::<Theme>(),
            ladder: window.ladder(),
        };
        if let Some(card) = self.in_its_card(cx, k) {
            return card;
        }
        match k.ladder.touch {
            true => ui::phone::render(self, cx, k),
            false => ui::render(self, cx, k),
        }
    }
}

pub use lists::FilesLists;
view::export_notifier!(FilesLists);

export_view!(Files);

#[cfg(test)]
mod tests;

view::sentences!();
