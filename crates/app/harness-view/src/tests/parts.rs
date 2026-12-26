//! What draws again: nothing on a page that shows none of what moved, and in a list the row that did.
use super::*;

/// Scout writes a frame, as it does at every step of its work.
fn scout_works(net: &Shared, time: u64) {
    let mut net = net.borrow_mut();
    let scouts = &mut net.threads[0];
    assert_eq!((scouts.id, scouts.agent), (7, SCOUT));
    scouts.frames += 1;
    scouts.last_time = time;
    let seq = scouts.frames;
    net.frames
        .push((7, post(seq, "The invoice was read twice.")));
}

pub(super) fn drawn_until_parked(cx: &mut TestAppContext) -> BTreeSet<String> {
    let mut drawn = BTreeSet::new();
    loop {
        let tick = cx.tick(Vec::new());
        if tick.rendered {
            drawn.extend(cx.memos_lowered());
        }
        if !tick.busy && tick.requests == 0 {
            return drawn;
        }
    }
}

#[test]
fn a_page_that_shows_none_of_what_moved_rests_while_another_agent_works() {
    let (mut cx, net) = seated(Net::default(), EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    let changes = cx.host().stand::<harness::Harness>();
    let heads = cx.host().stream::<ChainHeads>();
    let mut height = 9010;
    for page in [&["agent-24"][..], &["agent-tab-conversations", "thread-9"]] {
        for key in page {
            cx.simulate_click(key);
            cx.run_until_parked();
        }
        let (renders, ticks) = (cx.renders(), cx.reports().len());
        for _ in 0..10 {
            height += 1;
            let time = NOW + (height - 9010) * 1_000;
            scout_works(&net, time);
            changes.moved();
            heads.send(Head {
                height,
                time,
                ..Head::default()
            });
            cx.run_until_parked();
        }
        assert_eq!(
            cx.renders(),
            renders,
            "{page:?}: {:?}",
            cx.memos_lowered_for()
        );
        let sent: usize = cx.reports()[ticks..].iter().map(|tick| tick.patches).sum();
        assert_eq!(sent, 0, "{page:?}");
    }
}

#[test]
fn an_agent_that_moves_draws_its_own_row_and_no_other() {
    let (mut cx, net) = seated(Net::default(), EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    cx.memo_checks(false);
    drawn_until_parked(&mut cx);
    scout_works(&net, NOW);
    changes.moved();
    let drawn = drawn_until_parked(&mut cx);
    let row = format!("agent-{SCOUT}");
    let shown = cx.memos_lowered_for();
    assert_eq!(
        drawn,
        BTreeSet::from(["agents-listed".to_owned(), row, "ago".to_owned()]),
        "{shown:?}"
    );
}
