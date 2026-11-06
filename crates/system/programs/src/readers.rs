//! What a signed query is shown of the roster: no name the access program's read lists keep from
//! the signer. The kernel and other programs ask unsigned by key, and see every name.

use ::program::{Error, Origin, ProgramId, QueryCtx, unexpected_reply};

pub(crate) struct Shown {
    unread: Vec<ProgramId>,
}

impl Shown {
    pub(crate) fn to(ctx: &QueryCtx) -> Result<Shown, Error> {
        let env = ctx.env();
        let Origin::Signed(key) = &env.origin else {
            return Ok(Shown { unread: Vec::new() });
        };
        let Some(bound) = env.roles.get(abi::role::ACCESS).cloned() else {
            return Ok(Shown { unread: Vec::new() });
        };
        let asked = access::Query::Readable {
            reader: access::Reader::Key(key.clone()),
        };
        match ctx.query::<access::Query, access::Reply>(&bound, &asked)? {
            access::Reply::Readable(readable) => Ok(Shown {
                unread: readable.unread,
            }),
            other => Err(unexpected_reply(&bound, "Readable", &other)),
        }
    }

    pub(crate) fn only<T>(&self, items: Vec<T>, name: impl Fn(&T) -> &str) -> Vec<T> {
        items
            .into_iter()
            .filter(|item| !self.unread.iter().any(|unread| unread == name(item)))
            .collect()
    }
}
