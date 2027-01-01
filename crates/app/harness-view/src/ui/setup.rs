//! The front-matter editor both trees draw where an agent's setup shows: the model and its
//! provider, thinking, max output, the server tools, the rooms it listens in (a finder
//! adds more), and compact_at, then Cancel and Save.
use harness_contract::ServerTool;
use view::Div;
use view::design::{Ladder, space};
use view::prelude::*;

use super::model_pick::{Asked, Ids, Named, Part, Picked, parts};
use super::{pick, refusal};
use crate::Agents;
use crate::problem::{At, Problem};
use crate::setup::Press;
use crate::words::serving_of;

fn pressing(
    press: Press,
    cx: &mut Context<Agents>,
) -> impl Fn(&ClickEvent, &mut view::Window, &mut App) + 'static {
    cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.press_setup(press.clone(), cx))
}

fn labelled(label: &'static str, held: impl IntoElement, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(label),
        )
        .child(held)
}

pub(crate) fn answering(part: Part, theme: &Theme, ladder: &Ladder) -> Div {
    let hint = part.hint.map(|words| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(words)
    });
    labelled(part.label, part.held, theme, ladder).children(hint)
}

pub(crate) fn editor(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let draft = &view.setup_draft;
    let tools: Vec<_> = ServerTool::ALL
        .iter()
        .map(|tool| {
            let picked = draft.server_tools.contains(tool);
            pick(format!("setup-tool-{}", tool.word()), picked, theme, ladder)
                .on_click(pressing(Press::Tool(*tool), cx))
                .child(design::mono(tool.word()).text_type(ladder.body))
        })
        .collect();
    let number = |id: &'static str,
                  field: &TextField,
                  label: &'static str,
                  caption: &'static str,
                  placeholder: &'static str,
                  at: At| {
        design::field(
            Input::new(id, field, label).placeholder(placeholder),
            ladder,
            theme,
        )
        .label(label)
        .caption(caption)
        .when_some(
            at.says(draft.problem.as_ref(), field),
            design::Field::problem,
        )
    };
    let save = design::button(
        "setup-save",
        say!(save),
        ladder,
        theme,
        pressing(Press::Save, cx),
    )
    .kind(design::Kind::Primary)
    .busy(draft.sending.is_some());
    let cancel = design::button(
        "setup-cancel",
        say!(cancel),
        ladder,
        theme,
        cx.listener(|view: &mut Agents, _: &ClickEvent, window, cx| {
            view.press_setup(Press::Close, cx);
            window.focus("setup-edit");
        }),
    )
    .kind(design::Kind::Quiet);
    let set = |view: &mut Agents, picked: Picked, cx: &mut Context<Agents>| {
        view.press_setup(Press::Pick(picked), cx)
    };
    let serving = draft.agent.and_then(|agent| serving_of(view, agent));
    let by_no_account = serving.is_some_and(|serving| serving.accounts_of.is_none());
    let asked = Asked {
        ids: Ids {
            provider: "setup-provider",
            model: "setup-model",
            thinking: "setup-thinking",
        },
        provider: draft.provider.as_deref(),
        model: Named::Typed(&draft.vendor, draft.problem.as_ref()),
        thinking: draft.thinking,
        needs_no_account: by_no_account && draft.keeps_its_provider(),
    };
    let answers = parts(view, &asked, set, cx, theme, ladder);
    let rooms = rooms(view, cx, theme, ladder);
    div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .children(answers.map(|part| answering(part, theme, ladder)))
        .child(number(
            "setup-max-tokens",
            &draft.max_tokens,
            say!(max_output_tokens),
            say!(most_one_answer_writes),
            "4096",
            At::MaxTokens,
        ))
        .child(labelled(
            say!(server_tools),
            div().flex().flex_col().gap(space::XS).children(tools),
            theme,
            ladder,
        ))
        .child(labelled(say!(listens_to), rooms, theme, ladder))
        .child(number(
            "setup-compact-at",
            &draft.compact_at,
            say!(compacts_at),
            say!(tokens_of_context_at_which),
            "650000",
            At::Compaction,
        ))
        .children(
            draft
                .problem
                .as_ref()
                .and_then(Problem::told)
                .map(|problem| {
                    refusal("setup-problem", problem, theme).text_type(ladder.secondary)
                }),
        )
        .child(design::form_verbs(cancel, save))
}

fn rooms(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> Div {
    let draft = &view.setup_draft;
    let rooms = &view.called;
    let named = |id: &str| {
        let name = rooms.get(id);
        name.map_or_else(|| id.to_owned(), |name| format!("#{name}"))
    };
    let listed: Vec<_> = draft
        .listen
        .iter()
        .map(|id| {
            pick(format!("setup-room-{id}"), true, theme, ladder)
                .on_click(pressing(Press::Listen(id.clone()), cx))
                .child(named(id))
        })
        .collect();
    let found = draft.found.as_ref().map(|found| &found.rooms);
    let rows = found.map_or(&[][..], |found| found.rows());
    let rows = rows.iter().filter(|room| !draft.listen.contains(&room.id));
    let rows: Vec<_> = rows
        .map(|room| {
            pick(format!("setup-room-{}", room.id), false, theme, ladder)
                .on_click(pressing(Press::Listen(room.id.clone()), cx))
                .child(format!("#{}", room.name))
        })
        .collect();
    let more = found.filter(|found| found.goes_on()).map(|_| {
        let press = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| {
            if let Some(found) = &mut view.setup_draft.found {
                found.rooms.more(cx);
            }
        });
        let more = design::button("setup-rooms-more", say!(show_more), ladder, theme, press);
        div().flex().child(more.small())
    });
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .children(listed)
        .child(
            design::field(
                Input::new("setup-rooms", &draft.rooms, say!(find_room))
                    .placeholder(say!(rooms_name)),
                ladder,
                theme,
            )
            .caption(say!(rooms_it_listens_in)),
        )
        .children(rows)
        .children(more)
}
