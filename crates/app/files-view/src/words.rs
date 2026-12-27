//! Every sentence, label and status word both designs show, once: the
//! desktop's pages (`ui/`) and the phone's screens (`ui/phone/`) word
//! things from here and never type a sentence the other also types.
use std::sync::Arc;

use files_contract::{DiffEntry, DiffKind, EntryRow, NodeRow, Principal, SnapshotRow};
use view::Image;
use view::accounts::Names;
use view::design::{byte_size, date, grouped, plural};

use crate::state::{NoHome, Note, Opened, PREVIEW, Place, ROOT, Seen, name_of, parent_of};
use crate::write::{ListChoice, Naming, Write};
use view::file_preview::Preview;

pub const RESIZE_LIST: &str = "Resize file list";
pub const ZOOM_IN: &str = "Zoom in";
pub const ZOOM_OUT: &str = "Zoom out";
pub const FIT_WIDTH: &str = "Fit width";
pub const DELETE: &str = "Delete";
pub const DELETING: &str = "Deleting";
pub const SLIDE_TO_DELETE: &str = "Slide to delete";
pub const TITLE: &str = "Files";
pub const PLACES: &str = "Places";
pub const HOME: &str = "Home";
pub const SHARED: &str = "Shared";
pub const EVERYTHING: &str = "Everything";
pub const HISTORY: &str = "History";
pub const CHANGES: &str = "Changes";
pub const LATEST: &str = "Latest snapshots";
pub const CHAIN: &str = "the chain";
/// What the desktop's tab list is called to assistive tech.
pub const TABS: &str = "Pages";
/// What a wide desktop's side is called to assistive tech.
/// What a folder's or a file's crumbs are called to assistive tech.
pub const PATH: &str = "Path";
/// What a folder's list of entries is called to assistive tech.
pub fn entries_of(folder: &str) -> String {
    match folder {
        "/" => EVERYTHING.to_owned(),
        folder => format!("In {folder}"),
    }
}

pub fn opened(name: &str) -> String {
    format!("Opened {name}")
}

pub fn plays(name: &str, paused: bool) -> String {
    let verb = match paused {
        true => PLAY,
        false => PAUSE,
    };
    format!("{verb} {name}")
}

pub const SHARED_CAPTION: &str = "Anyone can edit here";
pub const EVERYTHING_CAPTION: &str = "The whole tree";
pub const NO_NAME: &str = "No home: your account has no name in identity";
pub const LIST_SIGNED_OUT: &str = "Sign in to say who can edit it";
pub const SIGNED_OUT: &str = "Sign in to have a home";
pub const FINDING_HOME: &str = "Finding your home";

pub const READING: &str = "Reading";
pub const READING_FOLDER: &str = "Reading the folder";
pub const READING_FILE: &str = "Reading the file";
pub const PLAY: &str = "Play";
pub const PAUSE: &str = "Pause";
pub const VIDEO_UNSUPPORTED: &str = "This device doesn't play videos here yet.";
pub const VIDEO_FAILED: &str = "The video didn't play.";
pub const READING_HISTORY: &str = "Reading the history";
pub const READING_SNAPSHOT: &str = "Reading the snapshot";
pub const READING_PICTURE: &str = "Reading the image";
/// What an image that does not draw says in its place.
pub const NOT_DRAWN: &str = "This image does not draw here.";

/// What the detail pane beside a folder's list says before a file opens.
pub const PICK_A_FILE: &str = "Open a file to see it here.";
/// What the detail pane beside the history says before a snapshot opens.
pub const PICK_A_SNAPSHOT: &str = "Open a snapshot to see what it changed.";

pub const EMPTY_FOLDER: &str = "Nothing here yet";
pub const EMPTY_WRITABLE: &str = "Make a folder or a text file here, or upload files.";
pub const EMPTY_READ_ONLY: &str = "Its writers have put nothing here.";
pub const NO_SNAPSHOTS: &str = "No snapshot yet";
pub const NO_SNAPSHOTS_DETAIL: &str = "The first commit to files makes one.";
pub const MORE: &str = "Show more";
pub const NO_SUCH_SNAPSHOT: &str =
    "Files names no such snapshot: choose a snapshot from the history list";
pub const FIRST_SNAPSHOT: &str = "The first snapshot: everything in it is new.";
pub const NOTHING_CHANGED: &str = "It changed nothing.";
pub const GONE: &str = "Nothing is at this path any more.";
pub const OPEN_ITS_FOLDER: &str = "Open the folder it was in";

