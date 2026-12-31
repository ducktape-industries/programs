//! Whoever manages an agent has what it reads and thinks stay on the computer it runs on, by a switch on its
//! Setup tab, and its steps then read as the kind of step each was, in the reader's words.
use harness_provider_trait::{Asked, Op as Act};

use super::coding_agent::run_by_a_program;
use super::conversation::{tells, tells_none};
use super::roster::on_a_phone;
use super::*;

const SETUP: [&str; 2] = ["agent-12", "agent-tab-setup"];
const SWITCH: &str = "agent-hides-switch";

fn in_a_window(net: Net) -> (TestAppContext, Shared) {
    seated(net, EDDY)
}

const SEATED: [fn(Net) -> (TestAppContext, Shared); 2] = [in_a_window, on_a_phone];

fn hiding(hides_steps: Option<bool>) -> Net {
    Net {
        hides_steps,
        ..run_by_a_program(Net::default())
    }
}

/// The network's program takes the choice, and says it from then on.
fn takes_the_choice(cx: &TestAppContext, shared: &Shared) {
    let net = shared.clone();
    cx.host().handle::<Submit<Asked>>(move |op| {
        let Act::HideSteps {
            agent: SCOUT,
            hidden,
        } = op
        else {
            panic!("nothing else is sent: {op:?}");
        };
        net.borrow_mut().hides_steps = Some(hidden);
        Ok(applied(Vec::new()))
    });
}

fn is_on(cx: &TestAppContext) -> bool {
    cx.interactivity(SWITCH).aria.toggled == Some(view::Toggled::True)
}

#[test]
fn whoever_manages_an_agent_has_it_hide_its_steps_and_show_them_again() {
    for seated in SEATED {
        let (mut cx, shared) = seated(hiding(Some(false)));
        takes_the_choice(&cx, &shared);
        presses(&mut cx, &SETUP);
        for hidden in [true, false] {
            assert_eq!(is_on(&cx), !hidden);
            presses(&mut cx, &[SWITCH]);
            assert_eq!(is_on(&cx), hidden);
        }
        let sent = cx.host().requests::<Submit<Asked>>();
        let agent = SCOUT;
        let each = [true, false].map(|hidden| Act::HideSteps { agent, hidden });
        assert_eq!(sent, each);
    }
}

#[test]
fn it_is_offered_to_the_agents_manager_alone_and_where_its_steps_can_be_hidden() {
    let by_an_account = Net {
        hides_steps: Some(true),
        ..Net::default()
    };
    for (net, reader) in [
        (hiding(Some(true)), ADA),
        (hiding(None), EDDY),
        (by_an_account, EDDY),
    ] {
        let (mut cx, _) = seated(net, reader);
        presses(&mut cx, &SETUP);
        assert!(cx.has_text("System prompt"), "{:?}", cx.texts());
        assert!(cx.find("agent-hides").is_none(), "{:?}", cx.texts());
    }
}

fn its_step() -> Said {
    Said::ServerToolUse {
        id: "s1".into(),
        name: "fetch".into(),
        input: r#"{"hidden":true,"title":"Open something on the web"}"#.into(),
    }
}

#[test]
fn a_step_that_was_hidden_reads_as_its_kind_and_says_where_what_it_held_is() {
    for seated in SEATED {
        let mut net = run_by_a_program(Net::default());
        let done = r#"{"status":"completed","tool_use_id":"s1","type":"step_result"}"#;
        let said = vec![
            its_step(),
            Said::ServerToolResult(done.into()),
            Said::Text("The deploy was at noon.".into()),
        ];
        let turn = Body::Turn {
            model: "default".into(),
            config: SNAPSHOT,
            said,
            stop: Stop::EndTurn,
            usage: Usage::default(),
        };
        net.frames.push((7, frame(4, turn)));
        net.threads[0].frames = 4;
        let (mut cx, _) = seated(net);
        opens_the_conversation(&mut cx);
        presses(&mut cx, &["work-1"]);
        let reads = ["Opening a web page", "What it held is hidden"];
        tells(&cx, "step-4-0", &reads);
        presses(&mut cx, &["step-4-0-press"]);
        let stays = "what this step held stayed on the computer it runs on";
        tells(&cx, "step-4-0", &[stays]);
        tells_none(&cx, "step-4-0", &["Sent", "Open something on the web"]);
    }
}

#[test]
fn a_step_that_is_hidden_reads_as_its_kind_while_its_turn_goes_on() {
    let forms = Partial {
        said: vec![
            its_step(),
            Said::ServerToolUse {
                id: "s2".into(),
                name: "switch_mode".into(),
                input: r#"{"title":"Start planning"}"#.into(),
            },
        ],
        forming: Forming::Nothing,
        ..streaming()
    };
    let net = Net {
        partials: vec![(7, forms)],
        ..run_by_a_program(Net::default())
    };
    let (mut cx, _) = in_a_window(net);
    opens_the_conversation(&mut cx);
    let words = "Opening a web page";
    assert!(cx.has_text(words), "{:?}", cx.texts());
    assert!(cx.has_text("Changing how it works"), "{:?}", cx.texts());
}
