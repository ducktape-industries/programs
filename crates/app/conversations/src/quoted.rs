//! A quote of a message link reads, for whoever may read the conversation it names, as who
//! wrote the source and its first line; its blocks keep only the link. The link's program says
//! which resource and seq its link names.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx};
use ducklink::ChainId;

use crate::reader::Reader;
use crate::{Block, Mark, MsgRow, Span};

pub(crate) struct Quoting<'a> {
    ctx: &'a QueryCtx,
    reader: &'a Reader,
    here: Option<Option<ChainId>>,
    read: BTreeMap<String, String>,
}

impl<'a> Quoting<'a> {
    pub(crate) fn new(ctx: &'a QueryCtx, reader: &'a Reader) -> Quoting<'a> {
        Quoting {
            ctx,
            reader,
            here: None,
            read: BTreeMap::new(),
        }
    }

    pub(crate) fn fill(&mut self, row: &mut MsgRow) -> Result<(), Error> {
        let mut said = Vec::new();
        for block in crate::every_block(&row.blocks) {
            let Block::Quote(spans) = block else {
                continue;
            };
            said.push(self.reading(spans)?);
        }
        if said.iter().all(Option::is_none) {
            return Ok(());
        }
        let mut said = said.into_iter();
        row.text = crate::text::plain_text_quoting(&row.blocks, &mut |_| said.next().flatten());
        Ok(())
    }

    fn reading(&mut self, spans: &[Span]) -> Result<Option<String>, Error> {
        let Some(link) = quoted_link(spans) else {
            return Ok(None);
        };
        if let Some(read) = self.read.get(link) {
            return Ok(Some(read.clone()));
        }
        let Some((room, seq)) = self.source(link) else {
            return Ok(None);
        };
        let read = self.quoting(link, room, seq)?;
        self.read.insert(link.to_owned(), read.clone());
        Ok(Some(read))
    }

    fn source(&mut self, target: &str) -> Option<(String, u64)> {
        let link = ducklink::Link::parse(target).ok()?;
        let ctx = self.ctx;
        let here = self.here.get_or_insert_with(|| this_chain(ctx)).as_ref()?;
        if link.chain != *here {
            return None;
        }
        let (mut resource, Some(seq)) =
            crate::opened::linked(ctx, &link.program, &link.tail).ok()??
        else {
            return None;
        };
        crate::names::Names::stored(ctx)
            .resource(&mut resource)
            .ok()?;
        Some((resource.key(), seq))
    }

    fn quoting(&self, link: &str, room: String, seq: u64) -> Result<String, Error> {
        let row = match self.reader.may_read(self.ctx, &room)? {
            true => crate::state::stored(self.ctx, &(room, seq))?
                .map(|stored| stored.row())
                .filter(|row| !row.deleted),
            false => None,
        };
        let Some(row) = row else {
            return Ok(format!("Quoted message ({link}), unavailable"));
        };
        let author = crate::previews::author_name(self.ctx, &row.author).unwrap_or_else(|_| {
            crate::view::Names::from_roster(Vec::new())
                .author(&row.author)
                .to_string()
        });
        let first = crate::previews::first_line(&row);
        Ok(format!("Quoted message from {author} ({link}): {first}"))
    }
}

fn quoted_link(spans: &[Span]) -> Option<&str> {
    let [Span { marks, .. }] = spans else {
        return None;
    };
    let [Mark::Link(target)] = marks.as_slice() else {
        return None;
    };
    Some(target)
}

pub fn this_chain(ctx: &QueryCtx) -> Option<ChainId> {
    let crosspond = crate::foreign::crosspond(ctx)?;
    let genesis = crate::foreign::home(ctx, &crosspond).ok()?;
    let label = String::from_utf8_lossy(&ctx.env().chain_id).into_owned();
    ChainId::of(&label, &genesis)
}