pub const NAME_IT: &str = "Name it.";
pub const NOTHING_TO_UPLOAD: &str = "None of these files can be uploaded.";
pub const REPLACES: &str = "Replaces the file there";
/// A second picked file of a name already picked.
pub const PICKED_TWICE: &str = "Picked twice: only the first goes";
/// What stands beside the picked files moved after they were picked.
pub const PICKED_AMONG_OTHERS: &str =
    "This folder changed after you picked, so nothing was uploaded.";
pub const PRESS_TO_UPLOAD: &str =
    "The list says what each file does now: press Upload again to send them.";
/// Something moved between a form's look at it and its commit.
pub const MOVED_AS_SENT: &str =
    "Something here changed at the same moment, so nothing was written.";
pub const PRESS_AGAIN: &str = "Press once more.";
pub const PRESS_TO_DELETE: &str = "Press once more to delete it as it is now.";
/// The folder an upload was picked for left the screen while the
/// picker was open.
pub const FOLDER_LEFT: &str = "The folder closed while you picked: upload again from it.";
/// A form closed while its files went to the network, before its commit.
pub const STOPPED: &str = "Stopped before it was sent: nothing here changed.";
/// The file an edit was written over is gone.
pub const REMOVED_SINCE: &str =
    "Someone removed this file while you were writing. Save puts it back with your text.";
pub const ONE_NAME: &str = "A name has no /: rename it afterwards to move it.";
pub const SAME_PATH: &str = "It is at that path already.";

pub const NAME: &str = "Name";
pub const WHO_WRITES: &str = "Who can edit it";
pub const LISTED: &str = "Names or account numbers, with commas between";
pub const LIST_SOMEONE: &str = "Type who can edit it: names or account numbers.";
pub const AS_ITS_FOLDER_NOTE: &str = "Whoever can edit its folder can edit it.";

pub fn nobody_named(name: &str) -> String {
    format!("No account goes by {name}.")
}

pub fn several_named(name: &str) -> String {
    format!("Several accounts go by {name}: type the number.")
}

pub const NEW_PATH: &str = "New path";
pub const TEXT: &str = "Text";
pub const MESSAGE: &str = "Message in History";
pub const MESSAGE_LEFT: &str = "Says what was done if left empty";
pub const CANCEL: &str = "Cancel";
pub const ACTIONS: &str = "Actions";
pub const OPEN: &str = "Open";
pub const COPY_LINK: &str = "Copy link";
pub const LINK_COPIED: &str = "Link copied";
pub const COPIED: &str = "Copied";
pub const DOWNLOAD: &str = "Download";

pub const SIZE: &str = "Size";
pub const KIND: &str = "Kind";
pub const SHOWN_AS: &str = "Show the page or its code";
pub const SHOW_PREVIEW: &str = "Preview";
pub const EDIT_IN_PAGES: &str = "Edit in Pages";
pub const SHOW_CODE: &str = "Code";
pub const TARGET: &str = "Points to";
pub const SNAPSHOT: &str = "Snapshot";
pub const SNAPSHOT_ID: &str = "snapshot id";
pub const AUTHOR: &str = "By";
pub const TIME: &str = "Time";
pub const BLOCK: &str = "Block";

pub fn author(principal: &Principal, names: &Names) -> String {
    match principal {
        Principal::Account(_) => names.member(principal),
        Principal::Root => CHAIN.into(),
    }
}

/// Who made a snapshot, and when.
pub fn byline(author: String, time_ms: u64) -> String {
    let made = date(time_ms);
    match author.is_empty() {
        true => made,
        false => format!("{author} · {made}"),
    }
}

pub fn list_choice(choice: ListChoice) -> &'static str {
    match choice {
        ListChoice::AsItsFolder => "As its folder",
        ListChoice::OnlyMe => "Only me",
        ListChoice::Listed => "Me and…",
        ListChoice::Anyone => "Anyone",
    }
}

/// Why the reader has no home to open.
pub fn no_home(why: &NoHome) -> String {
    match why {
        NoHome::SignedOut => SIGNED_OUT.into(),
        NoHome::Asking => FINDING_HOME.into(),
        NoHome::Unnamed => NO_NAME.into(),
        NoHome::Refused(refusal) => view::design::sentence(refusal),
    }
}

