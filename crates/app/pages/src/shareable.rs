//! A page as somebody with no account reads it by a link, while it is live and everyone's here: its
//! blocks as Markdown that names no account, no address of this network and no folder, and the
//! pictures it shows. People stand in it by their names.
use std::cmp::Reverse;
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, ProgramId, QueryCtx};
use abi::open::Open;
use identity_contract::CallsAccount as _;
use personal_trait::keeping::Keeper;
use shareable_trait::{File, PART, Part, Shareable, Shown};

use crate::markdown::{Node, bare_links, is_list, write};
use crate::state::{BLOCKS, KEEPERS};
use crate::text::{apply, carry_marks};
use crate::{
    BlockId, Kind, Marked, Page, PageBlock, PageId, Pages, Splice, Style, TITLE, called, notes,
    rules,
};

const PAGE: &str = "page";
const HERE: &str = "duck://";
const LEADS_OUTSIDE: [&str; 3] = ["https://", "http://", "mailto:"];
/// What stands where the words were an address of this network.
const UNSAID: &str = "…";

impl Shareable for Pages {
    fn may_open(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        _: Option<AccountNumber>,
    ) -> Result<bool, Error> {
        Ok(everyones(ctx, kind, id)?.is_some())
    }

    fn shown(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        after: Option<&[u8]>,
    ) -> Result<Option<Shown>, Error> {
        match everyones(ctx, kind, id)? {
            Some(page) => Drawing::of(ctx, page.id)?.part(page, after).map(Some),
            None => Ok(None),
        }
    }

    fn file(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        file: &str,
        offset: u64,
    ) -> Result<Option<Part>, Error> {
        let page = everyones(ctx, kind, id)?;
        let Some((page, block)) = page.zip(file.parse::<BlockId>().ok()) else {
            return Ok(None);
        };
        let Some(Kind::Image { url }) = BLOCKS.get(ctx, &(page.id, block))?.map(|row| row.kind)
        else {
            return Ok(None);
        };
        let files = files_shown(ctx)?;
        let Some(path) = picture(ctx, files.as_ref(), &url)? else {
            return Ok(None);
        };
        let Some(found) = files_trait::file_at(ctx, &path, None)? else {
            return Ok(None);
        };
        let read = files_trait::read_part(ctx, &path, found.snapshot, offset)?;
        Ok(Some(Part {
            of: abi::encode(&found.file),
            bytes: read.bytes,
            ends: read.ends,
        }))
    }
}

