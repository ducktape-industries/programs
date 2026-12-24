//! What the reader may do about the selected account: report it, block it and, where they run the
//! network, suspend it. The offers, the words of what stands and the dialogs' slot, for the desk
//! and the phone alike.
use identity_contract::{Standing, ask};
use trust_view::{About, Asking, Someone, Trust, words};
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Group, Members, Row, Told as _};

#[derive(Default)]
pub(crate) struct Moderation {
    pub(crate) trust: Trust,
    // the reader and the account the answers below are about
    of: Option<(u64, u64)>,
    blocked: Reread<bool>,
    operates: Reread<bool>,
    standing: Reread<Option<Standing>>,
    pub(crate) conversations: view::Running,
}

fn trust(view: &mut Members) -> &mut Trust {
    &mut view.moderation.trust
}

impl Members {
    pub(crate) fn read_moderation(&mut self, cx: &mut Context<Self>) {
        let of = self.me.zip(self.selected()).filter(|(me, who)| me != who);
        if self.moderation.of != of {
            self.moderation.of = of;
            self.moderation.blocked = Reread::default();
            self.moderation.operates = Reread::default();
            self.moderation.standing = Reread::default();
            self.moderation.trust = Trust::default();
        }
        let Some((me, account)) = of else { return };
        cx.stand(
            self,
            |view| &mut view.moderation.blocked,
            ask::Blocks {
                pairs: vec![(me, account)],
            },
            |held| held == [true],
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.moderation.operates,
            ask::Operates { account: me },
            |operates| operates,
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.moderation.standing,
            ask::Standings {
                accounts: vec![account],
            },
            |standings| standings.into_iter().next().flatten(),
            |_, _| {},
        );
    }

    // Whom the acts are about: the account shown, unless it is the reader or a program.
    fn acted_on(&self, row: &Row) -> Option<Someone> {
        let (_, account) = self.moderation.of?;
        let someone = account == row.number && row.group() != Group::Programs;
        someone.then(|| Someone {
            account,
            name: row.name.clone(),
        })
    }

    pub(crate) fn blocks(&self, row: &Row) -> bool {
        self.acted_on(row).is_some() && self.moderation.blocked.ready() == Some(&true)
    }

    // A person's own: an agent's standing is in its row, with its own badge.
    fn suspended(&self, row: &Row) -> bool {
        let standing = self.moderation.standing.ready().copied().flatten();
        let a_person = self.acted_on(row).is_some() && row.standing().is_none();
        a_person && standing == Some(Standing::Suspended)
    }

    pub(crate) fn acts(&self) -> bool {
        self.moderation.trust.is_open()
    }

    pub(crate) fn let_go(&mut self, cx: &mut Context<Self>) {
        trust_view::close(self, trust, cx);
    }
}

pub(crate) fn verbs(
    view: &Members,
    row: &Row,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some(who) = view.acted_on(row) else {
        return Vec::new();
    };
    let account = who.account;
    let mut offered = Vec::new();
    if view.moderation.conversations.runs() {
        let about = Asking::Report(About::Account(who.clone()));
        offered.push(asks(
            "members-report",
            words::REPORT,
            about,
            cx,
            ladder,
            theme,
        ));
    }
    match view.moderation.blocked.ready() {
        Some(true) => {
            let unblock = cx.listener(move |view: &mut Members, _: &ClickEvent, _, cx| {
                trust_view::unblock(view, trust, account, cx);
            });
            let button = design::button("members-unblock", words::UNBLOCK, ladder, theme, unblock);
            offered.push(sized(button, ladder));
        }
        Some(false) => {
            let about = Asking::Block(who.clone());
            offered.push(asks(
                "members-block",
                words::BLOCK,
                about,
                cx,
                ladder,
                theme,
            ));
        }
        None => {}
    }
    let runs_the_network = view.moderation.operates.ready() == Some(&true);
    let standing = view.moderation.standing.ready().copied().flatten();
    match standing.filter(|_| runs_the_network) {
        Some(Standing::Active) => {
            let about = Asking::Suspend(who);
            offered.push(asks(
                "members-suspend",
                words::SUSPEND,
                about,
                cx,
                ladder,
                theme,
            ));
        }
        Some(Standing::Suspended) => {
            let resume = cx.listener(move |view: &mut Members, _: &ClickEvent, _, cx| {
                trust_view::resume(view, trust, account, cx);
            });
            let button = design::button("members-resume", words::RESUME, ladder, theme, resume);
            offered.push(sized(button, ladder));
        }
        Some(Standing::Revoked) | None => {}
    }
    offered
}

fn asks(
    id: &'static str,
    label: &'static str,
    asking: Asking,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let kind = match asking {
        Asking::Suspend(_) => Kind::Danger,
        _ => Kind::Outline,
    };
    let open = cx.listener(move |view: &mut Members, _: &ClickEvent, window, cx| {
        trust_view::ask(view, trust, asking.clone(), window, cx);
    });
    sized(
        design::button(id, label, ladder, theme, open).kind(kind),
        ladder,
    )
}

fn sized<F>(button: design::Button<F>, ladder: &Ladder) -> AnyElement
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    match ladder.touch {
        true => button.small().into_any_element(),
        false => button.into_any_element(),
    }
}

pub(crate) fn badges(
    view: &Members,
    row: &Row,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<Stateful<Div>> {
    let (quiet, raised) = (theme.muted, theme.surface_raised);
    let blocked = (view.blocks(row))
        .then(|| design::badge("members-blocked", words::BLOCKED, ladder, quiet, raised));
    let (ink, under) = (theme.warning, theme.warning_soft);
    let suspended = (view.suspended(row))
        .then(|| design::badge("members-suspended", words::SUSPENDED, ladder, ink, under));
    blocked.into_iter().chain(suspended).collect()
}

// What a block or a suspension that stands does, and why the last Unblock or Resume was refused.
pub(crate) fn told(
    view: &Members,
    row: &Row,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let blocked = view.blocks(row).then(|| words::blocked(&row.name));
    let suspended = (view.suspended(row)).then(|| words::suspended(&row.name, view.network()));
    let lines: Vec<String> = blocked.into_iter().chain(suspended).collect();
    let refused = view.moderation.trust.problem().map(|problem| {
        div()
            .id("members-trust-refused")
            .role(Role::Alert)
            .text_color(theme.danger)
            .child(problem.to_owned())
    });
    let nothing = lines.is_empty() && refused.is_none();
    if nothing {
        return None;
    }
    Some(
        div()
            .id("members-trust")
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .children(lines.into_iter().map(|line| div().child(line)))
            .children(refused),
    )
}

pub(crate) fn over(
    view: &Members,
    screen: impl IntoElement,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let frame = (view.chain.as_str(), false);
    trust_view::over(
        &view.moderation.trust,
        screen,
        frame,
        trust,
        cx,
        ladder,
        theme,
    )
}