/// What a snapshot page says in place of its changes: that it is the
/// first, whose whole tree is new, or that it changed nothing; `None`
/// when it lists them.
pub fn changes_note(row: &SnapshotRow, changes: &[DiffEntry]) -> Option<&'static str> {
    match (row.parent, changes.is_empty()) {
        (None, _) => Some(FIRST_SNAPSHOT),
        (Some(_), true) => Some(NOTHING_CHANGED),
        (Some(_), false) => None,
    }
}

/// A place's title, and the caption under it.
pub fn place(place: Place) -> (&'static str, &'static str) {
    match place {
        Place::Shared => (SHARED, SHARED_CAPTION),
        Place::Everything => (EVERYTHING, EVERYTHING_CAPTION),
    }
}

/// What `path` is called wherever Files is named by it, its pane, its list and the sidebar alike: a
/// place Files starts from as its row there says, `home` being the reader's, and anything else by
/// its own name.
pub fn called<'a>(path: &'a str, home: Option<&str>) -> &'a str {
    let starts_from = Place::ALL.into_iter().find(|start| start.path() == path);
    match starts_from {
        _ if home == Some(path) => HOME,
        Some(start) => place(start).0,
        None if path.is_empty() => "",
        None => name_of(path),
    }
}

/// What an empty folder says would fill it.
pub fn empty_folder(writable: bool) -> &'static str {
    match writable {
        true => EMPTY_WRITABLE,
        false => EMPTY_READ_ONLY,
    }
}

/// What a folder's row says under its name: how many entries, how big,
/// or where a link points.
pub fn entry_caption(node: &NodeRow) -> String {
    match node {
        NodeRow::Dir { entries, .. } => plural(*entries, "item", "items"),
        NodeRow::File { size: bytes, .. } => byte_size(*bytes),
        NodeRow::Symlink { target } => format!("→ {target}"),
    }
}

/// What an entry's Size column says: a link has no size of its own.
pub fn entry_size(node: &NodeRow) -> String {
    match node {
        NodeRow::Symlink { .. } => "—".into(),
        node => entry_caption(node),
    }
}

/// What a node holds, in a word: a folder, a link, an image, text, or
/// bytes that are neither; a file by its preview.
pub fn kind(node: &NodeRow, preview: Preview) -> &'static str {
    match (node, preview) {
        (NodeRow::Symlink { .. }, _) => "Link",
        (NodeRow::Dir { .. }, _) => "Folder",
        (_, Preview::Picture) => "Image",
        (_, Preview::Video) => "Video",
        (_, Preview::Spec) => "Screen",
        (_, Preview::Schema) => "Schema",
        (_, Preview::Text | Preview::Page) => "Text",
        (_, Preview::Sound | Preview::File) => "File",
    }
}

/// What a folder's entry holds, in a word, by its name: a listing
/// carries no bytes.
pub fn entry_kind(entry: &EntryRow, seen: Seen) -> &'static str {
    match seen {
        Seen::Sealed => SEALED,
        Seen::InTheOpen | Seen::BelowASeal => kind(
            &entry.node,
            view::file_preview::of_name(name_of(&entry.path)),
        ),
    }
}

pub fn picture(file: &Opened) -> Result<&Arc<Image>, String> {
    match file.picture() {
        Some(picture) => Ok(picture),
        None => Err(READING_PICTURE.to_owned()),
    }
}

/// Why only part of a file shows.
pub fn cut(size: u64) -> String {
    format!(
        "Showing the first {} of {}; a file this large is not edited here.",
        byte_size(PREVIEW),
        byte_size(size)
    )
}

pub fn not_shown(can_be_kept: bool) -> &'static str {
    match can_be_kept {
        true => "Files can't show this kind of file. Download it to open it.",
        false => "Files can't show this kind of file.",
    }
}

/// The snapshot's place in the history.
pub fn snapshot(seq: u64) -> String {
    format!("Snapshot {}", grouped(seq))
}

/// What a write is called on its button or sheet row.
pub fn verb(write: &Write) -> &'static str {
    match write {
        Write::NewFolder { .. } => "New folder",
        Write::NewFile { .. } => "New text file",
        Write::Upload { .. } => "Upload files",
        Write::Edit { .. } => "Edit text",
        Write::Rename { .. } => "Rename or move",
        Write::Remove { .. } => DELETE,
    }
}

