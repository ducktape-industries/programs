//! What the screen is showing and what the reader has typed. Everything the
//! programs speak is folded to rows at render time, so a snapshot carries
//! navigation and drafts, never wire records.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Found};
use view::methods::KeyState;
use view::prelude::*;
use view::{Entity, Paged};

use crate::drafts::{DraftKey, Thing};
use crate::landing::{Landed, Landing};
use crate::queries::Writing;
use crate::words;
use forge_contract::{
    ChangeSummary, CommitInfo, LineComment, NameFault, Query, RefInfo, Reply, RepoCard,
    ReviewDraft, Revision, Settings, Side, Verdict, repo_name_fault,
};
use messaging_trait::Message;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Talk {
    pub(crate) repo: String,
    pub(crate) n: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Forge {
    pub(crate) nav: Nav,
    /// The message of a change's conversation the link that opened this names, which a card shows alone.
    #[serde(default)]
    pub(crate) named: Option<(Talk, u64)>,
    #[serde(default)]
    pub(crate) in_a_card: bool,
    /// Whether the host has said what frames this. Until it has, nothing is read or drawn: the whole
    /// screen would take all the height a card may have and give it back.
    #[serde(default)]
    pub(crate) framing_heard: bool,
    #[serde(skip)]
    pub(crate) card: view::CardOpens,
    pub(crate) session: Session,
    /// The program that keeps the network's files, for the link to a check's log.
    #[serde(default)]
    pub(crate) files: view::Seat,
    #[serde(default)]
    pub(crate) talks: view::Seat,
    #[serde(default)]
    pub(crate) published: view::Published,
    /// Why who reads is not known, until the host hands a session.
    #[serde(skip)]
    pub(crate) session_unread: Option<String>,
    #[serde(skip)]
    pub(crate) key: Option<KeyState>,
    pub(crate) whose: view::Whose,
    pub(crate) filter: Filter,
    pub(crate) search: TextField,
    pub(crate) change_search: TextField,
    pub(crate) tree_search: TextField,
    #[serde(default)]
    pub(crate) reviews: BTreeMap<DraftKey, ReviewSession>,
    pub(crate) viewed: BTreeSet<String>,
    #[serde(default)]
    pub(crate) new_repos: BTreeMap<Option<u64>, NewRepo>,
    #[serde(default)]
    pub(crate) forms: BTreeMap<DraftKey, ChangeForm>,
    #[serde(default)]
    pub(crate) settings_forms: BTreeMap<String, SettingsForm>,
    #[serde(default)]
    pub(crate) replies: BTreeMap<DraftKey, TextField>,
    #[serde(default)]
    pub(crate) records: view::unsent::Records,
    pub(crate) notice: String,
    #[serde(skip)]
    pub(crate) fences: fence_view::Fences,
    #[serde(skip)]
    pub(crate) on_page: OnPage,
    #[serde(skip)]
    pub(crate) hangs_at: BTreeMap<&'static str, (f32, f32)>,
    #[serde(skip)]
    pub(crate) stands: Nav,
    #[serde(skip)]
    pub(crate) telling: crate::unseen::Telling,
    #[serde(skip)]
    pub(crate) left: Nav,
    #[serde(skip)]
    pub(crate) turned: design::KeysOwed<crate::turned::Turned>,
    #[serde(skip)]
    pub(crate) choosing: bool,
    #[serde(skip)]
    pub(crate) visits: view::Visits,
    #[serde(skip)]
    pub(crate) stepped: bool,
    #[serde(skip)]
    pub(crate) settled: Option<(String, usize)>,
    #[serde(skip)]
    pub(crate) badge: Option<i64>,
    pub(crate) layout: Layout,
    #[serde(default)]
    pub(crate) editors: BTreeMap<String, Entity<crate::editor::Editor>>,
    #[serde(skip)]
    pub(crate) data: BTreeMap<Query, Reread<Rc<Reply>>>,
    /// A reply that landed with its first page, once the rest of it is read.
    #[serde(skip)]
    pub(crate) whole: BTreeMap<Query, Reread<Rc<Reply>>>,
    #[serde(skip)]
    pub(crate) logs: BTreeMap<Query, Paged<CommitInfo, Forge>>,
    #[serde(skip)]
    pub(crate) cards: BTreeMap<Query, Paged<RepoCard, Forge>>,
    #[serde(skip)]
    pub(crate) refs: BTreeMap<Query, Paged<RefInfo, Forge>>,
    #[serde(skip)]
    pub(crate) changes: BTreeMap<Query, Paged<ChangeSummary, Forge>>,
    #[serde(skip)]
    pub(crate) accounts: Accounts,
    #[serde(skip)]
    pub(crate) people: Found,
    #[serde(skip)]
    pub(crate) writers: BTreeMap<String, Reread<Writing>>,
    #[serde(skip)]
    pub(crate) messages: BTreeMap<Talk, Paged<Message, Forge>>,
    #[serde(skip)]
    pub(crate) landings: u64,
    #[serde(skip)]
    pub(crate) pending: Vec<Pending>,
    #[serde(skip)]
    pub(crate) diff_scroll: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) log_scroll: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) talk_scroll: ScrollHandle,
    #[serde(skip)]
    pub(crate) opening: design::Opening<Query>,
    #[serde(skip)]
    pub(crate) line: crate::line::Line,
    #[serde(skip)]
    pub(crate) merges: design::Moves<String, forge_contract::ChangeState>,
    #[serde(skip)]
    pub(crate) tree_scroll: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) files_scroll: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) counting: crate::ui::counts::Counting,
    #[serde(skip)]
    pub(crate) refs_scroll: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) changes_scroll: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) strip_scroll: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) next_pending: u64,
    #[serde(skip)]
    pub(crate) closing: Option<String>,
    #[serde(skip)]
    pub(crate) close_sent: Option<u64>,
    #[serde(default)]
    pub(crate) slid: design::Slid,
    #[serde(skip)]
    pub(crate) checks: design::Moves<String, Option<design::Step>>,
    #[serde(skip)]
    pub(crate) touch: bool,
    #[serde(skip)]
    pub(crate) refs_tags: bool,
    #[serde(skip)]
    pub(crate) wrap: bool,
    #[serde(skip)]
    pub(crate) source: bool,
    #[serde(skip)]
    pub(crate) schema_folds: schema_view::Folds,
    #[serde(skip)]
    pub(crate) lines: crate::ui::phone::Block,
    #[serde(skip)]
    pub(crate) people_search: TextField,
    #[serde(skip)]
    pub(crate) blob_cache: crate::blob::BlobCache,
    #[serde(skip)]
    pub(crate) code_sources: crate::sources::CodeSources,
    #[serde(skip)]
    pub(crate) moments: crate::moments::Moments,
    #[serde(skip)]
    pub(crate) diff_cache: crate::ui::diff::DiffCache,
    #[serde(skip)]
    pub(crate) repo_policy: policy_view::Held,
    #[serde(skip)]
    pub(crate) change_policy: policy_view::Held,
    #[serde(skip)]
    pub(crate) settings_policy: policy_view::Held,
    #[serde(skip)]
    pub(crate) ci: crate::ci::Ci,
    #[serde(skip)]
    pub(crate) via: crate::via::Via,
    #[serde(skip)]
    pub(crate) linked: crate::labels::Linked,
}

