//! Every sentence, label and status word both designs show, once: the
//! desktop's pages (`ui/`) and the phone's screens (`ui/phone/`) word
//! things from here and never type a sentence the other also types.
use files_contract::{DiffEntry, DiffKind, EntryRow, NodeRow, Principal, SnapshotRow};
use view::accounts::Names;
use view::design::{byte_size, date};

use crate::state::{NoHome, Note, PREVIEW, Place, ROOT, Seen, name_of, parent_of};
use crate::write::{ListChoice, Naming, Thing, Write};
use view::file_preview::Preview;

/// What a folder's list of entries is called to assistive tech.
pub fn entries_of(folder: &str) -> String {
    match folder {
        "/" => say!(everything).to_owned(),
        folder => say!(in_folder, folder),
    }
}

pub fn opened(name: &str) -> String {
    say!(opened_name, name)
}

pub fn plays(name: &str, paused: bool) -> String {
    let verb = match paused {
        true => say!(play),
        false => say!(pause),
    };
    format!("{verb} {name}")
}

pub fn nobody_named(name: &str) -> String {
    say!(no_account_goes_by_name, name)
}

pub fn several_named(name: &str) -> String {
    say!(several_accounts_go_by_name, name)
}

pub fn author(principal: &Principal, names: &Names) -> String {
    match principal {
        Principal::Account(_) => names.member(principal),
        Principal::Root => say!(chain).into(),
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
        ListChoice::AsItsFolder => say!(as_its_folder),
        ListChoice::OnlyMe => say!(only_me),
        ListChoice::Listed => say!(me_and),
        ListChoice::Anyone => say!(anyone),
    }
}

/// Why the reader has no home to open.
pub fn no_home(why: &NoHome) -> String {
    match why {
        NoHome::SignedOut => say!(each_account_has_one).into(),
        NoHome::Asking => say!(finding_your_home).into(),
        NoHome::Unnamed => say!(no_home_your_account_has).into(),
        NoHome::Refused(refusal) => view::design::sentence(refusal),
    }
}

/// What a snapshot page says in place of its changes: that it is the
/// first, whose whole tree is new, or that it changed nothing; `None`
/// when it lists them.
pub fn changes_note(row: &SnapshotRow, changes: &[DiffEntry]) -> Option<&'static str> {
    match (row.parent, changes.is_empty()) {
        (None, _) => Some(say!(first_snapshot_everything_in_it)),
        (Some(_), true) => Some(say!(it_changed_nothing)),
        (Some(_), false) => None,
    }
}

/// A place's title, and the caption under it.
pub fn place(place: Place) -> (&'static str, &'static str) {
    match place {
        Place::Shared => (say!(shared), say!(anyone_with_account_can_edit)),
        Place::Everything => (say!(everything), say!(whole_tree)),
    }
}

/// What `path` is called wherever Files is named by it, its pane, its list and the sidebar alike: a
/// place Files starts from as its row there says, `home` being the reader's, and anything else by
/// its own name.
pub fn called<'a>(path: &'a str, home: Option<&str>) -> &'a str {
    let starts_from = Place::ALL.into_iter().find(|start| start.path() == path);
    match starts_from {
        _ if home == Some(path) => say!(home),
        Some(start) => place(start).0,
        None if path.is_empty() => "",
        None => name_of(path),
    }
}

/// What an empty folder says would fill it.
pub fn empty_folder(writable: bool) -> &'static str {
    match writable {
        true => say!(make_folder_or_text_file),
        false => say!(its_writers_have_put_nothing),
    }
}

