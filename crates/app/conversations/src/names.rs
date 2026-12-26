//! Program renames: every row stays under the name its program had when the row was first
//! written, and a program is named by its current name only where an op, a query, a reply, a
//! link or an emit crosses into or out of conversations.
use ::program::{Error, ProgramId, QueryCtx, invalid};

use crate::moved::Moved;
use crate::state::NAMES;
use crate::{Address, MsgRow, Op, Query, Reply, Resource};

pub(crate) fn stored(ctx: &QueryCtx, program: &str) -> Result<ProgramId, Error> {
    NAMES.stored(ctx, program)
}

pub(crate) fn current(ctx: &QueryCtx, program: &str) -> Result<ProgramId, Error> {
    NAMES.now(ctx, program)
}

pub(crate) fn renamed(ctx: &::program::ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    NAMES.follow(ctx, from, to)
}

pub(crate) fn migrate() -> Result<(), Error> {
    Err(invalid(
        "conversations follows each rename as it lands: there is nothing to migrate",
    ))
}

#[derive(Clone, Copy)]
pub(crate) struct Names<'a> {
    ctx: &'a QueryCtx,
    stored: bool,
}

impl<'a> Names<'a> {
    pub(crate) fn stored(ctx: &'a QueryCtx) -> Names<'a> {
        Names { ctx, stored: true }
    }

    pub(crate) fn current(ctx: &'a QueryCtx) -> Names<'a> {
        Names { ctx, stored: false }
    }

    pub(crate) fn program(self, program: &mut String) -> Result<(), Error> {
        *program = match self.stored {
            true => stored(self.ctx, program)?,
            false => current(self.ctx, program)?,
        };
        Ok(())
    }

    pub(crate) fn resource(self, resource: &mut Resource) -> Result<(), Error> {
        self.program(&mut resource.program)
    }

    pub(crate) fn address(self, at: &mut Address) -> Result<(), Error> {
        self.resource(&mut at.resource)
    }

    pub(crate) fn key(self, key: &mut String) -> Result<(), Error> {
        let Some((program, rest)) = key.split_once(' ') else {
            return Ok(());
        };
        let mut program = program.to_owned();
        self.program(&mut program)?;
        *key = format!("{program} {rest}");
        Ok(())
    }

    pub(crate) fn row(self, row: &mut MsgRow) -> Result<(), Error> {
        self.key(&mut row.root_key)
    }

    fn rows<'r>(self, rows: impl IntoIterator<Item = &'r mut MsgRow>) -> Result<(), Error> {
        rows.into_iter().try_for_each(|row| self.row(row))
    }

    fn resources<'r>(
        self,
        resources: impl IntoIterator<Item = &'r mut Resource>,
    ) -> Result<(), Error> {
        resources
            .into_iter()
            .try_for_each(|resource| self.resource(resource))
    }

    pub(crate) fn moved(self, row: &mut Moved) -> Result<(), Error> {
        match row {
            Moved::Message { row, .. } => self.key(&mut row.root_key),
            Moved::Reaction { resource, .. }
            | Moved::Listener { resource, .. }
            | Moved::Watcher { resource, .. }
            | Moved::Notices { resource, .. }
            | Moved::Saved { resource, .. }
            | Moved::Epoch { resource, .. }
            | Moved::Wrap { resource, .. }
            | Moved::SealedBody { resource, .. }
            | Moved::SealedReader { resource, .. }
            | Moved::MlsBody { resource, .. }
            | Moved::Group { resource, .. }
            | Moved::DeviceGroup { resource, .. }
            | Moved::Commit { resource, .. }
            | Moved::Welcome { resource, .. } => self.resource(resource),
            Moved::KeyPackage { .. } | Moved::Emoji { .. } => Ok(()),
        }
    }
}

