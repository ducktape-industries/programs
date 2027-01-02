//! One immutable edition on a page or in a link card. No signature, and no bulk answers.
mod choices;
use approvals_contract::{Decision, Picture, Response, State, ask};
use files_trait::{BlobId, Node, Snapshot};
use view::design::{Kind, Ladder, rem, space};
use view::file_preview::Shows;
use view::pictures::Picture as Drawn;
use view::prelude::*;
use view::{Div, FontWeight};

use crate::read::{Reply, Shown};
use crate::{Requests, ui, words};
pub(crate) use choices::Choices;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Edition {
    pub(crate) next: Option<u64>,
    work: Option<String>,
    previous: Option<Response>,
    withdrawn: bool,
    pictures: Vec<Vec<Option<Drawn>>>,
}

impl Edition {
    pub(crate) async fn read(
        host: &Host,
        n: u64,
        d: &Decision,
        state: &State,
    ) -> Result<Self, Error> {
        use futures::future::join_all;
        let context = host.query(ask::DecisionContext { n });
        let previous = async {
            let Some(n) = d.instead_of else {
                return Ok::<_, Error>(None);
            };
            let old = host.query(ask::Request { n }).await?;
            Ok(old
                .and_then(|r| r.read())
                .and_then(|r| r.answers.into_iter().next())
                .map(|answer| answer.answered))
        };
        let pictures = join_all(d.points.iter().map(|point| {
            join_all(
                point
                    .pictures
                    .iter()
                    .map(|file| async move { picture(host, file).await.ok().flatten() }),
            )
        }));
        let (context, previous, pictures) = futures::join!(context, previous, pictures);
        let context = context?;
        let previous = previous?;
        Ok(Self {
            next: context.next,
            work: context.work,
            previous,
            withdrawn: *state == State::Withdrawn,
            pictures,
        })
    }
}

async fn picture(host: &Host, asked: &Picture) -> Result<Option<Drawn>, Error> {
    let at = Some(Snapshot::named(BlobId::Sha256(asked.snapshot)));
    let file = async {
        let path = asked.path.clone();
        let stood = host.query(files_trait::ask::Stat { path, at }).await?;
        Ok(stood.entry.and_then(|entry| match entry.node {
            Node::File { file, .. } => Some(file),
            Node::Dir { .. } | Node::Symlink { .. } => None,
        }))
    };
    file_reads::picture(host, &asked.path, at, Shows::default(), file).await
}

impl Shown {
    pub(crate) fn may_withdraw(&self, reader: Option<u64>) -> bool {
        Some(self.asked.asker) == reader
            && self.actions.iter().any(|a| {
                a.sends.iter().any(|sent| {
                    sent.program == approvals_contract::PROGRAM
                        && sent.op
                            == abi::encode(&approvals_contract::Op::Withdraw { n: self.asked.n })
                })
            })
    }
}

fn side(yes: bool) -> &'static str {
    if yes { say!(yes) } else { say!(no) }
}

fn picked_yes(yes: &[u32], i: usize) -> bool {
    yes.contains(&(i as u32))
}

