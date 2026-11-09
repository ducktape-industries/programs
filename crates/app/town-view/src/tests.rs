use super::*;
use std::{cell::Cell, rc::Rc};
use view::testing::{FakeHost, TestAppContext};
pub(super) fn session(account: u64) -> Session {
    Session {
        connected: true,
        chain_id: "duckpond#725bcad1".into(),
        signer: format!("key-{account}"),
        account: Some(account),
        endpoint: "test".into(),
    }
}
pub(super) fn player(account: u64) -> town::Player {
    model::transition(account, None, 0, model::Event::Joined)
        .unwrap()
        .unwrap()
        .player
}
pub(super) fn reset(players: Vec<town::Player>, tick: u64, at: u64) -> SessionItem {
    SessionItem::Reset {
        tick,
        state: players
            .into_iter()
            .map(|p| SessionEntry {
                key: town::player_key(p.account),
                value: town::encode_player(p).unwrap(),
            })
            .collect(),
        at_micros: at,
    }
}
pub(super) fn prepare_host(host: &FakeHost) {
    host.handle::<HostMethods>(|_| {
        Ok(Hosted {
            level: 26,
            kinds: Vec::new(),
        })
    });
    // Session-only fixtures explicitly refuse the independent directory; an
    // unhandled typed query is a harness error, not a simulated empty village.
    host.refuse::<Query<identity::Identity>>(
        "fixture_unavailable",
        "directory not in this fixture",
    );
    host.refuse::<Query<harness::Harness>>("fixture_unavailable", "directory not in this fixture");
    host.refuse::<Query<resources::Resources>>(
        "fixture_unavailable",
        "directory not in this fixture",
    );
    let next = Rc::new(Cell::new(0));
    host.handle::<SessionSendInput>(move |_| {
        let seq = next.get();
        next.set(seq + 1);
        Ok(Queued {
            key: vec![7; 32],
            seq,
        })
    });
}
/// Seat agents at chosen feet, as assemble_village seats the live roster.
pub(super) fn residents_at(cx: &mut TestAppContext, town: &Entity<Town>, at: &[(u64, i32, i32)]) {
    cx.update(town, |this, _, cx| {
        this.runtime.residents = at
            .iter()
            .map(|&(account, x, y)| village_ui::Resident {
                key: village::Key::Agent(account),
                feet: village::Point::new(x, y),
                name: format!("agent · #{account}"),
                actions: vec![("Talk".into(), navigation::Talk::Direct(account))],
            })
            .collect();
        cx.notify();
    });
    cx.run_until_parked();
}