/// What a folder's row says under its name: how many entries, how big,
/// or where a link leads.
pub fn entry_caption(node: &NodeRow) -> String {
    match node {
        NodeRow::Dir { entries, .. } => say!(items, entries = *entries),
        NodeRow::File { size: bytes, .. } => byte_size(*bytes),
        NodeRow::Symlink { target } => say!(link_to_target, target),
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
        (NodeRow::Symlink { .. }, _) => say!(link),
        (NodeRow::Dir { .. }, _) => say!(folder),
        (_, Preview::Picture) => say!(image),
        (_, Preview::Video) => say!(video),
        (_, Preview::Spec) => say!(screen),
        (_, Preview::Schema) => say!(schema),
        (_, Preview::Page) => say!(page),
        (_, Preview::Text) => say!(text),
        (_, Preview::Sound | Preview::File) => say!(file),
    }
}

/// What a folder's entry holds, in a word, by its name: a listing
/// carries no bytes.
pub fn entry_kind(entry: &EntryRow, seen: Seen) -> &'static str {
    match seen {
        Seen::Sealed => say!(sealed),
        Seen::LeadsNowhere => say!(broken_link),
        Seen::InTheOpen | Seen::BelowASeal => kind(
            &entry.node,
            view::file_preview::of_name(name_of(&entry.path)),
        ),
    }
}

/// Why only part of a file shows.
pub fn cut(size: u64) -> String {
    say!(
        showing_first_byte_size_of_size,
        byte_size = byte_size(PREVIEW),
        size = byte_size(size)
    )
}

pub fn not_shown(can_be_kept: bool) -> &'static str {
    match can_be_kept {
        true => say!(files_cant_show_this_kind),
        false => say!(files_cant_show_this_kind_of),
    }
}

/// The snapshot's place in the history.
pub fn snapshot(seq: u64) -> String {
    say!(snapshot_seq, seq)
}

/// What a write is called on its button or sheet row.
pub fn verb(write: &Write) -> &'static str {
    match write {
        Write::NewFolder { .. } => say!(new_folder),
        Write::NewFile { .. } => say!(new_text_file),
        Write::Upload { .. } => say!(upload_files),
        Write::Edit { .. } => say!(edit_text),
        Write::Link { .. } => say!(make_link),
        Write::Copy { .. } => say!(make_copy),
        Write::Rename { .. } => say!(rename_or_move),
        Write::Remove { .. } => say!(delete),
    }
}

/// What a write's button is called aloud: a folder's own stand beside those of the file open from it.
pub fn called_aloud(write: &Write) -> String {
    match write {
        Write::Link { .. } | Write::Copy { .. } | Write::Rename { .. } | Write::Remove { .. } => {
            form_title(write)
        }
        Write::NewFolder { .. }
        | Write::NewFile { .. }
        | Write::Upload { .. }
        | Write::Edit { .. } => verb(write).to_owned(),
    }
}

/// What the button that puts a guard on a path is called aloud, for the same reason.
pub fn guard_aloud(path: &str) -> String {
    say!(limit_who_can_edit_name, name = name_of(path))
}

pub fn unguard_aloud(path: &str) -> String {
    say!(remove_limit_on_name, name = name_of(path))
}

/// What the button that copies a path is called aloud, for the same reason.
pub fn copy_aloud(path: &str) -> String {
    say!(copy_path_of_path, path = name_of(path))
}

/// What a write's form is headed by: the write and what it is made on.
pub fn form_title(write: &Write) -> String {
    match write {
        Write::NewFolder { folder } | Write::NewFile { folder } => {
            say!(
                write_in_folder,
                write = verb(write),
                folder = name_of(folder)
            )
        }
        Write::Upload { folder } => say!(upload_to_folder, folder = name_of(folder)),
        Write::Link { path } => say!(make_link_to_name, name = name_of(path)),
        Write::Copy { path, .. } => say!(make_copy_of_name, name = name_of(path)),
        Write::Edit { path, .. } | Write::Rename { path } | Write::Remove { path, .. } => {
            format!("{} {}", verb(write), name_of(path))
        }
    }
}

pub fn turns(write: &Write) -> [&'static str; 2] {
    match write {
        Write::NewFolder { .. }
        | Write::NewFile { .. }
        | Write::Link { .. }
        | Write::Copy { .. } => [say!(create), say!(creating)],
        Write::Upload { .. } => [say!(upload), say!(uploading)],
        Write::Edit { .. } | Write::Rename { .. } => [say!(save), say!(saving)],
        Write::Remove { .. } => [say!(delete), say!(deleting)],
    }
}

