//! The home tabs. The roster is a tab only on a phone; on a computer it stands beside them.
use ::store::glance::GlanceMark;
use view::design::{Ladder, Orientation, space};
use view::prelude::*;

use crate::{Agents, Screen};

type HomeTab = (Screen, Words, &'static str);
const AGENTS: HomeTab = (Screen::List, crate::sentences::agents, "agents");
const STATS: HomeTab = (Screen::Stats, crate::sentences::stats, "stats");
const ACCOUNTS: HomeTab = (
    Screen::Accounts,
    crate::sentences::ai_accounts,
    crate::ACCOUNTS,
);

fn shown(view: &Agents) -> &'static [HomeTab] {
    let tabs: &[HomeTab] = match view.desktop {
        false => &[AGENTS, STATS, ACCOUNTS],
        true => &[STATS, ACCOUNTS],
    };
    match view.models.program() {
        None if view.screen != Screen::Accounts => &tabs[..tabs.len() - 1],
        _ => tabs,
    }
}

struct AccountTip {
    words: String,
    theme: Theme,
}

impl Render for AccountTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(space::SM)
            .py(space::XXS)
            .border_1()
            .border_color(self.theme.border_strong)
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .text_type(design::text::SECONDARY)
            .child(self.words.clone())
    }
}

pub(super) fn tabs(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let shown = shown(view);
    let active = view.active_screen();
    let at = shown.iter().position(|(screen, ..)| *screen == active);
    let prefix = if view.desktop { "home" } else { "agents" };
    let bar = design::composite(
        SharedString::from(format!("{prefix}-tabs")),
        Role::TabList,
        say!(agents),
    )
    .orientation(Orientation::Horizontal)
    .active(at.unwrap_or(0), shown.len())
    .on_move(cx.processor(move |view: &mut Agents, index: usize, _, cx| {
        view.go(shown[index].0, cx);
    }));
    let due = view
        .models
        .mint(&view.chain, &[])
        .and_then(|link| view.account_glance.answer(&link))
        .filter(|glance| glance.mark == GlanceMark::Due);
    let items = bar.items();
    let tabs: Vec<_> = shown
        .iter()
        .copied()
        .enumerate()
        .map(|(index, (screen, label, key))| {
            let click = items.click(index);
            let id = SharedString::from(format!("{prefix}-tab-{key}"));
            let tab = design::tab(id, label, screen == active, ladder, theme, click);
            let tab = tab.when_some(due.filter(|_| screen == Screen::Accounts), |tab, due| {
                let words = due.words.clone();
                let theme = *theme;
                let dot = design::dot(design::Tone::Warning, &theme)
                    .id("account-due")
                    .ml(space::XS);
                tab.child(dot)
                    .aria_description(words.clone())
                    .tooltip(move |_, cx| {
                        cx.new(|_| AccountTip {
                            words: words.clone(),
                            theme,
                        })
                        .into()
                    })
            });
            items.placed(index, tab, Role::Tab)
        })
        .collect();
    let strip = design::strip(bar.build().flex().children(tabs), ladder, theme);
    strip
        .when(view.desktop, |strip| strip.mx(-space::BLOCK))
        .into_any_element()
}

pub(super) fn accounts(view: &Agents, ladder: &Ladder) -> AnyElement {
    let path: Vec<_> = view.account_path.iter().map(String::as_str).collect();
    let Some(link) = view.models.mint(&view.chain, &path) else {
        let words = match view.models.stands_empty() {
            true => say!(no_ai_accounts_here),
            false => say!(opening_ai_accounts),
        };
        return div().p(space::BLOCK).child(words).into_any_element();
    };
    let id = SharedString::from(format!("ai-accounts-{}", view.account_visit));
    let frame = view::embed(id, link).body().flows().shares_layer().w_full();
    div()
        .flex_none()
        .when(!ladder.touch, |page| page.pr(space::BLOCK))
        .child(frame)
        .into_any_element()
}
