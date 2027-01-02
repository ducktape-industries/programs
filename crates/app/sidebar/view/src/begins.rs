//! What Desk begins with: the places whose conversations its person already follows, on a Desk no row
//! ever stood on. The first whose first message calls that person by name opens as well, which the app
//! lets it do only while it greets them, so whoever founded the network begins where its lead does.
use futures::future::{try_join, try_join_all};
use messaging_trait::{Address, PageRequest, Places};
use notifier_trait::Filed;
use view::host::unanswered;
use view::prelude::*;

use crate::involved::label_of;
use crate::sharing::{APP_ROW, ROW};
use crate::{Sidebar, fits};

#[derive(PartialEq)]
pub(crate) struct Followed {
    place: Filed,
    begins_by_calling_them: bool,
}

impl Sidebar {
    fn desk_never_held_a_row(&self) -> bool {
        !(self.shared.has_ever_kept(ROW) | self.shared.has_ever_kept(APP_ROW))
    }

    pub(crate) fn may_yet_begin(&self) -> bool {
        let is_told = self.begins.ready().is_some() | self.begins.failed().is_some();
        self.reader.account.is_some() & self.desk_never_held_a_row() & !is_told
    }

    pub(crate) fn begin_desk(&mut self, cx: &mut Context<Self>) {
        let has_heard_the_account = self.shared.settled() | self.shared.kept_none();
        let is_told = has_heard_the_account & !self.waits_for_its_desk();
        let is_beginning = self.files_rows() & is_told & self.desk_never_held_a_row();
        if !is_beginning {
            self.begins = Reread::default();
            return;
        }
        if self.begins.is_idle() {
            self.read_beginning(cx);
        }
    }

    fn read_beginning(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.reader.account else {
            return;
        };
        let shows = fits(cx);
        cx.reread_then(
            self,
            |view| &mut view.begins,
            move |_, reading| followed_by(reading.host(), account, shows),
            Self::read_beginning,
            Self::beginning_landed,
        );
    }

    fn beginning_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(refused) = self.begins.failed().or(self.begins.refused()) {
            return cx.log_refused("the places Desk begins with", refused);
        }
        let Some(places) = self.begins.ready() else {
            return;
        };
        if !self.desk_never_held_a_row() {
            return;
        }
        let where_they_are_welcomed = places
            .iter()
            .find(|followed| followed.begins_by_calling_them);
        let opens = where_they_are_welcomed
            .and_then(|followed| self.listed_link(&followed.place.program, &followed.place.item));
        let places: Vec<Filed> = (places.iter())
            .map(|followed| followed.place.clone())
            .collect();
        let writes = self.desk.rows.begun(&places);
        let begins = self.write_filed(writes, cx);
        if begins & opens.is_some() & !self.shows_a_program() {
            self.open(opens, cx);
        }
    }

    fn shows_a_program(&self) -> bool {
        let mut windows = self.slot.windows.windows.iter();
        windows.any(|window| !window.panes.is_empty())
    }
}

async fn followed_by(host: Host, account: u64, shows: u32) -> Result<Vec<Followed>, Error> {
    let asked = messaging_trait::ask::Heads {
        of: Places::HeardBy(account),
        page: PageRequest::first(shows.into()),
    };
    let heads = host.query(asked).await?.items;
    let places = heads.iter().filter_map(|head| Some(head.read()?.at));
    let followed = try_join_all(places.map(|at| followed(&host, at, account))).await?;
    Ok(followed.into_iter().flatten().collect())
}

async fn followed(host: &Host, at: Address, account: u64) -> Result<Option<Followed>, Error> {
    let (label, begins_by_calling_them) =
        try_join(label_of(host, &at), begins_by_calling(host, &at, account)).await?;
    Ok(label.map(|label| Followed {
        place: Filed {
            program: at.resource.program,
            item: label.path.join("/"),
            title: label.title,
            conversation: None,
        },
        begins_by_calling_them,
    }))
}

async fn begins_by_calling(host: &Host, at: &Address, account: u64) -> Result<bool, Error> {
    let first = messaging_trait::ask::Messages {
        at: at.clone(),
        around: Some(0),
        reader: Some(account),
        page: PageRequest::first(1),
    };
    match host.query(first).await {
        Ok(said) => {
            let first = said.items.first();
            let mut called = first
                .into_iter()
                .flat_map(|first| messaging_trait::mentioned(&first.blocks));
            Ok(called.any(|called| called == account))
        }
        Err(unread) if unanswered(&unread) => Err(unread),
        Err(refused) => {
            let place = messaging_trait::link::path(at, None).join("/");
            host.log(format!(
                "Sidebar: what {place} begins with refused: {refused}"
            ));
            Ok(false)
        }
    }
}
