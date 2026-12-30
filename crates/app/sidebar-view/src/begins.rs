//! What Desk begins with. While no row has ever stood on it, the places whose conversations its
//! person already follows go on it, so a newcomer finds the rooms the network seated them in: as many
//! as the window shows, in one write, each a row like any other from then on. A Desk its person
//! emptied held rows before, so it stays as they left it.
use futures::future::try_join_all;
use messaging_trait::{Address, PageRequest, Places};
use notifier_trait::Filed;
use view::prelude::*;

use crate::involved::label_of;
use crate::sharing::{APP_ROW, ROW};
use crate::{Sidebar, fits};

impl Sidebar {
    fn desk_never_held_a_row(&self) -> bool {
        !(self.shared.has_ever_kept(ROW) | self.shared.has_ever_kept(APP_ROW))
    }

    pub(crate) fn may_yet_begin(&self) -> bool {
        let is_told = self.begins.ready().is_some() | self.begins.failed().is_some();
        self.reader.account.is_some() & self.desk_never_held_a_row() & !is_told
    }

    pub(crate) fn begin_desk(&mut self, cx: &mut Context<Self>) {
        let is_beginning =
            self.files_notices() & !self.waits_for_its_desk() & self.desk_never_held_a_row();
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
        let writes = self.desk.rows.begun(places);
        self.write_filed(writes, cx);
    }
}

async fn followed_by(host: Host, account: u64, shows: u32) -> Result<Vec<Filed>, Error> {
    let asked = messaging_trait::ask::Heads {
        of: Places::HeardBy(account),
        page: PageRequest::first(shows.into()),
    };
    let followed = host.query(asked).await?.items;
    let places = followed.iter().filter_map(|head| Some(head.read()?.at));
    let filed = try_join_all(places.map(|at| filed(&host, at))).await?;
    Ok(filed.into_iter().flatten().collect())
}

async fn filed(host: &Host, at: Address) -> Result<Option<Filed>, Error> {
    let label = label_of(host, &at).await?;
    Ok(label.map(|label| Filed {
        program: at.resource.program,
        item: label.path.join("/"),
        title: label.title,
        conversation: None,
    }))
}
