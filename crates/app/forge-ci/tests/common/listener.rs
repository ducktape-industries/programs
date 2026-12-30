//! The subscriptions role as forge-ci meets it: it keeps what forge-ci announces, in order, and where
//! forge-ci subscribed, and hands it there what a test says another program announced.
use std::collections::BTreeSet;

use borsh::{BorshDeserialize, BorshSerialize};
use program::within::Sealed;
use program::{ExecCtx, Program, ProgramId, QueryCtx, Reply as Wanted};
use subscriber_trait::Announcement;
use subscriptions_trait::{Announced, Hears, NAME as ROLE, Place};

use super::Error;

const SAID: store::Item<Vec<Announced>> = store::Item::new("said");
const HEARS: store::Set<String> = store::Set::new("hears/");

#[derive(Debug, BorshSerialize, BorshDeserialize)]
pub struct Say {
    addresses: Vec<String>,
    by: Option<u64>,
    closed: bool,
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
pub struct Kept {
    said: Vec<Announced>,
    hears: Vec<String>,
}

pub struct Listener;

impl Program for Listener {
    const NAME: &'static str = ROLE;
    type Op = Say;
    type Query = ();
    type Reply = Kept;
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Listener: subscriptions_trait));

    fn execute(ctx: &ExecCtx, say: Say) -> Result<(), Error> {
        let Say {
            addresses,
            by,
            closed,
        } = say;
        let activity = Announcement {
            n: 1,
            addresses,
            kind: "came".into(),
            by,
            height: ctx.env().height,
            text: "something came".into(),
            settles: true,
            asks: false,
            closed,
            related: Vec::new(),
            event: Vec::new(),
        };
        let hears = HEARS.all(ctx)?;
        if hears.iter().any(|address| activity.reaches(address)) {
            let heard = subscriber_trait::Op::Heard(activity);
            let heard = Sealed::of::<subscriber_trait::Op>(&heard);
            ctx.emit(forge_ci::PROGRAM, &heard, Wanted::None);
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Kept, Error> {
        Ok(Kept {
            said: SAID.get(ctx)?.unwrap_or_default(),
            hears: HEARS.all(ctx)?,
        })
    }
}

fn address_of(place: Place) -> String {
    match place {
        Place::Address(address) => address,
        Place::Role { role, .. } => panic!("forge-ci hears addresses, not the role {role}"),
    }
}

impl subscriptions_trait::Subscriptions for Listener {
    fn announce(ctx: &ExecCtx, announced: Announced, _: Option<Vec<u64>>) -> Result<(), Error> {
        if ctx.env().sending_program()? == forge_ci::PROGRAM {
            let mut said = SAID.get(ctx)?.unwrap_or_default();
            said.push(announced);
            SAID.put(ctx, &said);
        }
        Ok(())
    }

    fn subscribe(ctx: &ExecCtx, place: Place, hears: Hears) -> Result<(), Error> {
        assert_eq!(hears, Hears::WhatAnyoneMayRead, "a run is read by everyone");
        HEARS.insert(ctx, &address_of(place));
        Ok(())
    }

    fn unsubscribe(ctx: &ExecCtx, place: Place) -> Result<(), Error> {
        HEARS.remove(ctx, &address_of(place));
        Ok(())
    }

    fn is_heard(_: &QueryCtx, _: String, _: Option<ProgramId>) -> Result<bool, Error> {
        Ok(true)
    }

    subscriptions_trait::nobody_did_anything!();
}

impl super::World {
    fn kept(&self) -> Kept {
        self.chain.query(ROLE, &()).unwrap()
    }

    pub fn announced(&self) -> Vec<Announced> {
        self.kept().said
    }

    pub fn subscribed(&self) -> BTreeSet<String> {
        self.kept().hears.into_iter().collect()
    }

    fn said(&self, address: &str, by: Option<u64>, closed: bool) {
        let say = Say {
            addresses: vec![address.into()],
            by,
            closed,
        };
        self.unsettled(super::OWNER.0, ROLE, &say).unwrap();
    }

    pub fn came_unsettled(&self, address: &str, by: Option<u64>) {
        self.said(address, by, false);
    }

    /// Something is announced at an address, by no account.
    pub fn came(&self, address: &str) {
        self.came_unsettled(address, None);
        self.settle();
    }

    /// Something is announced at an address as the last of what is there.
    pub fn closed(&self, address: &str) {
        self.said(address, None, true);
        self.settle();
    }
}
