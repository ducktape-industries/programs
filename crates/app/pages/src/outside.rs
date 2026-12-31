//! What the blocks of a page link outside the network. An embed keeps an address of the web as the link of the
//! thing it is here, and whoever keeps those things is told of each block that links one, for as long as
//! everybody reads the page. Of a page kept for one account it is told nothing.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, ExecCtx, Outcome, QueryCtx};
use outside_trait::{LINK, Part, is_an_address, link_of};
use personal_trait::keeping::Keeper;
use resource_trait::Address;

use crate::markdown::{Names, Node, read_inline};
use crate::state::{BLOCKS, KEEPERS};
use crate::{BlockId, Kind, Marked, PageBlock, PageId, Style};

/// The addresses one op gave of what it embeds, by the link each is kept as. A thing is told of by its
/// address, since that says more of it than its link.
#[derive(Default)]
pub(crate) struct Given(BTreeMap<String, String>);

impl Given {
    /// What an embed keeps of what it was given to hold.
    pub(crate) fn kept(
        &mut self,
        ctx: &QueryCtx,
        page: PageId,
        given: String,
    ) -> Result<String, Error> {
        let Some(link) = thing_of(ctx, page, &given)? else {
            return Ok(given);
        };
        self.0.insert(link.clone(), given);
        Ok(link)
    }

    fn of(&self, link: String) -> String {
        self.0.get(&link).cloned().unwrap_or(link)
    }
}

fn thing_of(ctx: &QueryCtx, page: PageId, given: &str) -> Result<Option<String>, Error> {
    match is_an_address(given) {
        true => link_of(ctx, given, is_everyones(ctx, page)?),
        false => Ok(None),
    }
}

fn is_everyones(ctx: &QueryCtx, page: PageId) -> Result<bool, Error> {
    Ok(KEEPERS.of(ctx, page)? == Keeper::Shared)
}

/// What was read of markdown, with each card of an address that can be no thing here as the line it is
/// without one.
pub(crate) fn cards_or_lines(ctx: &QueryCtx, page: PageId, node: Node) -> Node {
    let line = match &node.kind {
        Kind::Embed { link, .. } if is_an_address(link) => {
            let has_a_thing = matches!(thing_of(ctx, page, link), Ok(Some(_)));
            (!has_a_thing).then(|| format!("<{link}>"))
        }
        _ => None,
    };
    if let Some(line) = line {
        return Node::new(Kind::Paragraph, read_inline(&line, &Names::new()));
    }
    let under = node.children.into_iter();
    let children = under.map(|child| cards_or_lines(ctx, page, child));
    Node {
        children: children.collect(),
        ..node
    }
}

/// What a block links outside, in the order of its text: what it embeds, and each link in it that reads as
/// itself, not one behind other words.
pub(crate) fn links_of(ctx: &QueryCtx, row: Option<&PageBlock>) -> Result<Vec<String>, Error> {
    let Some(row) = row else {
        return Ok(Vec::new());
    };
    let embedded = match &row.kind {
        Kind::Embed { link, .. } => Some(link),
        _ => None,
    };
    let said = row.marks.iter().filter_map(|mark| said(&row.text, mark));
    outside_trait::outside(ctx, embedded.into_iter().chain(said).cloned().collect())
}

fn said<'a>(text: &str, mark: &'a Marked) -> Option<&'a String> {
    let Style::Link(link) = &mark.style else {
        return None;
    };
    let words = text.get(mark.start as usize..mark.end as usize);
    (words == Some(link)).then_some(link)
}

/// Tells what each of these blocks links from now on.
pub(crate) fn tell(
    ctx: &ExecCtx,
    page: PageId,
    by: AccountNumber,
    given: &Given,
    blocks: Vec<(BlockId, Vec<String>)>,
) -> Result<(), Error> {
    let is_told = !blocks.is_empty() && is_everyones(ctx, page)?;
    if !is_told {
        return Ok(());
    }
    for (block, links) in blocks {
        let links = links.into_iter().map(|link| given.of(link)).collect();
        outside_trait::tell(ctx, spot(page, block), by, links);
    }
    Ok(())
}

/// The block as a place that links something, which opens the page there with no comments beside it.
fn spot(page: PageId, block: BlockId) -> Address {
    let part = Part::new(LINK, &block.to_string());
    Address::at(crate::discussed::resource(page), vec![part])
}

/// Tells of all a page links once it is another's to read: everyone's, or from now on one account's alone.
pub(crate) fn read_by_others(
    ctx: &ExecCtx,
    page: PageId,
    owner: Option<AccountNumber>,
) -> Result<(), Error> {
    for (_, row) in BLOCKS.scan(ctx, BLOCKS.prefix_of(&page))? {
        let links = links_of(ctx, Some(&row))?;
        if links.is_empty() {
            continue;
        }
        let now = match owner {
            None => links,
            Some(_) => Vec::new(),
        };
        outside_trait::tell(ctx, spot(page, row.id), row.by, now);
    }
    Ok(())
}

/// A page stands as it was written though whoever keeps what is outside takes no word of it. What any other
/// program refuses undoes the op that asked it.
pub(crate) fn answered(ctx: &ExecCtx, outcome: &Outcome) -> Result<(), Error> {
    let answered_by = ctx.env().sending_program()?;
    let undoes_nothing = ctx.env().roles.get(outside_trait::NAME) == Some(&answered_by);
    match outcome {
        Outcome::Rejected(refusal) if !undoes_nothing => Err(refusal.clone()),
        Outcome::Rejected(_) | Outcome::Applied { .. } => Ok(()),
    }
}
