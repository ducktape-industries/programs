//! The storage-bucket extension's placed code: a storage's bodies as objects of the bucket its owner
//! named, put, read and deleted by S3's own requests. A body the server finds too large is that
//! body's; whatever else it refuses keeps every other body out too.
mod server;
mod signed;
#[cfg(test)]
mod tests;
mod time;

use std::cell::RefCell;
use std::rc::Rc;

use abi::role::halo::HTTP;
use abi::role::halo::http::{Head, Method, Response};
use contract::{ADDRESS, BUCKET, KEY_ID, PROGRAM, SECRET_KEY};
use program::{Ctx, Error, decoded};
use storage_kind::placed::{Bodies, Kind, Settings, Trouble};

use server::{Refused, Server};
use signed::{Asked, Key, Scope};

pub struct Bucket;

/// The bucket, and the time and region of its server as it last answered. A run may last hours, and
/// its block's time stays the one it began at.
pub struct Objects {
    ctx: Rc<Ctx>,
    server: Server,
    key: Key,
    scope: RefCell<Scope>,
}

/// What is asked of one object.
struct Wanted<'a> {
    method: Method,
    body: Vec<u8>,
    range: Option<&'a str>,
}

impl Wanted<'_> {
    fn of(method: Method) -> Self {
        Wanted {
            method,
            body: Vec::new(),
            range: None,
        }
    }
}

impl Kind for Bucket {
    const PROGRAM: &'static str = PROGRAM;
    type Bodies = Objects;

    fn reach(ctx: Rc<Ctx>, settings: &Settings) -> Result<Objects, String> {
        let server = Server::named(settings.get(ADDRESS), settings.get(BUCKET))?;
        let key = Key {
            id: settings.get(KEY_ID).to_owned(),
            secret: settings.get(SECRET_KEY).to_owned(),
        };
        let scope = RefCell::new(Scope {
            at: ctx.env().time / 1000,
            region: server.region().to_owned(),
        });
        Ok(Objects {
            ctx,
            server,
            key,
            scope,
        })
    }
}

impl Objects {
    async fn sent(
        &self,
        wanted: &Wanted<'_>,
        path: &str,
        scope: &Scope,
    ) -> Result<Response, Trouble> {
        let body = wanted.body.clone();
        let asked = Asked {
            method: wanted.method.as_str(),
            host: &self.server.host,
            scope,
            path,
            digest: self.ctx.sha256(body.clone()),
            range: wanted.range,
        };
        let head = Head {
            method: wanted.method.clone(),
            target: format!("{}{path}", self.server.origin),
            headers: signed::headers(&asked, &self.key),
        };
        let sent = self.ctx.call_raw(HTTP, abi::encode(&(head, body))).await;
        let answer = sent.and_then(|answer| decoded(HTTP, "Response", &answer));
        answer.map_err(|error: Error| {
            let host = &self.server.host;
            Trouble::Place(format!("{host} did not answer: {}", error.message))
        })
    }

    async fn asked(&self, wanted: Wanted<'_>, name: &str) -> Result<Response, Trouble> {
        let path = self.server.path(name);
        let sent = async |scope| self.sent(&wanted, &path, &scope).await;
        signed::answered(&self.scope, sent).await
    }

    /// The object's bytes, all or those of `range`, or none where there is no such object.
    async fn read(&self, name: &str, range: Option<&str>) -> Result<Option<Vec<u8>>, Trouble> {
        let wanted = Wanted {
            range,
            ..Wanted::of(Method::Get)
        };
        let answer = self.asked(wanted, name).await?;
        match self.server.refused(&answer) {
            None => Ok(Some(answer.body)),
            Some(Refused::NoObject(_)) => Ok(None),
            Some(Refused::TooLarge(why) | Refused::Other(why)) => Err(Trouble::Place(why)),
        }
    }
}

impl Bodies for Objects {
    async fn put(&self, name: &str, bytes: Vec<u8>) -> Result<(), Trouble> {
        let wanted = Wanted {
            body: bytes,
            ..Wanted::of(Method::Put)
        };
        let answer = self.asked(wanted, name).await?;
        match self.server.refused(&answer) {
            None => Ok(()),
            Some(Refused::TooLarge(why)) => Err(Trouble::Object(why)),
            Some(Refused::NoObject(why) | Refused::Other(why)) => Err(Trouble::Place(why)),
        }
    }

    async fn get(&self, name: &str) -> Result<Option<Vec<u8>>, Trouble> {
        self.read(name, None).await
    }

    /// A read of its first byte: what refuses it says why, as a refused `HEAD` cannot.
    async fn has(&self, name: &str) -> Result<bool, Trouble> {
        let first = self.read(name, Some("bytes=0-0")).await?;
        Ok(first.is_some())
    }

    async fn delete(&self, name: &str) -> Result<(), Trouble> {
        let answer = self.asked(Wanted::of(Method::Delete), name).await?;
        match self.server.refused(&answer) {
            None | Some(Refused::NoObject(_)) => Ok(()),
            Some(Refused::TooLarge(why) | Refused::Other(why)) => Err(Trouble::Place(why)),
        }
    }
}
