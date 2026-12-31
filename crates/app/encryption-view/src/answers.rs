//! What encryption answers another program's code on this device, about things of that program alone, as the
//! app says which one asks: a text encrypted or decrypted, a key that was brought, when the next key is here,
//! and whether an earlier one ever is. No key of a thing leaves this code, but one that a program brought itself.
use std::cell::RefCell;
use std::rc::Rc;

use encryption_client::{Opener, comes, waits};
use encryption_role::{Ask, Resource, Until};
use futures::StreamExt;
use view::prelude::*;
use view::{Answers, Asked, as_is};

type Seat = (String, Option<u64>);

pub struct OpensThings {
    host: Host,
    opener: RefCell<Option<(Seat, Rc<Opener<Host>>)>>,
}

impl Answers for OpensThings {
    const NAME: &'static str = crate::sentences::encryption.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Key,
        Capability::Store,
        Capability::Device,
    ];

    fn new(host: Host) -> Self {
        Self {
            host,
            opener: RefCell::default(),
        }
    }

    async fn answer(self: Rc<Self>, asked: Asked) -> Result<Vec<u8>, Error> {
        let ask = asked.read::<Ask>()?;
        let opener = self.opener(&ask).await?;
        match ask {
            Ask::Wait { kind, id, until } => {
                let thing = Resource::new(&asked.from, &kind, &id);
                Ok(encode(&waits(&opener, &thing, until).await?))
            }
            Ask::Comes { kind, id, version } => {
                let thing = Resource::new(&asked.from, &kind, &id);
                Ok(encode(&comes(&opener, &thing, version).await?))
            }
            Ask::Encrypt { .. } | Ask::Decrypt { .. } | Ask::Bring { .. } | Ask::Brought { .. } => {
                opener.answer(&asked.from, ask).await
            }
        }
    }
}

impl OpensThings {
    async fn opener(&self, ask: &Ask) -> Result<Rc<Opener<Host>>, Error> {
        let is_anybodys = match ask {
            Ask::Encrypt { .. } => true,
            Ask::Wait { until, .. } => matches!(until, Until::Next { .. }),
            Ask::Decrypt { .. } | Ask::Bring { .. } | Ask::Brought { .. } | Ask::Comes { .. } => {
                false
            }
        };
        let mut sessions = self.host.subscribe::<HostSession>(());
        while let Some(session) = sessions.next().await {
            let session = session?;
            let is_told = !session.chain_id.is_empty() & (is_anybodys | session.account.is_some());
            if is_told {
                return Ok(self.of((session.chain_id, session.account)));
            }
        }
        Err(Error::new(
            view::methods::refusal::REQUEST_CLOSED,
            as_is!("the app stopped before it said whose device this is"),
        ))
    }

    fn of(&self, seat: Seat) -> Rc<Opener<Host>> {
        let mut held = self.opener.borrow_mut();
        if let Some((_, opener)) = held.as_ref().filter(|(of, _)| *of == seat) {
            return opener.clone();
        }
        let opener = Rc::new(Opener::new(self.host.clone(), &seat.0));
        *held = Some((seat, opener.clone()));
        opener
    }
}
