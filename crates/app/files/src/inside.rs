//! What links_inside finds in files: the text of every file a reader sees, read through line by line,
//! or none of it where together it is more than one question reads. A file that alone is a quarter of
//! that is left out and named, so one long table does not keep the rest unread.
use ::program::{BlobId, Error, QueryCtx, invalid};
use store::found::{FoundBy, FoundLink, Held, Inside, LinksInside, READ_THROUGH};
use words::{Budget, Sought};

use crate::Node;
use crate::budget::Spent;
use crate::folder::Folder;
use crate::objects::{At, file_at, read};
use crate::paths::segments;
use crate::sight::Sight;

const LONG: u64 = READ_THROUGH / 4;
const TOLD_APART: u64 = 512;
const NAMED_AT_MOST: usize = 3;
const TOO_MUCH: &str = "files hold more text than one look reads through, so none of it was read";
const A_PART_AT_A_TIME: &str = "The grep of files reads a part at a time: give it the text and, as \
     prefix, the folder it is likeliest in";

struct Text {
    path: String,
    file: BlobId,
    size: u64,
}

struct Walk<'a> {
    ctx: &'a QueryCtx,
    sight: Sight<'a>,
    spent: Spent,
    texts: Vec<Text>,
    bytes: u64,
    long: Vec<String>,
}

pub(crate) fn links(ctx: &QueryCtx, ask: &LinksInside) -> Result<Inside, Error> {
    let sought = Sought::of(&ask.texts).map_err(invalid)?;
    let mut inside = Inside {
        found: vec![Held::default(); ask.texts.len()],
        unread: None,
    };
    let Some(head) = crate::queries::head(ctx)? else {
        return Ok(inside);
    };
    let mut walk = Walk {
        ctx,
        sight: Sight::of(ctx),
        spent: Spent::nothing(),
        texts: Vec::new(),
        bytes: 0,
        long: Vec::new(),
    };
    let none_read = || Inside::unread(ask, format!("{TOO_MUCH}. {A_PART_AT_A_TIME}"));
    walk.folder(&head.root, "")?;
    if walk.is_too_much() {
        return Ok(none_read());
    }
    inside.unread = walk.left_out();
    let budget = &mut Budget::of(walk.spent.left());
    for text in walk.texts {
        let bytes = read(ctx, &file_at(ctx, &text.file, At::Head)?, 0, text.size)?;
        let Ok(said) = String::from_utf8(bytes) else {
            continue;
        };
        let steps = segments(&text.path)?;
        let steps: Vec<&str> = steps.iter().map(String::as_str).collect();
        let Some(address) = ducklink::path(&ctx.env().program, &steps) else {
            continue;
        };
        let lines = sought.held_by(&said, budget);
        if budget.is_spent() {
            return Ok(none_read());
        }
        for line in lines {
            let link = FoundLink {
                address: address.clone(),
                name: line.says,
                beside: text.path.clone(),
                by: FoundBy::Words,
            };
            inside.found_in(ask, line.text, link);
        }
    }
    Ok(inside)
}

impl Walk<'_> {
    fn is_too_much(&self) -> bool {
        self.bytes > READ_THROUGH || self.spent.is_all()
    }

    fn left_out(&self) -> Option<String> {
        let named = self.long.iter().take(NAMED_AT_MOST).cloned();
        let named = named.collect::<Vec<_>>().join(", ");
        let more = match self.long.len().saturating_sub(NAMED_AT_MOST) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        let some = !self.long.is_empty();
        some.then(|| format!("too long to be read here: {named}{more}. {A_PART_AT_A_TIME}"))
    }

    fn folder(&mut self, tree: &BlobId, base: &str) -> Result<(), Error> {
        let folder = Folder::read(self.ctx, tree, At::Head)?;
        self.spent.folder();
        for entry in folder.nodes_from("") {
            let (name, node) = entry?;
            self.spent.entry();
            let path = format!("{base}/{name}");
            match node {
                Node::File { file, size, .. } => self.file(path, name, file, size)?,
                Node::Dir { tree, .. } if !self.sight.hides_folder(&path)? => {
                    self.folder(&tree, &path)?;
                }
                Node::Dir { .. } | Node::Symlink { .. } => {}
            }
            if self.is_too_much() {
                return Ok(());
            }
        }
        Ok(())
    }

    fn file(&mut self, path: String, name: &str, file: BlobId, size: u64) -> Result<(), Error> {
        if size == 0 || !self.is_text(name, &file, size)? {
            return Ok(());
        }
        if size > LONG {
            self.long.push(path);
            return Ok(());
        }
        self.spent.text(size);
        self.bytes += size;
        self.texts.push(Text { path, file, size });
        Ok(())
    }

    // told by its name where that says so, else by how the file begins
    fn is_text(&mut self, name: &str, file: &BlobId, size: u64) -> Result<bool, Error> {
        if let Some(told) = file_type::holds_text(name) {
            return Ok(told);
        }
        self.spent.file();
        let begins = file_at(self.ctx, file, At::Head)?;
        let begins = read(self.ctx, &begins, 0, size.min(TOLD_APART))?;
        Ok(match std::str::from_utf8(&begins) {
            Ok(text) => !text.contains('\0'),
            Err(cut) => cut.error_len().is_none() && !begins.contains(&0),
        })
    }
}
