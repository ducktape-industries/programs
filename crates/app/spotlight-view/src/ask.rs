//! Ask under the field: where the question stands, and the agents of each network under its name
//! while the person picks one.
use view::Div;
use view::design::{self, alerted, announced, space};
use view::methods::{SpotlightAgents, SpotlightAsk, SpotlightAsked};
use view::prelude::*;

pub(crate) fn drawn(ask: &SpotlightAsk, ladder: &design::Ladder, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .children(standing(&ask.stands, ladder, theme))
        .children(ask.choosing.then(|| agents(ask, ladder, theme)))
}

fn standing(stands: &SpotlightAsked, ladder: &design::Ladder, theme: &Theme) -> Option<Div> {
    let not_sent = |said: String| alerted(div().id("not-sent")).child(said);
    let (tone, said) = match stands {
        SpotlightAsked::NotSent => return None,
        SpotlightAsked::Sending => {
            let said = say!(sending);
            (theme.muted, announced(div().id("sending")).child(said))
        }
        SpotlightAsked::Refused(why) => {
            let said = say!(not_sent_why, why);
            (theme.danger, not_sent(said))
        }
        SpotlightAsked::InDoubt => {
            let said = say!(no_answer_came_back_sends);
            (theme.danger, not_sent(said.to_owned()))
        }
    };
    let line = div()
        .px(space::BLOCK)
        .pb(space::SM)
        .text_type(ladder.secondary)
        .text_color(tone);
    Some(line.child(said))
}

fn agents(ask: &SpotlightAsk, ladder: &design::Ladder, theme: &Theme) -> Div {
    let listed = (ask.networks.iter()).filter_map(|network| match &network.agents {
        SpotlightAgents::These(rows) if !rows.is_empty() => Some((&network.network, rows)),
        _ => None,
    });
    let groups: Vec<Div> = (listed.enumerate())
        .map(|(nth, (network, rows))| {
            let rows = rows.iter().map(|row| row.row).collect();
            crate::grouped(nth, Some(network.clone()), rows, ladder, theme)
        })
        .collect();
    if groups.is_empty() {
        return nobody(ask, ladder, theme);
    }
    div().flex().flex_col().children(groups)
}

fn nobody(ask: &SpotlightAsk, ladder: &design::Ladder, theme: &Theme) -> Div {
    let mut agents = ask.networks.iter().map(|network| &network.agents);
    if agents.any(|agents| *agents == SpotlightAgents::Reading) {
        let coming = design::coming(
            "reading-agents",
            say!(reading_agents_that_answer_you),
            ladder,
            theme,
        );
        let rows = coming.rows(design::Lead::Icon, design::placeholder::ROWS);
        return div().child(rows.build());
    }
    let line = announced(div().id("no-agents")).child(why_nobody(ask));
    div()
        .px(space::BLOCK)
        .py(space::LG)
        .text_type(ladder.body)
        .text_color(theme.muted)
        .child(line)
}

fn why_nobody(ask: &SpotlightAsk) -> String {
    let unread = (ask.networks.iter()).find_map(|network| match &network.agents {
        SpotlightAgents::Unread(why) => Some(why),
        _ => None,
    });
    match unread {
        Some(why) => say!(agents_that_answer_could_not_be_read, why),
        None => say!(no_agent_answers_you_yet).to_owned(),
    }
}