/// What the reader has open or walked to on the page they are on: a step drops it whole.
#[derive(Default)]
pub(crate) struct OnPage {
    /// Why a link opened nothing, where no page of its own says it: there until the reader goes on.
    pub(crate) lost_link: String,
    pub(crate) answers: design::Answers,
    pub(crate) dropdown: Option<Dropdown>,
    pub(crate) sheet: Option<Sheet>,
    pub(crate) details: bool,
    pub(crate) reveal: Option<Vec<u8>>,
    /// The message id of a reply that landed and is not among the lines read yet.
    pub(crate) posted: Option<String>,
    pub(crate) landing: Option<Landing>,
    pub(crate) landed: Option<Landed>,
    pub(crate) answers_to: BTreeMap<u64, Paged<Message, Forge>>,
    pub(crate) repos_cursor: Option<(String, usize)>,
    pub(crate) diff_cursor: Option<(usize, usize)>,
    pub(crate) rail_cursor: Option<String>,
    pub(crate) list_cursor: Option<(&'static str, usize, usize)>,
    pub(crate) stood: Option<(&'static str, usize)>,
    pub(crate) people: design::Stand,
    pub(crate) comments: design::Stand,
    pub(crate) tree_walked: bool,
    pub(crate) tab_cursor: Option<RepoTab>,
    pub(crate) change_tab_cursor: Option<ChangeTab>,
    pub(crate) tall: crate::list::Tall,
}

/// A dropdown standing open: where it hangs, what its filter says and the row the arrows are on.
#[derive(Default)]
pub(crate) struct Dropdown {
    pub(crate) menu: Menu,
    pub(crate) at: (f32, f32),
    pub(crate) cursor: Option<usize>,
    pub(crate) search: TextField,
    pub(crate) tags: bool,
    pub(crate) scroll: UniformListScrollHandle,
}

/// The lines of a file a link named; scrolled to as that link opens it, and not as Back returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Marked {
    pub path: Vec<u8>,
    pub first: usize,
    pub last: usize,
    #[serde(skip)]
    pub reveals: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Nav {
    pub repo: Option<String>,
    pub tab: RepoTab,
    /// the picked ref, a full name such as `refs/heads/main`
    pub rev: Option<Vec<u8>>,
    /// the directories the code tree has open, by full path
    pub expanded: BTreeSet<Vec<u8>>,
    /// the tree row the keyboard is on (a file or a directory)
    pub cursor: Option<Vec<u8>>,
    /// the open file: its path and blob oid
    pub blob: Option<(Vec<u8>, String)>,
    /// the folder the phone's Code tab shows on a page of its own, by
    /// full path, each of its levels a page of the stack ([`Nav::pages`],
    /// Expo `code/[...path].tsx`); the desktop opens folders in place
    /// (`expanded`)
    pub folder: Option<Vec<u8>>,
    /// a file a link or a place named, opened once its folder's tree lands
    pub goto: Option<Vec<u8>>,
    /// a path a link named that the browsed ref does not hold: the
    /// phone's Code tab says so on a page of its own (Expo
    /// `code/[...path].tsx`), the desktop over its page ([`OnPage::lost_link`])
    #[serde(skip)]
    pub missing: Option<Vec<u8>>,
    pub linked: Option<Vec<String>>,
    pub gone: Option<(String, String)>,
    pub marked: Option<Marked>,
    pub commit: Option<String>,
    pub change: Option<u64>,
    pub change_tab: ChangeTab,
    /// single-file mode in the change's diff
    pub diff_path: Option<Vec<u8>>,
    /// the phone's All files page: every file of the change's diff on
    /// one page (Expo `diff.tsx` without a path); the desktop's Files tab
    /// shows them all in place
    pub all_files: bool,
    pub dock: Option<Dock>,
}

impl Nav {
    /// The page alone, whatever is folded open, walked to or narrowed to on it.
    pub fn page(&self) -> Self {
        Self {
            cursor: None,
            expanded: BTreeSet::new(),
            diff_path: None,
            all_files: false,
            dock: None,
            ..self.clone()
        }
    }

    /// The page on top as the window's history knows it. The tab it stands on, the branch its code is
    /// read at and the folders open in its tree are how it stands ([`Nav::place`]).
    pub fn named(&self) -> Self {
        let of_repo = Self {
            repo: self.repo.clone(),
            ..Self::default()
        };
        let of_change = Self {
            change: self.change,
            ..of_repo.clone()
        };
        match self.pages().last().copied().unwrap_or(Page::Repos) {
            Page::Repos => Self::default(),
            Page::Repo => of_repo,
            Page::Change => of_change,
            Page::File => Self {
                change_tab: ChangeTab::Files,
                diff_path: self.diff_path.clone(),
                all_files: self.all_files,
                ..of_change
            },
            Page::Commit if self.change.is_some() => Self {
                change_tab: ChangeTab::Commits,
                commit: self.commit.clone(),
                ..of_change
            },
            Page::Commit => Self {
                tab: RepoTab::Commits,
                commit: self.commit.clone(),
                ..of_repo
            },
            Page::Folder | Page::Blob | Page::Missing | Page::Landing => {
                let place = self.place();
                Self {
                    tab: RepoTab::Code,
                    rev: place.rev,
                    folder: place.folder,
                    goto: place.goto,
                    marked: place.marked,
                    linked: place.linked,
                    gone: place.gone,
                    ..of_repo
                }
            }
        }
    }

    /// What a return opens the page by: the open file by its path alone, as the one going there, since
    /// the version it stands at is forge's to say when Back returns.
    pub fn place(&self) -> Self {
        let open = self.blob.as_ref().map(|(path, _)| path);
        let file = self.goto.as_ref().or(open).or(self.missing.as_ref());
        let is_of_the_file = |mark: &&Marked| file == Some(&mark.path);
        Self {
            goto: file.cloned(),
            marked: self.marked.as_ref().filter(is_of_the_file).cloned(),
            blob: None,
            missing: None,
            cursor: None,
            dock: None,
            ..self.clone()
        }
    }

    pub fn close_file(&mut self) {
        self.goto = None;
        self.blob = None;
        self.missing = None;
        self.marked = None;
    }

    pub fn revision(&self, head: &[u8]) -> Revision {
        let rev = self.rev.clone().unwrap_or_else(|| head.to_vec());
        match rev.starts_with(b"refs/") {
            true => Revision::Ref(rev),
            false => Revision::Oid(String::from_utf8_lossy(&rev).into_owned()),
        }
    }

    /// The page stack this record projects to, root first: `Nav` is the one
    /// route model (every screen reads it, a snapshot restores it), so the
    /// stack is derived from it each render rather than kept beside it. The
    /// phone shows the top page alone and Back pops one level
    /// ([`Forge::back`](crate::Forge::back)); the desktop docks the same
    /// pages as panes.
    pub fn pages(&self) -> Vec<Page> {
        let mut pages = vec![Page::Repos];
        if self.repo.is_none() {
            return pages;
        }
        pages.push(Page::Repo);
        if self.change.is_some() {
            pages.push(Page::Change);
            match self.change_tab {
                ChangeTab::Files if self.diff_path.is_some() || self.all_files => {
                    pages.push(Page::File)
                }
                ChangeTab::Commits if self.commit.is_some() => pages.push(Page::Commit),
                _ => {}
            }
            return pages;
        }
        match self.tab {
            RepoTab::Code => {
                let levels = self
                    .folder
                    .as_ref()
                    .map_or(0, |path| path.split(|byte| *byte == b'/').count());
                pages.extend(std::iter::repeat_n(Page::Folder, levels));
                let lost = self.missing.is_some() || self.gone.is_some();
                let landing = self.goto.is_some() || self.linked.is_some();
                if self.blob.is_some() {
                    pages.push(Page::Blob);
                } else if lost {
                    pages.push(Page::Missing);
                } else if landing {
                    pages.push(Page::Landing);
                }
            }
            RepoTab::Commits if self.commit.is_some() => pages.push(Page::Commit),
            _ => {}
        }
        pages
    }

    /// `0` at the repositories: how many pages Back has to pop.
    pub fn depth(&self) -> usize {
        self.pages().len() - 1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Repos,
    Repo,
    Change,
    File,
    Commit,
    Folder,
    Blob,
    Missing,
    Landing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Overlay {
    Menu(Menu),
    Sheet(Sheet),
    NewRepository,
    FinishReview,
    Policy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sheet {
    About,
    ChangeActions,
    Grant,
    Reviewers,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum RepoTab {
    #[default]
    Readme,
    Code,
    Commits,
    Changes,
    Refs,
    Settings,
}

impl RepoTab {
    pub const ALL: [Self; 6] = [
        Self::Readme,
        Self::Code,
        Self::Commits,
        Self::Changes,
        Self::Refs,
        Self::Settings,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Readme => "README",
            Self::Code => say!(code),
            Self::Commits => say!(commits),
            Self::Changes => say!(changes),
            Self::Refs => say!(refs),
            Self::Settings => say!(settings),
        }
    }
    pub fn slug(self) -> &'static str {
        match self {
            Self::Readme => "readme",
            Self::Code => "code",
            Self::Commits => "commits",
            Self::Changes => "changes",
            Self::Refs => "refs",
            Self::Settings => "settings",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ChangeTab {
    #[default]
    Conversation,
    Commits,
    Files,
}

impl ChangeTab {
    pub const ALL: [Self; 3] = [Self::Conversation, Self::Commits, Self::Files];
    pub fn label(self) -> &'static str {
        match self {
            Self::Conversation => say!(conversation),
            Self::Commits => say!(commits),
            Self::Files => say!(files),
        }
    }
    pub fn slug(self) -> &'static str {
        match self {
            Self::Conversation => "conversation",
            Self::Commits => "commits",
            Self::Files => "files",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Dock {
    About,
}

impl Dock {
    pub fn label(self) -> &'static str {
        match self {
            Self::About => say!(about),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Menu {
    #[default]
    Ref,
    Head,
    Source,
    Target,
}

impl Menu {
    /// The element that opens it; its list is `{key}-menu`, its filter
    /// box `{key}-filter`.
    pub fn key(self) -> &'static str {
        match self {
            Menu::Ref => "forge-ref-picker",
            Menu::Head => "forge-settings-head",
            Menu::Source => "forge-change-from",
            Menu::Target => "forge-change-into",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Filter {
    Judgment,
    #[default]
    Open,
    Merged,
    Closed,
    Authored,
    Involves,
}

impl Filter {
    pub fn label(self) -> &'static str {
        match self {
            Self::Judgment => say!(needs_my_judgment),
            Self::Open => say!(open),
            Self::Merged => say!(merged),
            Self::Closed => say!(closed),
            Self::Authored => say!(authored_by_me),
            Self::Involves => say!(involves_me),
        }
    }
    pub fn slug(self) -> &'static str {
        match self {
            Self::Judgment => "judgment",
            Self::Open => "open",
            Self::Merged => "merged",
            Self::Closed => "closed",
            Self::Authored => "authored",
            Self::Involves => "involves",
        }
    }
}

pub(crate) type Anchor = (Vec<u8>, bool, u64);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct ReviewSession {
    pub commit: String,
    pub base: Option<String>,
    pub comments: Vec<PendingComment>,
    /// the anchor whose composer is open
    pub open: Option<PendingComment>,
    /// what the review says overall, multi-line
    pub body: TextField,
    /// the verdict picked in the finish panel; none picked is a comment
    #[serde(skip)]
    pub verdict: Option<Verdict>,
    pub finishing: bool,
    /// why finishing it was refused before it was sent; each design words
    /// it
    pub refused: Option<ReviewRefusal>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ReviewRefusal {
    EmptyComment,
}

impl ReviewSession {
    pub fn picked(&self) -> Verdict {
        self.verdict.unwrap_or(Verdict::Comment)
    }

    pub fn needs_words(&self) -> bool {
        self.picked() == Verdict::Comment && self.comments.is_empty()
    }

    pub fn says_nothing(&self) -> bool {
        self.needs_words() && self.body.is_blank()
    }

    /// One draft per anchor: re-staging the same line replaces it.
    pub fn stage(&mut self, comment: PendingComment) {
        match self
            .comments
            .iter_mut()
            .find(|staged| staged.anchors(&comment))
        {
            Some(staged) => *staged = comment,
            None => self.comments.push(comment),
        }
    }
    pub fn staged(&self, path: &[u8], new_side: bool, line: u64) -> Option<&PendingComment> {
        self.comments
            .iter()
            .find(|c| c.path == path && c.new_side == new_side && c.line == line)
    }
    pub fn line_comments(&self) -> Vec<LineComment> {
        self.comments
            .iter()
            .map(|c| LineComment {
                path: c.path.clone(),
                side: if c.new_side { Side::New } else { Side::Old },
                line: c.line,
                body: c.body.text().clone(),
            })
            .collect()
    }
    pub fn emptied_by(&mut self, sent: &ReviewDraft) -> bool {
        let written = self.line_comments();
        let mut written = written.iter();
        (self.comments)
            .retain(|_| (written.next()).is_none_or(|line| !sent.comments.contains(line)));
        if self.body.text() == sent.body {
            self.body.reset("");
        }
        self.comments.is_empty() & self.open.is_none() & self.body.is_blank()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PendingComment {
    pub path: Vec<u8>,
    pub new_side: bool,
    pub line: u64,
    pub body: TextField,
}

impl ReviewSession {
    pub(crate) fn is_written(&self) -> bool {
        let is_open = self.open.as_ref().is_some_and(|open| !open.body.is_blank());
        !self.comments.is_empty() | is_open | !self.body.is_blank()
    }

    fn with_fields(&self, of: fn(&TextField) -> TextField) -> Self {
        let comment = |comment: &PendingComment| PendingComment {
            body: of(&comment.body),
            ..comment.clone()
        };
        Self {
            comments: self.comments.iter().map(comment).collect(),
            open: self.open.as_ref().map(comment),
            body: of(&self.body),
            ..self.clone()
        }
    }

    pub(crate) fn still(&self) -> Self {
        Self {
            verdict: None,
            finishing: false,
            refused: None,
            ..self.with_fields(TextField::still)
        }
    }

    pub(crate) fn fresh(&self) -> Self {
        self.with_fields(TextField::fresh)
    }
}

impl PendingComment {
    pub fn anchors(&self, other: &Self) -> bool {
        self.path == other.path && self.new_side == other.new_side && self.line == other.line
    }
    pub fn anchor(&self) -> String {
        format!(
            "{}:{} ({})",
            String::from_utf8_lossy(&self.path),
            self.line,
            if self.new_side { "new" } else { "old" }
        )
    }
}

pub(crate) fn verdict_label(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Approve => say!(approve),
        Verdict::RequestChanges => say!(request_changes),
        Verdict::Comment => say!(comment),
    }
}

pub(crate) fn verdict_verb(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Approve => say!(approved),
        Verdict::RequestChanges => say!(requested_changes),
        Verdict::Comment => say!(commented),
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct ChangeForm {
    pub repo: String,
    /// `Some(n)` edits that change instead of opening a new one
    pub edit: Option<u64>,
    pub from: Vec<u8>,
    pub into: Vec<u8>,
    pub title: TextField,
    /// the multi-line body, as the host's editor holds it
    pub body: TextField,
    pub reviewers: Vec<forge_contract::Principal>,
    pub error: String,
    /// the op it went out as, until that is answered
    #[serde(skip)]
    pub sent: Option<u64>,
    /// closed while it was out: opening it again takes it up
    #[serde(default)]
    pub away: bool,
    /// taken up from its record, so written in though its fields are new
    #[serde(default)]
    pub kept: bool,
    /// what an edit started from
    #[serde(default)]
    pub began: Option<Said>,
}

/// What a change says of itself, and whom it asks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Said {
    pub title: String,
    pub body: String,
    pub reviewers: Vec<forge_contract::Principal>,
}

impl Said {
    pub(crate) fn of(change: &forge_contract::Change) -> Self {
        Self {
            title: change.title.clone(),
            body: change.body.clone(),
            reviewers: change.reviewers.clone(),
        }
    }
}

impl ChangeForm {
    pub(crate) fn says(&self) -> Said {
        Said {
            title: self.title.text(),
            body: self.body.text(),
            reviewers: self.reviewers.clone(),
        }
    }

    pub(crate) fn is_written(&self) -> bool {
        let is_typed = self.kept | self.title.is_typed() | self.body.is_typed();
        let is_blank = self.edit.is_none() & self.title.is_blank() & self.body.is_blank();
        is_typed & !is_blank
    }

    pub(crate) fn still(&self) -> Self {
        Self {
            title: self.title.still(),
            body: self.body.still(),
            error: String::new(),
            sent: None,
            away: false,
            kept: true,
            ..self.clone()
        }
    }

    pub(crate) fn fresh(&self) -> Self {
        Self {
            title: self.title.fresh(),
            body: self.body.fresh(),
            ..self.clone()
        }
    }

    pub(crate) fn sending_as(&self) -> String {
        match self.edit {
            Some(_) => say!(saving_change).to_owned(),
            None => say!(opening_title, title = self.title.text().trim()),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct NewRepo {
    pub name: TextField,
    /// SHA-256 unless SHA-1 is picked (to push an existing git project)
    pub sha1: bool,
    #[serde(default)]
    pub is_asked: bool,
    /// the op it went out as, until that is answered
    #[serde(skip)]
    pub sent: Option<u64>,
    /// closed while it was out: opening it again takes it up
    #[serde(default)]
    pub away: bool,
}

impl NewRepo {
    pub(crate) fn problem(&self) -> Option<String> {
        let fault = repo_name_fault(self.name.text().trim())?;
        let may_be_unfinished = matches!(
            fault,
            NameFault::Empty | NameFault::EndsInGit | NameFault::Character('~')
        );
        let says = self.is_asked | !may_be_unfinished;
        says.then(|| words::name_fault(fault))
    }
}

/// The desktop's settings of one repository: only what the reader changed and has not saved.
/// The rest is drawn and sent as forge last answered it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SettingsForm {
    pub head: Option<Vec<u8>>,
    pub allow_force: Option<bool>,
    pub allow_delete: Option<bool>,
    pub grant: TextField,
}

impl SettingsForm {
    pub(crate) fn over(&self, saved: &Settings) -> Settings {
        let mut asked = saved.clone();
        if let Some(head) = &self.head {
            asked.head = head.clone();
        }
        asked.allow_force = self.allow_force.unwrap_or(saved.allow_force);
        asked.allow_delete = self.allow_delete.unwrap_or(saved.allow_delete);
        asked
    }

    /// Keeps of `asked` what forge does not say already.
    pub(crate) fn ask(&mut self, asked: Settings, saved: &Settings) {
        self.head = (asked.head != saved.head).then_some(asked.head);
        let differs = |asked: bool, saved: bool| (asked != saved).then_some(asked);
        self.allow_force = differs(asked.allow_force, saved.allow_force);
        self.allow_delete = differs(asked.allow_delete, saved.allow_delete);
    }

    pub(crate) fn changes_a_setting(&self) -> bool {
        self.head.is_some() | self.allow_force.is_some() | self.allow_delete.is_some()
    }

    pub(crate) fn is_written(&self) -> bool {
        self.changes_a_setting() | !self.grant.is_blank()
    }

    pub(crate) fn sought(&self) -> Option<String> {
        let typed = self.grant.text();
        let typed = typed.trim();
        let named = !typed.is_empty() && forge_contract::Principal::parse(typed).is_none();
        named.then(|| typed.to_owned())
    }
}

/// The screen a write shows on until it is answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    Repos,
    /// a repository's changes
    Changes(String),
    /// a repository's settings
    Settings(String),
    /// a change, by its [`change_key`]
    Change(String),
    /// the reply box under a change
    Reply(String),
}

impl std::fmt::Display for Scope {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Repos => write!(out, "repos"),
            Self::Changes(_) => write!(out, "changes"),
            Self::Settings(_) => write!(out, "settings"),
            Self::Change(change) => write!(out, "{change}"),
            Self::Reply(change) => write!(out, "{change}/reply"),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Pending {
    pub id: u64,
    /// who sent it: it is shown and told to nobody else
    pub by: Option<u64>,
    pub scope: Scope,
    pub label: String,
    pub progress: Progress,
    /// the draft it carries
    pub of: Option<Thing>,
    pub posts: Option<Posting>,
}

/// The words of a reply as they went out, and the id their line in the conversation is known by.
#[derive(Clone, Debug)]
pub(crate) struct Posting {
    pub message_id: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    Submitting,
    /// it did not land, and why
    Refused(String),
    /// whether it landed cannot be told: no answer came, or it was sent from a pane that is no
    /// longer here
    Unanswered,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Layout {
    /// the repositories rail
    pub tree: f32,
    /// the Code tab's file tree
    pub files: f32,
    pub tree_open: bool,
    pub dock_open: bool,
    /// the open file's outline beside its lines
    pub outline: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            tree: 220.,
            files: 300.,
            tree_open: false,
            dock_open: false,
            outline: false,
        }
    }
}

const TREE_MIN: f32 = 160.;
const TREE_MAX: f32 = 480.;
const FILES_MIN: f32 = 180.;
const FILES_MAX: f32 = 640.;
const NARROW_BELOW: Pixels = px(880.);

impl Layout {
    pub fn tree_held(&self) -> view::design::Held {
        view::design::Held::before(self.tree, TREE_MIN, TREE_MAX)
    }
    pub fn files_held(&self) -> view::design::Held {
        view::design::Held::before(self.files, FILES_MIN, FILES_MAX)
    }
}

/// Whether the side panes fold into toggles, in the pane as it is laid out now.
pub(crate) fn is_narrow(cx: &App) -> bool {
    cx.measure(|size| size.width < NARROW_BELOW)
}

pub(crate) fn change_key(repo: &str, n: u64) -> String {
    format!("{repo}#{n}")
}
