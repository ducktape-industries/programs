//! What a view says of itself: its window's title (`host.title`), its place in itself
//! (`host.showing`), and whether it is drawn with nobody there to see it. The app keeps what was last
//! said, so a view says each as often as it likes and the host hears each change once.
use crate::App;
use crate::methods::{HostShowing, HostTitle};

#[derive(Default)]
pub(crate) struct Said {
    title: Option<String>,
    showing: Option<String>,
}

fn is_news(said: &mut Option<String>, says: &str) -> bool {
    let is_news = said.as_deref() != Some(says);
    if is_news {
        *said = Some(says.to_owned());
    }
    is_news
}

impl App {
    /// What the thing the window shows is called. Empty while its name is still out, and never the
    /// app's own name then: the app has its own word for a window without a title, and the sidebar
    /// goes on calling the thing what it was called.
    #[track_caller]
    pub fn set_title(&self, title: impl Into<String>) {
        let title = title.into();
        if is_news(&mut self.inner.said.borrow_mut().title, &title) {
            self.host().notify::<HostTitle>(title);
        }
    }

    #[track_caller]
    pub fn set_showing(&self, place: impl Into<String>) {
        let place = place.into();
        if is_news(&mut self.inner.said.borrow_mut().showing, &place) {
            self.host().notify::<HostShowing>(place);
        }
    }

    pub fn set_draws_unseen(&self, draws: bool) {
        self.inner.draws_unseen.set(draws);
    }
}