/// What a write's button is called aloud: a folder's own stand beside those of the file open from it.
pub fn called_aloud(write: &Write) -> String {
    match write {
        Write::Rename { .. } | Write::Remove { .. } => form_title(write),
        Write::NewFolder { .. }
        | Write::NewFile { .. }
        | Write::Upload { .. }
        | Write::Edit { .. } => verb(write).to_owned(),
    }
}

/// What the button that puts a guard on a path is called aloud, for the same reason.
pub fn guard_aloud(path: &str) -> String {
    format!("{GUARD} {}", name_of(path))
}

/// What the button that copies a path is called aloud, for the same reason.
pub fn copy_aloud(path: &str) -> String {
    format!("Copy path of {}", name_of(path))
}

/// What a write's form is headed by: the write and what it is made on.
pub fn form_title(write: &Write) -> String {
    match write {
        Write::NewFolder { folder } | Write::NewFile { folder } => {
            format!("{} in {}", verb(write), name_of(folder))
        }
        Write::Upload { folder } => format!("Upload to {}", name_of(folder)),
        Write::Edit { path, .. } | Write::Rename { path } | Write::Remove { path, .. } => {
            format!("{} {}", verb(write), name_of(path))
        }
    }
}

pub fn turns(write: &Write) -> [&'static str; 2] {
    match write {
        Write::NewFolder { .. } | Write::NewFile { .. } => ["Create", "Creating"],
        Write::Upload { .. } => ["Upload", "Uploading"],
        Write::Edit { .. } | Write::Rename { .. } => ["Save", "Saving"],
        Write::Remove { .. } => [DELETE, DELETING],
    }
}

pub fn commit(write: &Write, sending: bool, progress: Option<(u64, u64)>) -> String {
    let [rests, goes] = turns(write);
    match (sending, progress) {
        (true, Some((held, all))) if held < all => {
            format!("Sending {} of {}", grouped(held + 1), grouped(all))
        }
        (true, _) => goes.into(),
        (false, _) => rests.into(),
    }
}

/// An upload's commit message: what it sends.
pub fn uploads(names: &[&str]) -> String {
    match names {
        [name] => format!("Upload {name}"),
        names => format!("Upload {}", plural(names.len() as u64, "file", "files")),
    }
}

/// What holds a name something is to go by.
pub fn held_by(node: &NodeRow) -> String {
    let what = match node {
        NodeRow::Dir { .. } => "A folder",
        NodeRow::File { .. } => "A file",
        NodeRow::Symlink { .. } => "A link",
    };
    format!("{what} of this name is here")
}

/// The name a form closed meanwhile was to go by, and what holds it.
pub fn name_taken(name: &str, held_by: &str) -> String {
    format!("Nothing was written to {}: {held_by}", name.trim())
}

/// What a form was opened on, or was to go into, moved or deleted meanwhile.
pub fn not_there(path: &str) -> String {
    format!(
        "{} is not there any more: it was moved, renamed or deleted.",
        name_of(path)
    )
}

/// What a form was to delete, changed meanwhile, and by whom.
pub fn changed_under(who: &str, path: &str) -> String {
    let name = name_of(path);
    format!("{who} changed {name} after you opened this, so it was not deleted.")
}

/// What a form's first field is labelled.
pub fn naming(naming: Naming) -> &'static str {
    match naming {
        Naming::Name => NAME,
        Naming::Path => NEW_PATH,
    }
}

/// What a removal's form says it does.
pub fn removes(path: &str, folder: bool) -> String {
    match folder {
        true => format!("Delete {path} and everything in it?"),
        false => format!("Delete {path}?"),
    }
}

/// What a snapshot changed at a path, in a word.
pub fn diff_kind(kind: DiffKind) -> &'static str {
    match kind {
        DiffKind::Added => "added",
        DiffKind::Removed => "removed",
        DiffKind::Modified => "changed",
    }
}

/// A snapshot's message, or what it is without one.
pub fn message_or_none(message: &str) -> &str {
    match message.trim().is_empty() {
        true => "No message",
        false => message,
    }
}

/// The line over the page.
pub fn note(note: &Note) -> String {
    match note {
        Note::Committed(message) => format!("Done: {message}"),
        Note::GoneAlready(path) => format!("{} was deleted already", name_of(path)),
        Note::Saved(name) => format!("Downloaded {name}"),
        Note::LinkCopied => LINK_COPIED.to_owned(),
        Note::Refused(why) => why.clone(),
    }
}