pub fn commit(write: &Write, sending: bool, progress: Option<(u64, u64)>) -> String {
    let [rests, goes] = turns(write);
    match (sending, progress) {
        (true, Some((held, all))) if held < all => {
            say!(sending_held_of_all, held = held + 1, all)
        }
        (true, _) => goes.into(),
        (false, _) => rests.into(),
    }
}

/// An upload's commit message: what it sends.
pub fn uploads(names: &[&str]) -> String {
    match names {
        [name] => say!(upload_name, name),
        names => say!(upload_count_of_files, names = names.len()),
    }
}

/// What a link to `stem`, or a copy of it, is called beside it.
pub fn beside(write: &Write, stem: &str) -> String {
    match write {
        Write::Link { .. } => say!(name_link, name = stem),
        _ => say!(name_copy, name = stem),
    }
}

/// A copy's commit message, which files cannot tell from a new file.
pub fn copies(path: &str, to: &str) -> String {
    say!(copy_path_to_to, path, to)
}

/// Why a path typed below a seal is not written from outside it.
pub fn takes_nothing(folder: &str) -> String {
    say!(folder_takes_nothing_from_outside, folder = name_of(folder))
}

/// What holds a name something is to go by.
pub fn held_by(node: &NodeRow) -> String {
    let held = match node {
        NodeRow::Dir { .. } => say!(folder_of_this_name_is_here),
        NodeRow::File { .. } => say!(file_of_this_name_is_here),
        NodeRow::Symlink { .. } => say!(link_of_this_name_is_here),
    };
    held.to_owned()
}

/// The name a form closed meanwhile was to go by, and what holds it.
pub fn name_taken(name: &str, held_by: &str) -> String {
    say!(nothing_was_written_to_name, name = name.trim(), held_by)
}

/// What a form was opened on, or was to go into, moved or deleted meanwhile.
pub fn not_there(path: &str) -> String {
    say!(path_is_not_there_any_more, path = name_of(path))
}

/// What a form was to delete, changed meanwhile, and by whom.
pub fn changed_under(who: &str, path: &str) -> String {
    let name = name_of(path);
    say!(who_changed_name_after_you, who, name)
}

/// What a form's first field is labelled.
pub fn naming(naming: Naming) -> &'static str {
    match naming {
        Naming::Name => say!(name),
        Naming::NewPath => say!(new_path),
        Naming::LinkPath => say!(where_link_goes),
        Naming::CopyPath => say!(where_copy_goes),
    }
}

/// What a removal's form says it does.
pub fn removes(path: &str, thing: Thing) -> String {
    match thing {
        Thing::Folder => say!(delete_path_and_everything_in, path),
        Thing::File { .. } => say!(delete_path, path),
        Thing::Link => say!(delete_link_path, path),
    }
}

/// What a snapshot changed at a path, in a word.
pub fn diff_kind(kind: DiffKind) -> &'static str {
    match kind {
        DiffKind::Added => say!(added_in_text),
        DiffKind::Removed => say!(removed_in_text),
        DiffKind::Modified => say!(changed_in_text),
    }
}

/// A snapshot's message, or what it is without one.
pub fn message_or_none(message: &str) -> &str {
    match message.trim().is_empty() {
        true => say!(no_message),
        false => message,
    }
}

/// The line over the page.
pub fn note(note: &Note) -> String {
    match note {
        Note::Committed(message) => say!(done_message, message),
        Note::GoneAlready(path) => say!(path_was_deleted_already, path = name_of(path)),
        Note::Saved(name) => say!(downloaded_name, name),
        Note::LinkCopied => say!(link_copied).to_owned(),
        Note::Refused(why) => why.clone(),
    }
}