pub(crate) fn op_in(ctx: &QueryCtx, op: &mut Op) -> Result<(), Error> {
    let names = Names::stored(ctx);
    match op {
        Op::Post { at, .. }
        | Op::PostText { at, .. }
        | Op::Notify { at, .. }
        | Op::PostMls { at, .. }
        | Op::PostAccountMls { at, .. } => names.address(at),
        Op::Edit { resource, .. }
        | Op::EditOver { resource, .. }
        | Op::Delete { resource, .. }
        | Op::Report { resource, .. }
        | Op::React { resource, .. }
        | Op::Save { resource, .. }
        | Op::WriteDown { resource, .. }
        | Op::ShowWebPage { resource, .. }
        | Op::Listen { resource, .. }
        | Op::SetNotices { resource, .. }
        | Op::Watch { resource, .. }
        | Op::ChooseForMany { resource, .. }
        | Op::Follow { resource, .. }
        | Op::Take { resource, .. }
        | Op::Release { resource, .. }
        | Op::Break { resource, .. }
        | Op::SealGroup { resource }
        | Op::RestartGroup { resource, .. }
        | Op::Commit { resource, .. }
        | Op::Enter { resource, .. }
        | Op::OpenDoor { resource, .. }
        | Op::Rejoin { resource }
        | Op::PrepareLive { resource }
        | Op::Relay { resource, .. }
        | Op::Archive { resource, .. }
        | Op::ArchiveAt { resource, .. }
        | Op::AskKeys { resource }
        | Op::TakeNews { resource, .. }
        | Op::NewsRefused { resource, .. }
        | Op::ArchiveThere { resource, .. } => names.resource(resource),
        Op::PublishKeyPackages { program, .. }
        | Op::SealDevices { program, .. }
        | Op::CommitDevices { program, .. }
        | Op::AccountKey { program, .. }
        | Op::PublishAccountKeyPackages { program, .. }
        | Op::AnswerAsks { program, .. }
        | Op::Move { program, .. } => names.program(program),
        Op::AddEmoji { .. }
        | Op::RemoveEmoji { .. }
        | Op::WatchPlaces { .. }
        | Op::Sweep { .. }
        | Op::Register { .. }
        | Op::Retell { .. }
        | Op::Migrate { .. }
        | Op::FillDiscussions { .. }
        | Op::RegisterHearing { .. }
        | Op::RegisterMembers { .. }
        | Op::RegisterNaming { .. }
        | Op::RegisterWritten { .. }
        | Op::Switch { .. }
        | Op::WatchPosts { .. }
        | Op::DropWatches
        | Op::RegisterPartLabel { .. }
        | Op::RegisterPlaceOf { .. }
        | Op::RegisterLinkPlace { .. }
        | Op::RegisterLinking { .. }
        | Op::RegisterSealing { .. }
        | Op::SettleReport { .. }
        | Op::KeepDrafts { .. }
        | Op::RetireTurns { .. }
        | Op::IndexSeats { .. }
        | Op::CarryOn
        | Op::Transcribed { .. }
        | Op::IndexThreadLinks { .. } => Ok(()),
    }
}