pub const GUARD: &str = "Limit who can edit";
pub const ANYONE_WRITES: &str = "Anyone";

pub const SEALED: &str = "Sealed";
pub const SEAL_FOLDER: &str = "Seal folder";
pub const SEAL_FOR_GOOD: &str = "Seal for good";
pub const SEALED_FOR_GOOD: &str = "For good: from now on its names and files are encrypted on its readers' devices, and only they open them. It cannot be unsealed.";
pub const SEALED_EMPTY_ONLY: &str =
    "Readers whose devices are not set up yet are added once they are.";
pub const SEARCH_RUNS_ON: &str = "Search runs on";
pub const READING_POLICIES: &str = "Reading your lists";
pub const SEALED_UNPUBLISHED: &str = "This device can't open sealed folders yet";
pub const SEALED_UNPUBLISHED_CAPTION: &str =
    "Set it up once: your key signs this device's sealed-folder key.";
pub const SEALED_SET_UP_VERB: &str = "Set up this device";
pub const PERSONAL_WAITING: &str = "Waiting for the folder key";
pub const PERSONAL_WAITING_CAPTION: &str = "Open Ducktape on a device that has these files.";
pub const PERSONAL_WAITING_OR_START: &str = "Open Ducktape on a device that has your personal files. If you no longer have one, remove those devices in Account, and you can start a new folder here.";
pub const PERSONAL_LOST: &str = "None of your devices can open these files any more";
pub const PERSONAL_LOST_CAPTION: &str = "The devices that held their key are gone. Start a new folder and these files stay here, locked, in case one of those devices comes back.";
pub const PERSONAL_LOST_DELETE: &str = "Delete them and start again";
pub const PERSONAL_DELETE: &str = "Delete these files";
pub const KEEP_AND_START: &str = "Keep files, start a new folder";
pub const STAYS_LOCKED: &str =
    "These files stay here, locked, in case a device that held their key comes back.";
pub const BOTH_OPEN: &str =
    "Both folders open now, each with its own files. Nothing moves between them by itself.";
pub const BESIDE_UNSEEN: &str = "The new folder is not there yet";
pub const SETTINGS_FOLDER: &str = "An app keeps your settings here";
pub const SETTINGS_FOLDER_CAPTION: &str = "They are sealed for your own devices, and the app reads them by itself. There is nothing here to open.";
pub const ANOTHERS_FOLDER: &str = "Sealed for someone's own devices";
pub const ANOTHERS_FOLDER_CAPTION: &str =
    "Only the person who keeps this folder can open what is in it.";
pub const SEALED_WAITING: &str = "Waiting for a reader to add this device";
pub const SEALED_WAITING_CAPTION: &str =
    "Once another reader's device opens this folder, it adds yours.";
pub const SEALED_WAITING_OR_START: &str = "Once another reader's device opens this folder, it adds yours. If all those devices are lost, their owners remove them in Account, and a new folder can be started here.";
pub const SEALED_ADDING_CAPTION: &str =
    "Nothing new is written here until they are. Any reader's device can add them.";
pub const SEALED_ADD_VERB: &str = "Add them";
pub const SEALED_MOVED_AS_SENT: &str =
    "Who may read this folder changed at the same moment, so nothing was written.";
pub const SEALED_BEHIND: &str = "A reader or device left";
pub const SEALED_BEHIND_CAPTION: &str = "Their keys are taken out before anything new is written.";
pub const SEALED_BEHIND_VERB: &str = "Update readers";
pub const SEALED_LOST: &str = "No reader's device can open this folder any more";
pub const SEALED_LOST_CAPTION: &str = "The devices that held its key are gone. Start a new folder for the same people and these files stay here, locked, in case one of those devices comes back.";
pub const SEALED_DELETE: &str = "Delete this folder";
pub const SEALED_DONE: &str = "Sealed the folder";
pub const SEALED_MESSAGE: &str = "A sealed change";
pub const SEALED_FOLDER_ENTRY: &str = "Folder";
pub const SEALED_ITSELF: &str = "Write below a sealed folder, not the folder itself";
pub const SEALED_STAYS: &str = "What is sealed stays in its folder: give a path below it";
pub const SEALED_SET_UP: &str = "Set this device up for sealed folders first";
pub const SEALED_GONE: &str = "This folder is in no sealed folder any more";
pub const SEALED_NO_LINKS: &str = "A sealed folder holds no links and no write lists of its own";
pub const SEALED_NO_BYTES: &str = "A sealed file was sent with no bytes to seal";
pub const SEARCH_SEALED: &str = "Search this folder";
pub const FIND: &str = "Find files by name";
pub const FIND_WHERE: &str = "Where to look";
pub const FIND_EVERYWHERE: &str = "Everywhere";
pub const FOUND: &str = "Found by name";
pub const NOT_NAMED_SO: &str = "Any part of a name finds it: try fewer letters.";
pub const FINDING: &str = "Looking for it";
pub const CLEAR_SEARCH: &str = "Clear search";
pub const SEARCH_SEALED_CAPTION: &str =
    "Searched on this device: names and text are opened only here.";
