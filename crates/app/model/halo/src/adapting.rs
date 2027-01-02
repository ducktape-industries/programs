//! The program that calls a provider, asked for each call and for each thing that comes back of it.
//! model's chain side says which program it is and the code it may do it as. This node runs that very code
//! beside itself (`QUERY_HERE`): what is asked holds whole conversations, which go to no other computer
//! for it, and is asked with each line of an answer, which waits on none.
use abi::BlobId;
use abi::role::halo::QueryHere;
use contract::AdapterOf;
use model_adapter_trait::{
    About, Answer, Heard, Piece, Plain, Query, Reply, Told, Window, Writing, Written, asked,
};
use program::{Ctx, Error, ProgramId, invalid, unexpected_reply};

use crate::hosted;

pub(crate) struct Adapter<'a> {
    pub(crate) ctx: &'a Ctx,
    pub(crate) provider: String,
    program: ProgramId,
    code: BlobId,
}

/// The program that calls a provider, or why none does.
pub(crate) async fn of<'a>(
    ctx: &'a Ctx,
    provider: &str,
) -> Result<Result<Adapter<'a>, String>, Error> {
    let provider = provider.to_owned();
    let model = &ctx.env().program;
    let ask = contract::Query::AdapterOf {
        provider: provider.clone(),
    };
    Ok(match hosted::asked(ctx, model, &ask).await? {
        contract::Reply::AdapterOf(AdapterOf::Runs { program, code }) => Ok(Adapter {
            ctx,
            provider,
            program,
            code,
        }),
        contract::Reply::AdapterOf(AdapterOf::Nobody(why)) => Err(why),
        other => return Err(unexpected_reply(model, "AdapterOf", &other)),
    })
}

impl Adapter<'_> {
    async fn answers(&self, query: &Query) -> Result<Reply, Error> {
        let asked = QueryHere {
            program: self.program.clone(),
            code: self.code,
            query: asked(query),
        };
        let answer = hosted::asked_here(self.ctx, &asked).await?;
        abi::decode(&answer).map_err(|_| {
            invalid(format!(
                "{} answers in words this model does not know",
                self.program
            ))
        })
    }

    fn other(&self, asked: &str) -> Error {
        invalid(format!(
            "{} answered {asked} with another reply",
            self.program
        ))
    }

    pub(crate) async fn about(&self) -> Result<About, Error> {
        let Reply::About(about) = self.answers(&Query::About).await? else {
            return Err(self.other("About"));
        };
        about.read().ok_or_else(|| self.other("About"))
    }

    pub(crate) async fn write(&self, writing: Writing) -> Result<Written, Error> {
        match self.answers(&Query::Write(writing)).await? {
            Reply::Written(written) => Ok(written),
            _ => Err(self.other("Write")),
        }
    }

    pub(crate) async fn hear(&self, piece: Piece) -> Result<Heard, Error> {
        match self.answers(&Query::Hear(piece)).await? {
            Reply::Heard(heard) => Ok(heard),
            _ => Err(self.other("Hear")),
        }
    }

    pub(crate) async fn read(&self, answer: Answer) -> Result<Told, Error> {
        match self.answers(&Query::Read(answer)).await? {
            Reply::Read(told) => Ok(told),
            _ => Err(self.other("Read")),
        }
    }

    pub(crate) async fn limits(
        &self,
        headers: Vec<(String, String)>,
    ) -> Result<Vec<Window>, Error> {
        match self.answers(&Query::Limits { headers }).await? {
            Reply::Limits(windows) => Ok(windows),
            _ => Err(self.other("Limits")),
        }
    }

    pub(crate) async fn plain(&self, blocks: Vec<Vec<u8>>) -> Result<Vec<Plain>, Error> {
        match self.answers(&Query::Plain { blocks }).await? {
            Reply::Plain(plain) => Ok(plain),
            _ => Err(self.other("Plain")),
        }
    }
}
