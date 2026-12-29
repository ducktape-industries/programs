//! What links_inside answers: the files whose text holds what is asked, each repository read through as
//! its default branch has it, the one written to last first. One that holds more text than is left to
//! read, or that forge can't read to its end, is named as not read.
use ::program::{Error, QueryCtx, invalid};
use gitcore::{Mode, Objects, Oid};
use store::found::{FoundBy, FoundLink, Held, Inside, LinksInside, READ_THROUGH};
use words::{Budget, Sought};

use crate::Bounds;
use crate::links::code_path;
use crate::objects::{ObjectStore, object_not_held};
use crate::reads::Reading;
use crate::state::{ACTIVITY, load_ref, load_repo, repo_hash};

const REPOSITORIES: usize = 50;
const NAMED_AT_MOST: usize = 3;
// What looking for several texts in a byte of one costs, at the prices `words` measured.
const BYTE_LOOKED_THROUGH: u64 = 600;

struct Text {
    path: String,
    id: Oid,
    size: u64,
}

/// The files of one commit that may hold text, as long as they fit in what is left to read.
struct Texts<'r, 'a> {
    r: &'r Reading<'a>,
    left: u64,
    files: Vec<Text>,
}

struct Look<'a> {
    ctx: &'a QueryCtx,
    bounds: &'a Bounds,
    store: ObjectStore<'a>,
    ask: &'a LinksInside,
    sought: Sought,
    left: u64,
    inside: Inside,
}

pub(crate) fn links(ctx: &QueryCtx, bounds: &Bounds, ask: &LinksInside) -> Result<Inside, Error> {
    let mut look = Look {
        ctx,
        bounds,
        store: ObjectStore::querying(ctx, bounds, bounds.tree_walk).without_a_page(),
        ask,
        sought: Sought::of(&ask.texts).map_err(invalid)?,
        left: READ_THROUGH,
        inside: Inside {
            found: vec![Held::default(); ask.texts.len()],
            unread: None,
        },
    };
    let newest = ACTIVITY.prefix_of(&()).limit(REPOSITORIES as u64 + 1);
    let newest = ACTIVITY.scan(ctx, newest)?;
    let mut unread = Vec::new();
    for (_, repo) in newest.iter().take(REPOSITORIES) {
        let was_read = look.repository(repo).unwrap_or(false);
        if !was_read {
            unread.push(repo.as_str());
        }
    }
    let has_more = newest.len() > REPOSITORIES;
    look.inside.unread = not_read(&unread, has_more);
    Ok(look.inside)
}

fn not_read(repos: &[&str], has_more: bool) -> Option<String> {
    let named = &repos[..repos.len().min(NAMED_AT_MOST)];
    let more = match (repos.len() - named.len(), has_more) {
        (0, false) => String::new(),
        (more, false) => format!(" and {more} more"),
        (_, true) => " and more".to_owned(),
    };
    let all_was_read = named.is_empty() && !has_more;
    (!all_was_read).then(|| {
        format!(
            "one look reads about 1 MiB of what repositories hold, and did not read {}{more}. The \
             tool forge_grep reads one of any size, a page at a time",
            named.join(", ")
        )
    })
}

impl Look<'_> {
    /// Whether the repository was read to its end.
    fn repository(&mut self, repo: &str) -> Result<bool, Error> {
        let row = load_repo(self.ctx, repo)?;
        let r = Reading {
            store: self.store.clone(),
            hash: repo_hash(&row),
            bounds: self.bounds,
        };
        let Some(head) = load_ref(self.ctx, repo, &row.settings.head, r.hash)? else {
            return Ok(true);
        };
        let commit = r.commit_id(head)?.to_hex();
        let mut texts = Texts {
            r: &r,
            left: self.left,
            files: Vec::new(),
        };
        let fits = texts.folder(&r.tree_id(&commit)?, "")?;
        if !fits {
            return Ok(false);
        }
        self.left = texts.left;
        let mut found = Vec::new();
        for Text { path, id, size } in texts.files {
            let affords = r.store.affords(BYTE_LOOKED_THROUGH.saturating_mul(size));
            if !affords {
                return Ok(false);
            }
            let object = r.result(r.store.get(&id))?;
            let body = object.ok_or_else(|| object_not_held(id))?.body;
            let Ok(said) = String::from_utf8(body) else {
                continue;
            };
            if said.contains('\0') {
                continue;
            }
            let left = r.store.fuel_left();
            let budget = &mut Budget::of(left);
            let lines = self.sought.held_by(&said, budget);
            r.store.worked(left - budget.left());
            if budget.is_spent() {
                return Ok(false);
            }
            for line in lines {
                let steps = code_path(repo, &commit, &path, line.number);
                let steps: Vec<&str> = steps.iter().map(String::as_str).collect();
                let Some(address) = ducklink::path(&self.ctx.env().program, &steps) else {
                    continue;
                };
                let link = FoundLink {
                    address,
                    name: line.says,
                    beside: format!("{repo} · {path}"),
                    by: FoundBy::Words,
                };
                found.push((line.text, link));
            }
        }
        for (text, link) in found {
            self.inside.found_in(self.ask, text, link);
        }
        Ok(true)
    }
}

impl Texts<'_, '_> {
    /// Whether all of the folder fits.
    fn folder(&mut self, tree: &Oid, base: &str) -> Result<bool, Error> {
        for entry in self.r.tree(tree)?.entries {
            let Ok(name) = String::from_utf8(entry.name) else {
                continue;
            };
            let path = match base {
                "" => name.clone(),
                base => format!("{base}/{name}"),
            };
            let fits = match entry.mode {
                Mode::Directory => self.folder(&entry.id, &path)?,
                Mode::Regular | Mode::Executable => self.file(&name, path, entry.id)?,
                Mode::Symlink | Mode::Gitlink => true,
            };
            if !fits {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn file(&mut self, name: &str, path: String, id: Oid) -> Result<bool, Error> {
        let is_no_text = file_type::holds_text(name) == Some(false);
        if is_no_text {
            return Ok(true);
        }
        let size = self.r.result(self.r.store.header(&id))?.len;
        let Some(left) = self.left.checked_sub(size) else {
            return Ok(false);
        };
        self.left = left;
        if size > 0 {
            self.files.push(Text { path, id, size });
        }
        Ok(true)
    }
}
