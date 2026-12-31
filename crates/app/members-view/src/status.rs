//! A member's custom status, and the draft typed over it. The draft and its write belong to the
//! member they are about: a write left under way ends on that member's page, whatever is shown.
use identity_role::{Change, Status, act};
use view::accounts::Names;
use view::prelude::*;

use crate::member::{Member, Row, who};
use crate::{Members, Told};

const INPUT: &str = "members-status-input";

pub(crate) struct Draft {
    text: TextField,
    opened: String,
    stands: Stands,
}

enum Stands {
    Typed,
    /// Sent over the status that `stood`, which is shown until the write ends.
    Out {
        clears: bool,
        stood: Option<Status>,
        _sent: Task<()>,
    },
    Refused(String),
}

impl Draft {
    fn is_out(&self) -> bool {
        matches!(self.stands, Stands::Out { .. })
    }

    fn is_clearing(&self) -> bool {
        matches!(self.stands, Stands::Out { clears: true, .. })
    }

    fn sent_over(&self) -> Option<&Option<Status>> {
        match &self.stands {
            Stands::Out { stood, .. } => Some(stood),
            Stands::Typed | Stands::Refused(_) => None,
        }
    }

    fn problem(&self) -> Option<&str> {
        match &self.stands {
            Stands::Refused(problem) => Some(problem),
            Stands::Typed | Stands::Out { .. } => None,
        }
    }
}

impl Member {
    fn status(&self) -> Option<&Status> {
        self.row()?.status.as_ref()
    }

    pub(crate) fn drop_draft(&mut self, cx: &mut Context<Self>) {
        self.draft = None;
        cx.notify();
    }

    // As the page leaves the screen: only a write under way keeps its draft, to end beside it.
    pub(crate) fn leave_draft(&mut self) {
        self.draft.take_if(|draft| !draft.is_out());
    }

    fn edit_status(&mut self, cx: &mut Context<Self>) {
        let text = self.status().map(|status| status.text.clone());
        let text = text.unwrap_or_default();
        self.draft = Some(Draft {
            text: TextField::new(text.clone()),
            opened: text,
            stands: Stands::Typed,
        });
        cx.notify();
    }

    fn cancel_status(&mut self, cx: &mut Context<Self>) {
        self.leave_draft();
        cx.notify();
    }

    fn save_status(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.draft.as_ref() else {
            return;
        };
        let text = draft.text.text().to_string();
        match text == draft.opened {
            true => self.cancel_status(cx),
            false => self.set_status(Some(text), cx),
        }
    }

    fn clear_status(&mut self, cx: &mut Context<Self>) {
        self.set_status(None, cx);
    }

    fn set_status(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        let account = self.number;
        let stood = self.status().cloned();
        let Some(draft) = self.draft.as_mut().filter(|draft| !draft.is_out()) else {
            return;
        };
        let host = cx.host();
        let answer = host.act(act::SetAccount {
            account,
            changes: vec![Change::Status(text.clone())],
        });
        let ended = async move {
            let ended = answer.await;
            let now = match design::ended(&ended) {
                None => who(&host, account).await.ok().flatten(),
                Some(_) => None,
            };
            (ended, now)
        };
        let clears = text.is_none();
        let landed = match text {
            Some(_) => say!(status_saved),
            None => say!(status_cleared),
        };
        let sent = cx.hear(ended, move |member, (ended, now), cx| {
            member.is_now(now);
            match (design::ended(&ended), &mut member.draft) {
                (None, draft) => {
                    *draft = None;
                    member.results.say(landed);
                }
                (Some(problem), Some(draft)) => draft.stands = Stands::Refused(problem),
                (Some(_), None) => {}
            }
            cx.notify();
        });
        draft.stands = Stands::Out {
            clears,
            stood,
            _sent: sent,
        };
        cx.notify();
    }
}

