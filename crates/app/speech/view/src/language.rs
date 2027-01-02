//! The call's reply language. The picker shows the self-name, the model hears the name kept in snapshots.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use view::design::{Ladder, PickerList};
use view::prelude::*;
use view::{Anchor, Div, Rems, TextField};

use crate::{Voice, sentences};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Auto,
    Named {
        tag: &'static str,
        native: &'static str,
        model: &'static str,
    },
}

impl Language {
    pub fn offered() -> impl Iterator<Item = Self> {
        let names = sentences::this_language.in_each();
        let models = sentences::model_language.in_each();
        std::iter::once(Self::Auto).chain(
            names
                .zip(models)
                .map(|((tag, native), (_, model))| Self::Named { tag, native, model }),
        )
    }

    fn tag(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Named { tag, .. } => tag,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => say!(auto),
            Self::Named { native, .. } => native,
        }
    }

    fn stored(self) -> &'static str {
        match self {
            Self::Auto => as_is!("Auto"),
            Self::Named { model, .. } => model,
        }
    }

    pub(crate) fn told(self) -> String {
        match self {
            Self::Auto => as_is!("From now on, answer in the language the person speaks.").into(),
            Self::Named { model, .. } => as_is!("From now on, speak {}.", model),
        }
    }
}

impl Serialize for Language {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.stored())
    }
}

impl<'de> Deserialize<'de> for Language {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let stored = String::deserialize(deserializer)?;
        Self::offered()
            .find(|choice| choice.stored() == stored)
            .ok_or_else(|| serde::de::Error::custom(stored))
    }
}

const PICK: &str = "voice-language";

#[derive(Default)]
pub(super) struct Picking {
    over: Option<Bounds<Pixels>>,
    search: TextField,
    active: usize,
    scroll: UniformListScrollHandle,
}

impl Voice {
    pub(super) fn language_picker(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let wide = design::rem(if ladder.touch { 200. } else { 168. });
        let toggle = cx.listener(|view: &mut Voice, _: &(), _, cx| {
            view.picking = view.picking.is_none().then(Picking::default);
            cx.notify();
        });
        let control = design::picker(
            PICK,
            say!(reply_in),
            self.language.label(),
            ladder,
            theme,
            move |window, app| toggle(&(), window, app),
        )
        .open(self.picking.is_some());
        let list = self.languages(wide, ladder, theme, cx);
        let placing = self
            .picking
            .as_ref()
            .is_some_and(|open| open.over.is_none());
        let anchor = placing.then(|| {
            let placed = cx.listener(|view: &mut Voice, bounds: &Bounds<Pixels>, window, cx| {
                if let Some(open) = view.picking.as_mut().filter(|open| open.over.is_none()) {
                    open.over = Some(*bounds);
                    window.focus(design::picker_search(PICK));
                    cx.notify();
                }
            });
            sensor("voice-language-anchor", div().size_full())
                .absolute()
                .inset_0()
                .on_bounds(placed)
        });
        design::picker_with(control, list)
            .w(wide)
            .max_w_full()
            .children(anchor)
    }

    fn languages(
        &self,
        wide: Rems,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<PickerList> {
        let open = self.picking.as_ref()?;
        let moved = cx.processor(|view: &mut Voice, index: usize, _, cx| {
            if let Some(open) = &mut view.picking {
                open.active = index;
                cx.notify();
            }
        });
        let close = cx.listener(|view: &mut Voice, _: &(), _, cx| {
            view.picking = None;
            cx.notify();
        });
        let mut list = design::picker_list(
            PICK,
            say!(reply_in),
            open.over?,
            &open.search,
            &open.scroll,
            ladder,
            theme,
        )
        .out_from(Anchor::TopLeft, wide)
        .active(open.active)
        .on_move(moved)
        .on_dismiss(move |window, app| close(&(), window, app));
        for language in Language::offered() {
            let choose = cx.listener(move |view: &mut Voice, _: &(), _, cx| {
                view.picking = None;
                if view.language != language {
                    view.language = language;
                    view.on_call(cx, |call, cx| call.speak(language, cx));
                }
                cx.notify();
            });
            let id = SharedString::from(format!("{PICK}-{}", language.tag()));
            let choice = design::picker_choice(id, language.label(), move |window, app| {
                choose(&(), window, app)
            });
            list = list.choice(choice.picked(language == self.language));
        }
        Some(list)
    }
}