pub const SEARCH_COMPANY_CAPTION: &str =
    "Searched on your company's node: your words and what it finds travel sealed.";
pub const NO_NODE: &str =
    "No company node reads this folder yet: add your node's account to its readers";
pub const SEARCHING: &str = "Searching";
pub const NODE_UNREACHED: &str = "Your company's node could not be reached";
pub const NODE_GARBLED: &str = "Your company's node answered something that is no search";

pub fn search_caption(company: bool) -> &'static str {
    match company {
        true => SEARCH_COMPANY_CAPTION,
        false => SEARCH_SEALED_CAPTION,
    }
}

pub fn found(hits: usize) -> String {
    format!("{hits} found")
}

pub fn find_in(folder: &str) -> String {
    match folder {
        ROOT => FIND.to_owned(),
        folder => format!("Find in {}", name_of(folder)),
    }
}

pub fn only_in(folder: &str) -> String {
    format!("In {}", name_of(folder))
}

pub fn nothing_named(text: &str) -> String {
    format!("Nothing is named {text}")
}

pub fn not_named_so_in(folder: &str) -> String {
    format!(
        "Not in {} or the folders below it. {FIND_EVERYWHERE} looks in all files.",
        name_of(folder)
    )
}

pub fn found_by_name(hits: usize, goes_on: bool) -> String {
    let more = if goes_on { "+" } else { "" };
    format!("{hits}{more} found")
}

pub fn found_caption(path: &str, node: &NodeRow, seen: Seen) -> String {
    format!("{} · {}", parent_of(path), shown_caption(node, seen))
}

pub fn found_on(hits: usize, goes_on: bool) -> String {
    let more = if goes_on { "+" } else { "" };
    format!("{hits}{more} found by your company's node")
}

pub fn nothing_matches(asked: &str) -> String {
    format!("Nothing here matches {}", asked.trim())
}

pub fn sealed_adding(readers: u64) -> String {
    format!("{} wait to be added", plural(readers, "reader", "readers"))
}

pub fn sealing_title(path: &str) -> String {
    format!("Seal {path}")
}

pub fn open_folder(name: &str) -> String {
    format!("{OPEN} {name}")
}

pub fn started_beside(name: &str) -> String {
    format!("{name} was started while this folder was locked")
}

pub fn kept_beside(name: &str) -> String {
    format!("{name} was started in its place")
}

pub fn seal_role(role: crate::sealing::Role) -> &'static str {
    match role {
        crate::sealing::Role::Read => "Who can read",
        crate::sealing::Role::Recover => "Who can recover it",
        crate::sealing::Role::Audit => "Who sees who opened what",
    }
}

pub fn search_layout(layout: &files_contract::Layout) -> &'static str {
    match layout {
        files_contract::Layout::Company => "Company nodes",
        files_contract::Layout::Shared => "Readers' devices",
    }
}

pub fn shown_caption(node: &NodeRow, seen: Seen) -> String {
    match (node, seen) {
        (NodeRow::Dir { .. }, Seen::Sealed) => SEALED.into(),
        (NodeRow::Dir { .. }, Seen::BelowASeal) => SEALED_FOLDER_ENTRY.into(),
        (node, _) => entry_caption(node),
    }
}

pub fn shown_size(node: &NodeRow, seen: Seen) -> String {
    match (node, seen) {
        (NodeRow::Dir { .. }, Seen::Sealed | Seen::BelowASeal) => "—".into(),
        (node, _) => entry_size(node),
    }
}