pub(crate) fn outcome(d: &Decision, answer: &Response) -> String {
    match answer {
        Response::Decided { yes } => d
            .points
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let picked = picked_yes(yes, i);
                let answer = format!("{}: {}", side(picked), p.side(picked).says);
                match &p.asks {
                    Some(q) => format!("{q} {answer}"),
                    None => answer,
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Response::Said { .. } => say!(open_reply).to_owned(),
        Response::Wrote { text } => text.clone(),
        Response::Cleared => say!(cleared_without_answering).to_owned(),
        _ => words::answered(answer).0.to_owned(),
    }
}

pub(crate) fn show(
    view: &Requests,
    shown: &Shown,
    d: &Decision,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let asked = &shown.asked;
    let who = ui::called(view.names(), asked.asker);
    let by = if shown.waits {
        say!(who_asks_you, who)
    } else {
        words::byline(view.names(), asked.asker)
    };
    let mut top = ui::beside_its_face(view, asked.asker, ladder, theme)
        .child(div().min_w_0().child(by))
        .children(
            asked
                .at
                .map(|at| design::aged("decision-age", at, design::ago)),
        );
    top = view.once_named(top, [asked.asker]);
    let mut lead = div()
        .flex()
        .items_center()
        .flex_wrap()
        .gap_x(space::SM)
        .justify_between()
        .child(top);
    if let Some(from) = asked.from.as_deref() {
        let origin = view
            .origins
            .label(from)
            .and_then(|s| s.split_once(" · "))
            .map(|(place, _)| place)
            .filter(|place| place.starts_with('#'));
        let text: String = match origin {
            Some(place) => say!(original_post_in_place, place),
            None => say!(original_post).into(),
        };
        lead = lead.child(link("decision-origin", text, from, ladder, theme, cx));
    }
    let mut page = div()
        .id("decision")
        .role(Role::Group)
        .aria_label(asked.why.clone())
        .flex()
        .flex_col()
        .gap(space::MD)
        .min_w_0()
        .w_full()
        .max_w(rem(680.))
        .text_type(ladder.body)
        .child(lead);
    if let Some(title) = &shown.edition.work {
        page = page.child(link(
            "decision-work",
            title.clone(),
            &d.about,
            ladder,
            theme,
            cx,
        ));
    }
    if !view.titled {
        page = page.child(
            div()
                .id("decision-question")
                .role(Role::Heading)
                .aria_level(2)
                .text_type(ladder.heading)
                .font_weight(FontWeight::MEDIUM)
                .child(asked.why.clone()),
        );
    }
    if let Some(next) = shown.edition.next.and_then(|n| view.link_of(n)) {
        page = page.child(link(
            "decision-replaced",
            say!(open_replacement).into(),
            &next,
            ladder,
            theme,
            cx,
        ));
    }
    if let Some(previous) = d.instead_of.and_then(|n| view.link_of(n)) {
        let mut earlier = div()
            .flex()
            .flex_col()
            .gap(space::XS)
            .p(space::MD)
            .bg(theme.surface);
        match &shown.edition.previous {
            Some(Response::Wrote { text }) => {
                earlier = earlier.child(say!(rewritten_after_reply, text))
            }
            Some(Response::Said { at }) => {
                earlier = earlier.child(link(
                    "decision-previous-reply",
                    say!(open_previous_reply).into(),
                    at,
                    ladder,
                    theme,
                    cx,
                ))
            }
            _ => {}
        }
        page = page.child(earlier.child(link(
            "decision-previous",
            say!(previous_question).into(),
            &previous,
            ladder,
            theme,
            cx,
        )));
    }
    let waiting_on_others = !shown.waits && !shown.waits_on.is_empty();
    if let Some(reply) = shown.answers.last() {
        page = page.child(answered(view, reply, d, ladder, theme, cx));
    } else if shown.edition.withdrawn {
        page = page.child(say!(withdrawn));
    } else if waiting_on_others {
        let names = shown
            .waits_on
            .iter()
            .map(|who| ui::called(view.names(), *who))
            .collect::<Vec<_>>()
            .join(", ");
        page = page.child(
            view.once_named(
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(say!(waiting_for_names, names)),
                shown.waits_on.iter().copied(),
            ),
        );
    }
    let form = choices::Form {
        view,
        shown,
        d,
        ladder,
        theme,
    };
    for (i, point) in d.points.iter().enumerate() {
        let mut today = div().flex().flex_col().gap(space::XS);
        if let Some(q) = &point.asks {
            today = today.child(
                div()
                    .text_type(ladder.title)
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("{}. {q}", i + 1)),
            );
        }
        today = today
            .child(
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(say!(today)),
            )
            .child(point.today.clone());
        for (j, file) in point.pictures.iter().enumerate() {
            let drawn = shown
                .edition
                .pictures
                .get(i)
                .and_then(|files| files.get(j))
                .and_then(Option::as_ref);
            if let Some(pic) = drawn {
                let (w, h) = pic.size;
                let pixels = |side: u32| f32::from(rem(f64::from(side)).to_pixels(cx.rem_size()));
                today = today.child(view::picture::in_its_shape(
                    blob_img(pic.blobs.clone()),
                    (pixels(w), pixels(h)),
                ));
            }
            let caption = if drawn.is_some() {
                file.alt.clone()
            } else {
                say!(picture_unavailable, alt = file.alt)
            };
            today = today.child(
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(caption),
            );
        }
        page = page.child(today).child(form.options(i, point, cx));
    }
    if shown.waits {
        page = page.child(form.footer(cx));
    }
    if shown.may_withdraw(view.reader) {
        page = page.child(form.withdraw(cx));
    }
    if view.framed != Some(true) {
        page = page.child(ui::copy_link(view, ladder, theme, cx));
    }
    page = page.children(ui::stopped(view, "decision-refused", asked, ladder, theme));
    div()
        .flex()
        .flex_col()
        .items_center()
        .w_full()
        .child(page)
        .into_any_element()
}

fn link(
    id: &'static str,
    text: String,
    address: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Requests>,
) -> AnyElement {
    design::button(id, text, ladder, theme, ui::open_beside(address, cx))
        .kind(Kind::Quiet)
        .wraps()
        .flush()
        .leads_to(Some(address.into()))
        .into_any_element()
}

fn answered(
    view: &Requests,
    reply: &Reply,
    d: &Decision,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Requests>,
) -> Div {
    let who = ui::called(view.names(), reply.by);
    let by = ui::beside_its_face(view, reply.by, ladder, theme)
        .child(who)
        .children(
            reply
                .at
                .map(|at| design::aged("decision-answered-at", at, design::ago)),
        );
    let mut row = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .p(space::MD)
        .bg(theme.surface)
        .child(by);
    row = match &reply.answered {
        Response::Said { at } => row.child(link(
            "decision-reply",
            say!(open_reply).into(),
            at,
            ladder,
            theme,
            cx,
        )),
        other => row.child(outcome(d, other)),
    };
    view.once_named(row, [reply.by])
}