fn everyones(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Page>, Error> {
    let named = id.parse::<PageId>().ok();
    let Some(page) = named.filter(|page| kind == PAGE && page.to_string() == id) else {
        return Ok(None);
    };
    let Some(live) = rules::live(ctx, page)? else {
        return Ok(None);
    };
    let is_everyones = KEEPERS.of(ctx, page)? == Keeper::Shared;
    Ok(is_everyones.then_some(live))
}

/// The program a page's pictures lie in, none where a read list keeps whoever has the link from it.
fn files_shown(ctx: &QueryCtx) -> Result<Option<ProgramId>, Error> {
    let Some(files) = files_trait::seated(ctx) else {
        return Ok(None);
    };
    let is_kept = shareable_trait::is_kept_from(ctx, &files)?;
    Ok((!is_kept).then_some(files))
}

/// Where in `files` the picture of an image block lies: none for a file that is no picture, which the
/// page draws for nobody.
fn picture(ctx: &QueryCtx, files: Option<&ProgramId>, url: &str) -> Result<Option<String>, Error> {
    let Some(files) = files else {
        return Ok(None);
    };
    let path = path_in_files(ctx, files, url)?;
    Ok(path.filter(|path| file_type::content_type(name_of(path)).starts_with("image/")))
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

fn path_in_files(ctx: &QueryCtx, files: &ProgramId, url: &str) -> Result<Option<String>, Error> {
    if url.starts_with('/') {
        return Ok(Some(url.to_owned()));
    }
    let Ok(link) = ducklink::Link::parse(url) else {
        return Ok(None);
    };
    if crosspond_trait::this_chain(ctx).as_ref() != Some(&link.chain) {
        return Ok(None);
    }
    let is_in_files = ctx.same_program(link.program.as_str(), files)?;
    Ok(is_in_files.then(|| format!("/{}", link.tail.join("/"))))
}

/// The blocks of one page not drawn yet, each beneath what it stands in, and what drawing the others
/// found: the pictures shown and the names of the people in them.
struct Drawing<'a> {
    ctx: &'a QueryCtx,
    files: Option<ProgramId>,
    title: Option<PageBlock>,
    beneath: BTreeMap<Option<BlockId>, Vec<PageBlock>>,
    pictures: Vec<File>,
    names: BTreeMap<AccountNumber, String>,
}

impl<'a> Drawing<'a> {
    fn of(ctx: &'a QueryCtx, page: PageId) -> Result<Drawing<'a>, Error> {
        let mut title = None;
        let mut beneath: BTreeMap<_, Vec<PageBlock>> = BTreeMap::new();
        for (_, block) in BLOCKS.scan(ctx, BLOCKS.prefix_of(&page))? {
            match block.id {
                TITLE => title = Some(block),
                _ => beneath.entry(block.parent).or_default().push(block),
            }
        }
        for siblings in beneath.values_mut() {
            siblings.sort_by(|a, b| a.pos.cmp(&b.pos));
        }
        Ok(Drawing {
            ctx,
            files: files_shown(ctx)?,
            title,
            beneath,
            pictures: Vec::new(),
            names: BTreeMap::new(),
        })
    }

    /// The page from its first outermost block past the position `after`. A list is never parted, so
    /// that its numbers and what hangs beneath an item read as they do whole.
    fn part(mut self, page: Page, after: Option<&[u8]>) -> Result<Shown, Error> {
        let title = match self.title.take() {
            Some(title) => self.words(&title)?.0,
            None => String::new(),
        };
        let mut outermost = self.beneath.remove(&None).unwrap_or_default();
        let shown = outermost.partition_point(|block| Some(block.pos.as_slice()) <= after);
        let mut text = String::new();
        let mut nodes = Vec::new();
        let mut last = Vec::new();
        let mut next = None;
        for block in outermost.drain(shown..) {
            if !is_list(&block.kind) {
                add(&mut text, &write(&nodes));
                nodes.clear();
                if text.len() >= PART {
                    next = Some(last);
                    break;
                }
            }
            last = block.pos.clone();
            self.draw(block, &mut nodes)?;
        }
        if next.is_none() {
            add(&mut text, &write(&nodes));
        }
        Ok(Shown {
            title: called(&title).to_owned(),
            by: Some(self.ctx.called(page.by)?),
            text,
            files: self.pictures.iter().map(Open::of).collect(),
            next,
        })
    }

    fn draw_beneath(&mut self, block: BlockId, nodes: &mut Vec<Node>) -> Result<(), Error> {
        for child in self.beneath.remove(&Some(block)).unwrap_or_default() {
            self.draw(child, nodes)?;
        }
        Ok(())
    }

    fn draw(&mut self, block: PageBlock, nodes: &mut Vec<Node>) -> Result<(), Error> {
        let (text, marks) = self.words(&block)?;
        let mut node = Node {
            kind: block.kind,
            text,
            marks,
            checked: block.checked,
            children: Vec::new(),
        };
        match &node.kind {
            Kind::Table { .. } | Kind::SizedTable { .. } | Kind::Row => {
                self.draw_beneath(block.id, &mut node.children)?;
                nodes.push(node);
                return Ok(());
            }
            Kind::Embed { .. } => {}
            Kind::Image { url } => {
                let found = self.found(block.id, url)?;
                node.kind = match found {
                    true => Kind::Image {
                        url: block.id.to_string(),
                    },
                    false => Kind::Paragraph,
                };
                nodes.push(node);
            }
            Kind::Toggle { .. } => {
                node.marks.push(Marked {
                    start: 0,
                    end: node.text.len() as u32,
                    style: Style::Strong,
                });
                node.kind = Kind::Paragraph;
                nodes.push(node);
            }
            _ => nodes.push(node),
        }
        self.draw_beneath(block.id, nodes)
    }

    fn found(&mut self, block: BlockId, url: &str) -> Result<bool, Error> {
        let Some(path) = picture(self.ctx, self.files.as_ref(), url)? else {
            return Ok(false);
        };
        let entry = files_trait::stat(self.ctx, &path, None)?;
        let Some(files_trait::Node::File { size, .. }) = entry.map(|entry| entry.node) else {
            return Ok(false);
        };
        let name = name_of(&path);
        self.pictures.push(File {
            id: block.to_string(),
            name: name.to_owned(),
            media: file_type::content_type(name).to_owned(),
            bytes: size,
        });
        Ok(true)
    }

    /// A block's words and what is drawn over them: each person mentioned by name, each link that
    /// leads into this network as its words alone, and each address of this network left out.
    fn words(&mut self, block: &PageBlock) -> Result<(String, Vec<Marked>), Error> {
        let mut text = block.text.clone();
        let mut marks = Vec::new();
        let mut said = Vec::new();
        for mark in &block.marks {
            match &mark.style {
                Style::Mention(id) => {
                    if let Some(account) = notes::account_of(id) {
                        said.push((mark.start, mark.end, format!("@{}", self.name(account)?)));
                    }
                }
                Style::Link(to) if !LEADS_OUTSIDE.iter().any(|scheme| to.starts_with(scheme)) => {}
                _ => marks.push(mark.clone()),
            }
        }
        for link in bare_links(&text) {
            let (start, end) = (link.start as u32, link.end as u32);
            let is_an_address = text[link].starts_with(HERE);
            let is_said = (said.iter()).any(|(from, to, _)| *from < end && start < *to);
            if is_an_address && !is_said {
                said.push((start, end, UNSAID.to_owned()));
            }
        }
        said.sort_by_key(|(start, ..)| Reverse(*start));
        for (start, end, words) in said {
            let edits = [
                Splice {
                    at: end,
                    delete: 0,
                    insert: words,
                },
                Splice {
                    at: start,
                    delete: end - start,
                    insert: String::new(),
                },
            ];
            apply(&mut text, &edits).map_err(rules::misfit)?;
            carry_marks(&mut marks, &edits);
        }
        Ok((text, marks))
    }

    fn name(&mut self, account: AccountNumber) -> Result<String, Error> {
        if let Some(name) = self.names.get(&account) {
            return Ok(name.clone());
        }
        let name = self.ctx.called(account)?;
        self.names.insert(account, name.clone());
        Ok(name)
    }
}

fn add(text: &mut String, more: &str) {
    if !text.is_empty() && !more.is_empty() {
        text.push_str("\n\n");
    }
    text.push_str(more);
}