pub fn search_caption(company: bool) -> &'static str {
    match company {
        true => say!(searched_on_your_companys_node),
        false => say!(searched_on_this_device_names),
    }
}

pub fn found(hits: usize) -> String {
    say!(hits_found, hits)
}

pub fn find_in(folder: &str) -> String {
    match folder {
        ROOT => say!(find_files_by_name).to_owned(),
        folder => say!(find_in_folder, folder = name_of(folder)),
    }
}

pub fn only_in(folder: &str) -> String {
    say!(in_folder, folder = name_of(folder))
}

pub fn nothing_named(text: &str) -> String {
    say!(nothing_is_named_text, text)
}

pub fn not_named_so_in(folder: &str) -> String {
    say!(not_in_folder_or_folders, folder = name_of(folder))
}

pub fn found_by_name(hits: usize, goes_on: bool) -> String {
    let more = if goes_on { "+" } else { "" };
    say!(hits_more_found, hits, more)
}

pub fn found_caption(path: &str, node: &NodeRow, seen: Seen) -> String {
    format!("{} · {}", parent_of(path), shown_caption(node, seen))
}

pub fn found_on(hits: usize, goes_on: bool) -> String {
    let more = if goes_on { "+" } else { "" };
    say!(hits_more_found_by_your, hits, more)
}

pub fn nothing_matches(asked: &str) -> String {
    say!(nothing_here_matches_asked, asked = asked.trim())
}

pub fn sealed_adding(readers: u64) -> String {
    say!(readers_wait_to_be_added, readers)
}

pub fn sealing_title(path: &str) -> String {
    say!(seal_path, path)
}

pub fn open_folder(name: &str) -> String {
    say!(open_name, name)
}

pub fn started_beside(name: &str) -> String {
    say!(name_was_started_while_this, name)
}

pub fn kept_beside(name: &str) -> String {
    say!(name_was_started_in_its, name)
}

pub fn seal_role(role: crate::sealing::Role) -> &'static str {
    match role {
        crate::sealing::Role::Read => say!(who_can_read),
        crate::sealing::Role::Recover => say!(who_can_recover_it),
        crate::sealing::Role::Audit => say!(who_sees_who_opened_what),
    }
}

pub fn search_layout(layout: &files_contract::Layout) -> &'static str {
    match layout {
        files_contract::Layout::Company => say!(company_nodes),
        files_contract::Layout::Shared => say!(readers_devices),
    }
}

pub fn shown_caption(node: &NodeRow, seen: Seen) -> String {
    match (node, seen) {
        (NodeRow::Dir { .. }, Seen::Sealed) => say!(sealed).into(),
        (NodeRow::Dir { .. }, Seen::BelowASeal) => say!(folder).into(),
        (NodeRow::Symlink { target }, Seen::LeadsNowhere) => say!(broken_link_to_target, target),
        (node, _) => entry_caption(node),
    }
}

/// What a row says at its end where its columns have no room: where a link leads stands beside its
/// name.
pub fn shown_aside(entry: &EntryRow, seen: Seen) -> String {
    match entry.node {
        NodeRow::Symlink { .. } => entry_kind(entry, seen).to_owned(),
        _ => shown_caption(&entry.node, seen),
    }
}

/// What an opened file is, in a word: a link is opened itself only where it leads nowhere.
pub fn opened_kind(node: &NodeRow, preview: Preview) -> &'static str {
    match node {
        NodeRow::Symlink { .. } => say!(broken_link),
        _ => kind(node, preview),
    }
}

/// Who changed a file last, and when.
pub fn changed(author: &str, time_ms: u64) -> String {
    let when = date(time_ms);
    match author.is_empty() {
        true => say!(changed_when, when),
        false => say!(changed_by_who_when, who = author, when),
    }
}

pub fn shown_size(node: &NodeRow, seen: Seen) -> String {
    match (node, seen) {
        (NodeRow::Dir { .. }, Seen::Sealed | Seen::BelowASeal) => "—".into(),
        (node, _) => entry_size(node),
    }
}