fn does(
    member: &Entity<Member>,
    act: fn(&mut Member, &mut Context<Member>),
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
    let member = member.clone();
    move |_, _, cx| member.update(cx, act)
}

// As the network rules it: an account's own status, and that of an account the reader manages.
fn may_edit(view: &Members, row: &Row) -> bool {
    let is_steward = |me: u64| (me == row.number) | (row.manager() == Some(me));
    view.me.is_some_and(is_steward) & !row.revoked()
}

pub(crate) fn section(
    view: &Members,
    (member, row): (&Entity<Member>, &Row),
    cx: &App,
    ladder: &design::Ladder,
    theme: &Theme,
) -> AnyElement {
    let read = member.get();
    let mut section = match ladder.touch {
        true => div()
            .id("members-status")
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .px(design::space::BLOCK)
            .pb(design::space::LG)
            .child(
                design::section_head("members-status-head", say!(custom_status), ladder, theme)
                    .px_0(),
            ),
        false => design::section(theme)
            .id("members-status")
            .child(design::row_title(say!(custom_status), ladder, theme)),
    };
    section = section.relative().child(read.results.told(cx));
    let sent_over = read.draft.as_ref().and_then(Draft::sent_over);
    let stood = sent_over.map_or(row.status.as_ref(), Option::as_ref);
    section = match stood {
        Some(status) => section
            .child(div().id("members-status-text").child(status.text.clone()))
            .child(
                div()
                    .id("members-status-setter")
                    .text_type(design::text::SECONDARY)
                    .text_color(theme.muted)
                    .child(setter(status, view.names())),
            ),
        None => section.child(design::quiet(say!(no_status_set), theme)),
    };
    let Some(draft) = &read.draft else {
        if !may_edit(view, row) {
            return section.into_any_element();
        }
        let edited = does(member, Member::edit_status);
        let edit = move |click: &ClickEvent, window: &mut Window, cx: &mut App| {
            edited(click, window, cx);
            window.focus(INPUT);
        };
        let edit = design::button(
            "members-status-edit",
            say!(edit_status),
            ladder,
            theme,
            edit,
        )
        .small();
        return section.child(div().flex().child(edit)).into_any_element();
    };
    let (busy, clearing) = (draft.is_out(), draft.is_clearing());
    let entered = member.clone();
    let enter = move |_: &(), _: &mut Window, cx: &mut App| entered.update(cx, Member::save_status);
    let input = Input::new(INPUT, &draft.text, say!(custom_status))
        .disabled(busy)
        .on_submit(enter);
    let field = design::field(input, ladder, theme)
        .when_some(draft.problem().map(str::to_owned), |field, problem| {
            field.problem(problem)
        });
    let save = does(member, Member::save_status);
    let clear = does(member, Member::clear_status);
    let cancel = does(member, Member::cancel_status);
    let verbs = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .child(
            design::button(
                "members-status-save",
                say!(save_status),
                ladder,
                theme,
                save,
            )
            .kind(design::Kind::Primary)
            .enabled(!busy)
            .busy(busy && !clearing),
        )
        .child(
            design::button(
                "members-status-clear",
                say!(clear_status),
                ladder,
                theme,
                clear,
            )
            .enabled(!busy)
            .busy(clearing),
        )
        .child(
            design::button("members-status-cancel", say!(cancel), ladder, theme, cancel)
                .kind(design::Kind::Quiet)
                .enabled(!busy),
        );
    section.child(field).child(verbs).into_any_element()
}

fn setter(status: &Status, names: &Names) -> String {
    let parties: Vec<String> = status
        .set_by
        .iter()
        .map(|party| match party {
            identity_role::Party::Account(number) => crate::name_or_number(names, *number),
            identity_role::Party::Program(program) => program.clone(),
        })
        .collect();
    match parties.is_empty() {
        true => say!(set_by_network_authority).into(),
        false => say!(set_by_parties, parties = parties.join(", ")),
    }
}
