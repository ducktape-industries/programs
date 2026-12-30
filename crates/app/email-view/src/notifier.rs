//! Email's notifier, which the app runs whether or not Email is open: the keys an address had of its own, before
//! its key was at the role `encryption`, are brought to everyone who reads the address by a device that was handed
//! them. Where all of them are there, it has nothing left to do.
use email_sealed::{Keys, Older};
use view::Notifier;
use view::methods::{AskDevice, Method as _};
use view::prelude::*;

use crate::Reader;
use crate::member::{InApp, Slot};

pub struct OlderKeys {
    slot: Slot,
    reader: Option<Reader>,
    following: Option<Task<()>>,
    bringing: Option<Task<()>>,
}

impl Notifier for OlderKeys {
    const NAME: &'static str = crate::sentences::email.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Key,
        Capability::Store,
        Capability::Device,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |older, session, cx| match session {
            Ok(session) => older.seated(Reader::of(&session), cx),
            Err(refused) => log(&cx.host(), &refused),
        })
        .detach();
        Self {
            slot: Slot::default(),
            reader: None,
            following: None,
            bringing: None,
        }
    }
}

impl OlderKeys {
    fn seated(&mut self, reader: Reader, cx: &mut Context<Self>) {
        if self.reader.as_ref() == Some(&reader) {
            return;
        }
        self.reader = Some(reader);
        self.follow(cx);
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let seated = self
            .reader
            .as_ref()
            .filter(|reader| !reader.signer.is_empty());
        let seated = seated.and_then(|reader| Some((reader.account?, reader.signer.clone())));
        self.bringing = None;
        self.following = seated.map(|seated| self.follows(seated, cx));
    }

    fn follows(&self, (me, signer): (u64, Vec<u8>), cx: &mut Context<Self>) -> Task<()> {
        let slot = self.slot.clone();
        cx.keep(
            move |_, reading| {
                let (host, slot) = (reading.host(), slot.clone());
                async move {
                    if !host
                        .hosted()
                        .await
                        .is_some_and(|app| app.has(AskDevice::KIND))
                    {
                        return Ok(None);
                    }
                    let keys = Keys(host.clone());
                    email_sealed::lacking::<InApp, _>(&host, &slot, &keys, me).await
                }
            },
            move |older, lacking, cx| match lacking {
                Ok(Some(lacking)) => older.bring((me, signer.clone()), lacking, cx),
                Ok(None) => older.bringing = None,
                Err(refused) => log(&cx.host(), &refused),
            },
        )
    }

    fn bring(&mut self, (me, signer): (u64, Vec<u8>), lacking: Older, cx: &mut Context<Self>) {
        let (host, slot) = (cx.host(), self.slot.clone());
        let bringing = async move {
            let (by, keys) = ((me, &*signer), Keys(host.clone()));
            email_sealed::bring_older::<InApp, _>(&host, &slot, &keys, by, &lacking).await
        };
        self.bringing = Some(cx.land(bringing, |_, brought, cx| {
            if let Err(refused) = brought {
                log(&cx.host(), &refused);
            }
        }));
    }
}

fn log(host: &Host, refused: &Error) {
    host.log(format!("the older keys of an address: {refused}"));
}