pub(crate) fn query_in(ctx: &QueryCtx, query: &mut Query) -> Result<(), Error> {
    let names = Names::stored(ctx);
    match query {
        Query::Roots { at, .. }
        | Query::RootsBetween { at, .. }
        | Query::MessagesAroundAt { at, .. }
        | Query::InTimelineAt { at, .. }
        | Query::ThreadLinks { at, .. }
        | Query::Speakers { at, .. }
        | Query::Started { at, .. }
        | Query::Writers { at, .. }
        | Query::Linking { at, .. }
        | Query::PlaceLabel { at } => names.address(at),
        Query::ThreadAttention { resource, .. }
        | Query::MessagesAround { resource, .. }
        | Query::Thread { resource, .. }
        | Query::RepliesBetween { resource, .. }
        | Query::RepliesFrom { resource, .. }
        | Query::Reactors { resource, .. }
        | Query::SomeReactors { resource, .. }
        | Query::ReactorsOf { resource, .. }
        | Query::Followed { resource, .. }
        | Query::Chosen { resource, .. }
        | Query::ChosenBy { resource, .. }
        | Query::Busy { resource, .. }
        | Query::Holders { resource, .. }
        | Query::AttachedIn { resource, .. }
        | Query::Voices { resource, .. }
        | Query::WebPages { resource, .. }
        | Query::Clients { resource, .. }
        | Query::Repliers { resource, .. }
        | Query::InTimeline { resource, .. }
        | Query::SavedIn { resource, .. }
        | Query::Access { resource }
        | Query::Wraps { resource, .. }
        | Query::Sealed { resource, .. }
        | Query::Group { resource }
        | Query::Commits { resource, .. }
        | Query::Welcome { resource, .. }
        | Query::Door { resource }
        | Query::MlsSealed { resource, .. }
        | Query::Label { resource }
        | Query::Parts { resource, .. }
        | Query::PartHeads { resource, .. }
        | Query::Archived { resource, .. }
        | Query::GroupAt { resource, .. }
        | Query::CommitsAt { resource, .. }
        | Query::WelcomeAt { resource, .. }
        | Query::ArchivedAt { resource, .. }
        | Query::Restarts { resource, .. }
        | Query::Across { resource }
        | Query::GroupThere { resource, .. }
        | Query::CommitsThere { resource, .. }
        | Query::WelcomeThere { resource, .. }
        | Query::ArchivedThere { resource, .. }
        | Query::HasPosted { resource, .. }
        | Query::Hearing { resource }
        | Query::Hears { resource, .. }
        | Query::Members { resource, .. }
        | Query::Nameable { resource, .. }
        | Query::Hearers { resource, .. }
        | Query::PlaceOf { object: resource } => names.resource(resource),
        Query::TagSearch { resource, .. } | Query::TextSearch { resource, .. } => {
            names.resources(resource.iter_mut())
        }
        Query::Quotes { sources, .. } => names.resources(sources.iter_mut().map(|(at, _)| at)),
        Query::Unread { places } => {
            names.resources(places.iter_mut().map(|(at, _)| &mut at.resource))
        }
        Query::Sealing { resources }
        | Query::Heads { resources }
        | Query::Newest { resources }
        | Query::SpokenAt { resources } => names.resources(resources.iter_mut()),
        Query::OldSeats { program, after, .. } => {
            names.program(program)?;
            names.resources(after.iter_mut().map(|seat| &mut seat.resource))
        }
        Query::KeyPackages { program, .. }
        | Query::Switches { program }
        | Query::DeviceGroup { program, .. }
        | Query::DeviceCommits { program, .. }
        | Query::DeviceWelcome { program, .. }
        | Query::ArchiveChain { program, .. }
        | Query::AccountKey { program, .. }
        | Query::AccountUploads { program, .. }
        | Query::AccountPool { program, .. }
        | Query::LastResort { program, .. }
        | Query::PoolUploads { program, .. }
        | Query::LeafKeys { program, .. } => names.program(program),
        Query::MessageById { .. }
        | Query::Refused { .. }
        | Query::Listening { .. }
        | Query::Notices { .. }
        | Query::Watching { .. }
        | Query::PostedIn { .. }
        | Query::Saved { .. }
        | Query::Attached { .. }
        | Query::Emojis { .. }
        | Query::LinkPreviews(_)
        | Query::LinkEnds(_)
        | Query::LinkPreview { .. }
        | Query::As { .. }
        | Query::Reread { .. }
        | Query::Swept
        | Query::Linked { .. }
        | Query::LinkedAt { .. }
        | Query::Reached { .. }
        | Query::Renamed { .. }
        | Query::Words { .. }
        | Query::Drawn { .. }
        | Query::Reports { .. }
        | Query::NewReports
        | Query::KeptDrafts { .. }
        | Query::KeptAs { .. } => Ok(()),
    }
}

