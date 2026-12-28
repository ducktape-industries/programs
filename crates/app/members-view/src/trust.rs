//! What the reader may do about the account shown: report it, block it and, where they run the
//! network, suspend it. The offers, the words of what stands and the dialogs, for the desk and the
//! phone alike.
use identity_contract::{Face, Standing, ask};
use trust_view::{About, Asking, Someone, Trust, words};
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Group, Members, Told as _};

#[derive(Default)]
pub(crate) struct Moderation {
    trust: Option<Entity<Trust>>,
    pub(crate) conversations: view::Running,
    between: Between,
}

// What stands between the reader and the account shown, asked anew for every other pair.
#[derive(Default)]
struct Between {
    of: Option<(u64, u64)>,
    blocked: Reread<bool>,
    operates: Reread<bool>,
    standing: Reread<Option<Standing>>,
}

impl Between {
    // Whether all that decides which acts are offered has been read, or refused.
    fn is_read(&self) -> bool {
        fn is_in<T>(read: &Loadable<T>) -> bool {
            !matches!(read, Loadable::Idle | Loadable::Loading(_))
        }
        is_in(&self.blocked) && is_in(&self.operates) && is_in(&self.standing)
    }
}

impl Members {
    pub(crate) fn hold_trust(&mut self, cx: &mut Context<Self>) {
        self.moderation.trust = Some(cx.new(|_| Trust::default()));
    }

    pub(crate) fn trust_held(&self) -> &Entity<Trust> {
        let trust = self.moderation.trust.as_ref();
        trust.expect("held since the view attached")
    }

    pub(crate) fn read_moderation(&mut self, cx: &mut Context<Self>) {
        let of = self.me.zip(self.selected()).filter(|(me, who)| me != who);
        if self.moderation.between.of != of {
            self.moderation.between = Between {
                of,
                ..Between::default()
            };
        }
        let Some((me, account)) = of else { return };
        cx.stand(
            self,
            |view| &mut view.moderation.between.blocked,
            ask::Blocks {
                pairs: vec![(me, account)],
            },
            |held| held == [true],
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.moderation.between.operates,
            ask::Operates { account: me },
            |operates| operates,
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.moderation.between.standing,
            ask::Standings {
                accounts: vec![account],
            },
            |standings| standings.into_iter().next().flatten(),
            |_, _| {},
        );
    }

    // Whom the acts are about: the account shown, unless it is the reader or a program.
    fn acted_on(&self, row: &Face) -> Option<Someone> {
        let (_, account) = self.moderation.between.of?;
        let someone = account == row.number && row.group() != Group::Programs;
        someone.then(|| Someone {
            account,
            name: row.name.clone(),
        })
    }

    pub(crate) fn blocks(&self, row: &Face) -> bool {
        let blocked = self.moderation.between.blocked.ready() == Some(&true);
        blocked && self.acted_on(row).is_some()
    }

    // A person's own: an agent's standing is in its row, with its own badge.
    fn suspended(&self, row: &Face) -> bool {
        let a_person = self.acted_on(row).is_some() && row.standing().is_none();
        a_person && self.stands() == Some(Standing::Suspended)
    }

    fn stands(&self) -> Option<Standing> {
        self.moderation.between.standing.ready().copied().flatten()
    }

    pub(crate) fn acts(&self) -> bool {
        self.trust_held().get().is_open()
    }

    pub(crate) fn let_go(&mut self, cx: &mut Context<Self>) {
        self.trust_held().update(cx, Trust::close);
    }
}

/// What the reader may do about them, all at once when all of it is known. They come after the
/// buttons that stand from the start, so the head puts them where they move none of those.
pub(crate) fn verbs(view: &Members, row: &Face, ladder: &Ladder, theme: &Theme) -> Vec<AnyElement> {
    let is_read = view.moderation.between.is_read();
    let Some(who) = view.acted_on(row).filter(|_| is_read) else {
        return Vec::new();
    };
    let account = who.account;
    let trust = view.trust_held();
    let mut offered = Vec::new();
    if view.moderation.conversations.runs() {
        let about = Asking::Report(About::Account(who.clone()));
        offered.push(asks(
            "members-report",
            words::REPORT.said(),
            about,
            trust,
            ladder,
            theme,
        ));
    }
    match view.moderation.between.blocked.ready() {
        Some(true) => {
            let unblock = acts(trust, move |trust, cx| trust.unblock(account, cx));
            let button = design::button("members-unblock", words::UNBLOCK, ladder, theme, unblock);
            offered.push(sized(button, ladder));
        }
        Some(false) => {
            let about = Asking::Block(who.clone());
            offered.push(asks(
                "members-block",
                words::BLOCK.said(),
                about,
                trust,
                ladder,
                theme,
            ));
        }
        None => {}
    }
    let runs_the_network = view.moderation.between.operates.ready() == Some(&true);
    match view.stands().filter(|_| runs_the_network) {
        Some(Standing::Active) => {
            let about = Asking::Suspend(who);
            offered.push(asks(
                "members-suspend",
                words::SUSPEND.said(),
                about,
                trust,
                ladder,
                theme,
            ));
        }
        Some(Standing::Suspended) => {
            let resume = acts(trust, move |trust, cx| trust.resume(account, cx));
            let button = design::button("members-resume", words::RESUME, ladder, theme, resume);
            offered.push(sized(button, ladder));
        }
        Some(Standing::Revoked) | None => {}
    }
    offered
}

fn acts(
    trust: &Entity<Trust>,
    act: impl Fn(&mut Trust, &mut Context<Trust>) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let trust = trust.clone();
    move |_, _, cx| trust.update(cx, |trust, cx| act(trust, cx))
}

fn asks(
    id: &'static str,
    label: &'static str,
    asking: Asking,
    trust: &Entity<Trust>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let kind = match asking {
        Asking::Suspend(_) => Kind::Danger,
        _ => Kind::Outline,
    };
    let trust = trust.clone();
    let open = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        trust.update(cx, |trust, cx| trust.ask(asking.clone(), window, cx));
    };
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
    row: &Face,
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
    row: &Face,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let blocked = view.blocks(row).then(|| words::blocked(&row.name));
    let suspended = (view.suspended(row)).then(|| words::suspended(&row.name, view.network()));
    let lines: Vec<String> = blocked.into_iter().chain(suspended).collect();
    let trust = view.trust_held().get();
    let refused = trust.problem(row.number).map(|problem| {
        div()
            .id("members-trust-refused")
            .role(Role::Alert)
            .aria_live(view::accesskit::Live::Assertive)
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
    ladder: &Ladder,
    theme: &Theme,
    cx: &App,
) -> AnyElement {
    let frame = (view.chain.as_str(), false);
    trust_view::over(view.trust_held(), screen, frame, ladder, theme, cx)
}
