//! A person's device as a view holds it, over the rig's real files, ownership and identity: a small
//! view that shares settings and runs what files-sealed does against its own host.
mod shares;
mod writes;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use files::{Change, Op, SealedState};
use rig::Network;
use serde::{Deserialize, Serialize};
use view::methods::{ChainStatus, HostLog, HostRandom, NodeStatus};
use view::prelude::*;
use view::testing::TestAppContext;

use crate::settings::{self, Abreast, Kind, Refusal, Seat, Shared, Sharing, Write};
use crate::*;

const NET: &str = "net";
const PROGRAM: &str = "sidebar";

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    #[serde(default)]
    shared: Shared,
    #[serde(skip)]
    held: bool,
}

impl View for Desk {
    const NAME: &'static str = "Desk";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Store,
        Capability::Blob,
        Capability::Key,
    ];
}

impl Render for Desk {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Sharing for Desk {
    fn shared(&mut self) -> &mut Shared {
        &mut self.shared
    }

    fn shared_changed(&mut self, _keys: Vec<String>, _cx: &mut Context<Self>) {}

    fn shared_held(&mut self, held: bool, _cx: &mut Context<Self>) {
        self.held = held;
    }
}

fn network() -> Network {
    use files::paths::{Owner, Root};
    let roots = vec![
        Root {
            name: "home".into(),
            depth: 1,
            owner: Some(Owner::EachAccount),
        },
        Root {
            name: "shared".into(),
            depth: 0,
            owner: None,
        },
    ];
    let net = Network::new();
    net.seat::<files::Files>(files::PROGRAM);
    net.params(files::PROGRAM, abi::encode(&roots));
    net.seat::<access::Access>(access::PROGRAM);
    net.seat::<ownership::Ownership>(ownership::PROGRAM);
    net.host(files::PROGRAM).borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    net
}

struct Laptop {
    net: Network,
    cx: TestAppContext,
    desk: Entity<Desk>,
    seat: Seat,
}

impl Laptop {
    fn new(net: &Network) -> Self {
        Self::signing_with(net, net.key_of(net.me()))
    }

    fn signing_with(net: &Network, signer: Vec<u8>) -> Self {
        net.sign_with(&signer);
        let mut cx = TestAppContext::new();
        net.back(&cx.host());
        let me = net.me();
        let status = net.clone();
        cx.host().handle::<ChainStatus>(move |()| {
            Ok(NodeStatus {
                chain_id: NET.into(),
                ..status.status()
            })
        });
        let drawn = Cell::new(signer[0]);
        cx.host().handle::<HostRandom>(move |n| {
            drawn.set(drawn.get().wrapping_add(1));
            Ok(vec![drawn.get(); n as usize])
        });
        let seat = Seat {
            chain: NET.into(),
            account: me,
            signer,
        };
        let desk = cx.open::<Desk>();
        Self {
            net: net.clone(),
            cx,
            desk,
            seat,
        }
    }

    fn reopened(self) -> Self {
        let again = Self::signing_with(&self.net, self.seat.signer.clone());
        again.cx.host().share_store(&self.cx.host());
        again
    }

    fn runs_new_code(&mut self) {
        let state = self.cx.snapshot().expect("the view hands its state on");
        self.desk = (self.cx.restore::<Desk>(&state)).expect("new code takes it");
    }

    fn turn(&mut self) {
        self.net.sign_with(&self.seat.signer);
        self.cx.run_until_parked();
    }

    fn run<T: 'static, F: Future<Output = Result<T, Error>> + 'static>(
        &mut self,
        work: impl FnOnce(Host) -> F,
    ) -> Result<T, Error> {
        let answer = Rc::new(RefCell::new(None));
        let kept = answer.clone();
        self.cx.update(&self.desk, |_, _, cx| {
            let work = work(cx.host());
            cx.spawn(async move |_, _| {
                let done = work.await;
                *kept.borrow_mut() = Some(done);
            })
            .detach();
        });
        self.cx.run_until_parked();
        let done = answer.borrow_mut().take();
        done.unwrap_or_else(|| panic!("the act waits on something nobody answers"))
    }

    fn lines(&self) -> Vec<String> {
        let lines = self.cx.host().requests::<HostLog>();
        lines.iter().map(|line| format!("{line:?}")).collect()
    }

    fn logged(&self, words: &str) -> bool {
        self.lines().iter().any(|line| line.contains(words))
    }
}
