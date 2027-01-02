//! What the reader may do about the account shown: report it, block it and, where they run the
//! network, suspend it. The offers, the words of what stands and the dialogs, for the desk and the
//! phone alike.
use identity_role::{Known, Refusal, Standing, ask};
use ownership_role::WhichGroup;
use trust_view::{Asking, Someone, Trust, words};
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, Stateful};

use crate::member::is_read;
use crate::{Group, Members, Told as _};

#[derive(Default)]
pub(crate) struct Moderation {
    trust: Option<Entity<Trust>>,
    pub(crate) messaging: view::Seat,
    between: Between,
}

// What stands between the reader and the account shown, asked anew for every other pair.
#[derive(Default)]
struct Between {
    of: Option<(u64, u64)>,
    blocked: Reread<bool>,
    operates: Reread<bool>,
}

impl Between {
    // Whether all that decides which acts are offered has been read, or refused.
    fn is_read(&self) -> bool {
        is_read(&self.blocked) & is_read(&self.operates)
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
            ask::Refuses {
                pairs: vec![(me, account)],
                why: Refusal::Blocked,
            },
            |held| held == [true],
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.moderation.between.operates,
            ownership_role::ask::GroupWith::listing(WhichGroup::Owners, me),
            ownership_role::lists_any,
            |_, _| {},
        );
    }

    /// The screen that takes a report, where a program keeps what is said.
    fn report_link(&self, account: u64) -> Option<String> {
        let keeper = self.moderation.messaging.program()?;
        let path = messaging_trait::link::report_account(account);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(&self.chain, keeper, &path)
    }

    fn may_act_on(&self, row: &Known) -> bool {
        let of = self.moderation.between.of;
        of.is_some_and(|(_, account)| account == row.number) && row.group() != Group::Programs
    }

    pub(crate) fn blocks(&self, row: &Known) -> bool {
        let blocked = self.moderation.between.blocked.ready() == Some(&true);
        blocked && self.may_act_on(row)
    }

    // A person's own: an agent's standing is in its row, with its own badge.
    fn suspended(&self, row: &Known) -> bool {
        let a_person = self.may_act_on(row) && row.manager().is_none();
        a_person && row.standing == Standing::Suspended
    }

    pub(crate) fn acts(&self) -> bool {
        self.trust_held().get().is_open()
    }

    pub(crate) fn let_go(&mut self, cx: &mut Context<Self>) {
        self.trust_held().update(cx, Trust::close);
    }
}

/// The same moderation actions appear by the desktop title and in the phone body.
#[derive(Clone, Copy)]
pub(crate) enum Placement {
    Title,
    Body,
}

/// What the reader may do about them, all at once when all of it is known. They come after the
/// buttons that stand from the start, so the head puts them where they move none of those.
pub(crate) fn verbs(
    view: &Members,
    row: &Known,
    ladder: &Ladder,
    theme: &Theme,
    placement: Placement,
) -> Vec<AnyElement> {
    let name = row.called();
    let is_known = view.moderation.between.is_read() & !name.is_empty();
    let is_offered = view.may_act_on(row) & is_known;
    if !is_offered {
        return Vec::new();
    }
    let account = row.number;
    let who = Someone { account, name };
    let trust = view.trust_held();
    let mut offered = Vec::new();
    if let Some(link) = view.report_link(account) {
        let report = words::REPORT.said();
        offered.push(match placement {
            Placement::Body => design::open_button("members-report", report, link, ladder, theme)
                .small()
                .into_any_element(),
            Placement::Title => {
                design::open_header_action("members-report", "flag", report, link, ladder, theme)
                    .into_any_element()
            }
        });
    }
    match view.moderation.between.blocked.ready() {
        Some(true) => {
            let unblock = acts(trust, move |trust, cx| trust.unblock(account, cx));
            offered.push(verb(
                "members-unblock",
                "lock-open",
                words::UNBLOCK.said(),
                Kind::Outline,
                (ladder, theme, placement),
                unblock,
            ));
        }
        Some(false) => {
            let about = Asking::Block(who.clone());
            offered.push(asks(
                "members-block",
                words::BLOCK.said(),
                about,
                trust,
                (ladder, theme, placement),
            ));
        }
        None => {}
    }
    let runs_the_network = view.moderation.between.operates.ready() == Some(&true);
    let may_suspend = runs_the_network & !row.is_linked();
    match row.standing {
        _ if !may_suspend => {}
        Standing::Active => {
            let about = Asking::Suspend(who);
            offered.push(asks(
                "members-suspend",
                words::SUSPEND.said(),
                about,
                trust,
                (ladder, theme, placement),
            ));
        }
        Standing::Suspended => {
            let resume = acts(trust, move |trust, cx| trust.resume(account, cx));
            offered.push(verb(
                "members-resume",
                "play",
                words::RESUME.said(),
                Kind::Outline,
                (ladder, theme, placement),
                resume,
            ));
        }
        Standing::Revoked => {}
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
    look: (&Ladder, &Theme, Placement),
) -> AnyElement {
    let (kind, glyph) = match asking {
        Asking::Suspend(_) => (Kind::Danger, "pause"),
        _ => (Kind::Outline, "ban"),
    };
    let trust = trust.clone();
    let open = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        trust.update(cx, |trust, cx| trust.ask(asking.clone(), window, cx));
    };
    verb(id, glyph, label, kind, look, open)
}

fn verb<F>(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    kind: Kind,
    (ladder, theme, placement): (&Ladder, &Theme, Placement),
    click: F,
) -> AnyElement
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    match placement {
        Placement::Body => design::button(id, label, ladder, theme, click)
            .kind(kind)
            .small()
            .into_any_element(),
        Placement::Title => design::header_action(id, glyph, label, ladder, theme, click)
            .danger(kind == Kind::Danger)
            .into_any_element(),
    }
}

pub(crate) fn badges(
    view: &Members,
    row: &Known,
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
    row: &Known,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let name = row.called();
    let blocked = view.blocks(row).then(|| words::blocked(&name));
    let suspended = (view.suspended(row)).then(|| words::suspended(&name, view.network()));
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