pub(crate) fn reply_out(ctx: &QueryCtx, reply: &mut Reply) -> Result<(), Error> {
    let names = Names::current(ctx);
    match reply {
        Reply::Message(row) | Reply::Attention(row) => names.rows(row.iter_mut()),
        Reply::Roots(page) | Reply::TagHits(page) | Reply::TextHits(page) => {
            names.rows(page.items.iter_mut())
        }
        Reply::Messages(rows) => names.rows(rows.iter_mut()),
        Reply::Thread { root, replies } => {
            names.rows(root.iter_mut())?;
            names.rows(replies.items.iter_mut())
        }
        Reply::Repliers(repliers) => {
            names.rows(repliers.iter_mut().flat_map(|(_, rows)| rows.iter_mut()))
        }
        Reply::Listening(page) | Reply::Watching(page) | Reply::PostedIn(page) => {
            names.resources(page.items.iter_mut())
        }
        Reply::Notices(page) => names.resources(page.items.iter_mut().map(|(at, _)| at)),
        Reply::Sealing(heads) | Reply::Heads(heads) | Reply::SpokenAt(heads) => {
            names.resources(heads.iter_mut().map(|(at, _)| at))
        }
        Reply::OldSeats { seats, next } => {
            names.resources((seats.iter_mut().chain(next)).map(|seat| &mut seat.resource))
        }
        Reply::Linked(linked) => names.resources(linked.iter_mut().map(|(at, _)| at)),
        Reply::LinkedAt(named) => (named.iter_mut()).try_for_each(|(at, _)| names.address(at)),
        Reply::Newest(newest) => names.resources(newest.iter_mut().map(|(at, _, _)| at)),
        Reply::Refused(refused) => {
            (refused.iter_mut()).try_for_each(|one| names.program(&mut one.program))
        }
        Reply::Place(at) => at.iter_mut().try_for_each(|at| names.address(at)),
        Reply::Quoted(page) => page.items.iter_mut().try_for_each(|((at, _), row)| {
            names.resource(at)?;
            names.rows(row.iter_mut())
        }),
        Reply::Saved(page) => names.rows(page.items.iter_mut().map(|saved| &mut saved.message)),
        Reply::Reports(page) => {
            names.resources(page.items.iter_mut().map(|report| &mut report.resource))
        }
        Reply::Reactors(_)
        | Reply::SomeReactors(_)
        | Reply::ReactorsOf(_)
        | Reply::Writers(_)
        | Reply::Followed(_)
        | Reply::Chosen { .. }
        | Reply::ChosenBy(_)
        | Reply::Busy(_)
        | Reply::Holders(_)
        | Reply::Clients(_)
        | Reply::InTimeline(_)
        | Reply::SavedIn(_)
        | Reply::Attached(_)
        | Reply::AttachedIn(_)
        | Reply::Voices(_)
        | Reply::WebPages(_)
        | Reply::Emojis(_)
        | Reply::LinkPreviews(_)
        | Reply::LinkEnds(_)
        | Reply::LinkPreview(_)
        | Reply::Access(_)
        | Reply::Wraps(_)
        | Reply::Sealed(_)
        | Reply::Group(_)
        | Reply::Commits(_)
        | Reply::Restarts(_)
        | Reply::Across(_)
        | Reply::Welcome(_)
        | Reply::KeyPackages(_)
        | Reply::MlsSealed(_)
        | Reply::Swept { .. }
        | Reply::NewReports(_)
        | Reply::KeptDrafts(_)
        | Reply::Linking(_)
        | Reply::Label(_)
        | Reply::Parts(_)
        | Reply::Switches(_)
        | Reply::ArchiveChain(_)
        | Reply::Archived(_)
        | Reply::DeviceGroup(_)
        | Reply::AccountKey(_)
        | Reply::AccountUploads(_)
        | Reply::AccountPool(_)
        | Reply::LastResort(_)
        | Reply::PoolUploads(_)
        | Reply::LeafKeys(_)
        | Reply::Hearing(_)
        | Reply::HasPosted(_)
        | Reply::Reached(_)
        | Reply::Renamed(_)
        | Reply::KeptAs(_)
        | Reply::Hears(_)
        | Reply::Hearers(_)
        | Reply::Members(_)
        | Reply::Nameable(_)
        | Reply::Unread(_)
        | Reply::ThreadLinks(_)
        | Reply::Speakers(_)
        | Reply::Started(_)
        | Reply::Reread { .. }
        | Reply::Words(_)
        | Reply::Drawn(_) => Ok(()),
    }
}
