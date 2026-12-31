//! One run: what it uses or used, what of its computer it could, who asked for it and what it is.
use compute_contract::reads::Stated;
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use super::runs::how_it_stands;
use super::{copied, fact, listed, since};
use crate::used::{How, Past};
use crate::{Board, Compute, Placed, Run, words};

/// What of its computer a run that goes on can use, and how many others go on beside it.
fn could_use(board: &Board, run: &Run) -> Option<String> {
    let offer = board.offer(run.node.as_deref()?)?;
    let could = words::could_use(&offer.limits.within(&offer.most));
    let others = offer.running.iter().filter(|other| other.id != run.id);
    let others = others.count() as u64;
    Some(match others {
        0 => could,
        _ => say!(could_shared_with_others, could, others),
    })
}

fn how_it_went(past: &Past, theme: &Theme) -> Div {
    let (word, _) = past.how.said();
    let said = div().flex().flex_col().child(word);
    match past.how {
        How::OutOfMemory => said.child(design::quiet(say!(memory_ran_out_on_its_computer), theme)),
        _ => said,
    }
}

/// Where a run keeps its log and what it made. Files holds nothing there before the run ended.
fn kept_to(
    view: &Compute,
    run: &Run,
    cx: &Context<Compute>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Div> {
    let folder = run.what.kept.as_ref()?;
    let segments: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    let files = view.files.program().filter(|_| run.placed == Placed::Ended);
    let link = files.and_then(|files| ducklink::mint(&view.chain, files, &segments));
    let open = link.map(|link| {
        let open = design::link("run-kept", say!(open_in_files), link, ladder, theme);
        div().flex().child(open)
    });
    let folder = copied(
        ("run-folder", say!(folder_in_text), folder),
        view,
        cx,
        ladder,
        theme,
    );
    let kept = div().flex().flex_col().child(folder);
    Some(fact(say!(kept_to), kept.children(open), ladder, theme))
}

/// What the run was asked to do, as far as it is known: compute keeps no command of one that ended.
fn asked(
    view: &Compute,
    run: &Run,
    cx: &Context<Compute>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<Div> {
    let what = &run.what;
    let fact = |label: &str, value: String| fact(label, value, ladder, theme);
    if let Some(why) = &what.unread {
        return vec![fact(say!(what_it_runs), say!(unread_why, why))];
    }
    let or_none = |word: &Option<String>| word.clone().unwrap_or_else(|| say!(none).to_owned());
    let mut facts = vec![
        fact(say!(label), or_none(&what.label)),
        fact(say!(toolchain), or_none(&what.toolchain)),
    ];
    if what.command.is_empty() {
        return facts;
    }
    let mono = |label: &str, words: &[String]| {
        let words = design::mono(listed(words, say!(none))).whitespace_normal();
        super::fact(label, words, ladder, theme)
    };
    let command = what.command.join(" ");
    let command = copied(
        ("run-command", say!(command_in_text), &command),
        view,
        cx,
        ladder,
        theme,
    );
    facts.push(super::fact(say!(command), command, ladder, theme));
    facts.push(mono(say!(inputs), &what.inputs));
    facts.push(mono(say!(environment), &what.env));
    facts.extend(what.reads.as_ref().map(|reads| {
        let reads = match reads {
            Stated::Nothing => say!(none).to_owned(),
            Stated::These(programs) => listed(programs, say!(none)),
            Stated::Everything => say!(everything).to_owned(),
        };
        fact(say!(reads_of_the_network), reads)
    }));
    facts
}

pub(super) fn panel(
    view: &Compute,
    board: &Board,
    run: &Run,
    cx: &Context<Compute>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let not_measured = || say!(not_measured).to_owned();
    let said = |label: &str, value: String| fact(label, value, ladder, theme);
    let (word, _) = how_it_stands(run);
    let stands = match (&run.past, run.placed) {
        (Some(past), _) => {
            let took = past.took_ms.map(words::took);
            let cpu_time = past.cpu_us.map(|us| words::took(us / 1_000));
            let used = past.used().unwrap_or_else(not_measured);
            let went = how_it_went(past, theme);
            let facts = [
                Some(fact(say!(how_it_ended), went, ladder, theme)),
                Some(said(say!(used), used)),
                cpu_time.map(|time| said(say!(cpu_time), time)),
                Some(said(say!(it_could_use), past.had())),
                took.map(|took| said(say!(took), took)),
                Some(said(say!(when_it_ended), run.since.clone())),
            ];
            facts.into_iter().flatten().collect()
        }
        (None, Placed::Running) => {
            let uses = board.run(run.id).and_then(|there| there.uses.said());
            let uses = uses.unwrap_or_else(not_measured);
            let could = could_use(board, run);
            let facts = [
                Some(said(say!(state), word.to_owned())),
                Some(said(say!(using_now), uses)),
                could.map(|could| said(say!(it_can_use), could)),
                Some(said(say!(since), since(run))),
            ];
            facts.into_iter().flatten().collect()
        }
        (None, Placed::Queued) => vec![
            said(say!(state), word.to_owned()),
            said(say!(since), since(run)),
        ],
        (None, Placed::Ended) => vec![said(say!(state), word.to_owned())],
    };
    let named = |name: String| {
        let line = div().child(name.clone());
        view.accounts.once_named(line, [&*name])
    };
    let through = (!run.requester.is_empty()).then(|| run.requester.clone());
    let computer = run.node.as_ref().map(|node| named(view.called(node)));
    let who = named(view.who(run.account));
    design::section(theme)
        .gap(design::space::XXS)
        .children(stands)
        .child(fact(say!(who_asked), who, ladder, theme))
        .children(through.map(|through| said(say!(through), through)))
        .children(computer.map(|name| fact(say!(computer), name, ladder, theme)))
        .children(asked(view, run, cx, ladder, theme))
        .children(kept_to(view, run, cx, ladder, theme))
}

/// The panel's own heading, beside which its Close stands.
pub(super) fn title(run: &Run, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let number = say!(run_id, id = run.id);
    let what = design::row_title(super::what_runs(run), ladder, theme)
        .id("run-title")
        .role(Role::Heading)
        .aria_level(2);
    design::row_words(what)
        .id("run-named")
        .min_w(px(0.))
        .child(design::row_caption(number, ladder, theme))
}
