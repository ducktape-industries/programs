//! A quote of a message link reads, for whoever may read the conversation it names, as who
//! wrote the source and its first line; its blocks keep only the link. The link's program says
//! which resource and seq its link names.
use ::program::{Error, QueryCtx};
pub(crate) use conversations_contract::this_chain;
use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::reader::Reader;
use crate::{Block, Mark, MsgRow, Span};
use ducklink::ChainId;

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
        let blocks = crate::voices::worded(self.ctx, &row.root_key, row.seq, &row.blocks)?;
        let mut said = Vec::new();
        for block in crate::every_block(&blocks) {
            let Block::Quote(spans) = block else {
                continue;
            };
            said.push(self.reading(spans)?);
        }
        let quotes_none = said.iter().all(Option::is_none);
        let reads_as_kept = quotes_none & matches!(blocks, Cow::Borrowed(_));
        if reads_as_kept {
            return Ok(());
        }
        let mut said = said.into_iter();
        row.text = crate::text::plain_text_quoting(&blocks, &mut |_| said.next().flatten());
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
        let Some(row) = crate::blocked::shown_row(self.ctx, self.reader, row)? else {
            return Ok(format!("Quoted message ({link}), unavailable"));
        };
        let author = crate::previews::author_name(self.ctx, &row.author).unwrap_or_else(|_| {
            crate::view::Names::from_roster(Vec::new())
                .author(&row.author)
                .to_string()
        });
        let first = crate::previews::first_line(&crate::voices::in_its_words(self.ctx, row)?);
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
