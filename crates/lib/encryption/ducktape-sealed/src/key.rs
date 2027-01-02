//! What the key commands do: this computer among the devices that have its account's key, and how each
//! of them stands. An agent on a key of its own may use them too.
use error::Error;
use mls_client::{Listed, Stands, devices, enter};
use mls_contract::ask;
use mls_view::Device as _;
use program::code;

use crate::net::Net;
use crate::person::Person;
use crate::stop::Stop;

/// What was answered, or nothing from a network that keeps no keys for accounts.
pub fn where_kept<T>(answered: Result<T, Error>) -> Result<Option<T>, Error> {
    match answered {
        Err(refused) if refused.code == code::UNKNOWN_PROGRAM => Ok(None),
        answered => answered.map(Some),
    }
}

impl<N: Net> Person<N> {
    /// Whether another app has the place of this wallet's key.
    async fn is_anothers(&self) -> Result<bool, Error> {
        let (hand, me) = (&self.for_key, self.account);
        mls_client::is_anothers(hand, &self.key, me, &hand.key).await
    }

    /// Does what is this computer's to do for the key. `pressed_over` is how it stood as its person
    /// chose to go on without waiting.
    async fn passes(&self, pressed_over: Option<Stands>) -> Result<Stands, Error> {
        let (hand, me) = (&self.for_key, self.account);
        enter(hand, &self.key, me, &hand.key, pressed_over).await
    }

    /// Leaves new recovery words what opens the account's key, where the place of this wallet's key is
    /// this computer's or free. Answers whether the network keeps keys at all.
    pub async fn leaves_the_key(&self) -> Result<bool, Error> {
        let is_anothers = where_kept(self.is_anothers().await)?;
        if is_anothers == Some(false) {
            self.passes(None).await?;
        }
        Ok(is_anothers.is_some())
    }

    pub async fn enters_for_its_key(&self) -> Result<Stands, Stop> {
        let is_anothers = where_kept(self.is_anothers().await)?;
        let is_anothers = is_anothers.ok_or(Stop::KeepsNoKeys)?;
        let stays_out = is_anothers && !(self.takes_over)();
        if stays_out {
            return Err(Stop::PlaceHeld);
        }
        let pressed_over = is_anothers.then_some(Stands::AnotherApp);
        Ok(self.passes(pressed_over).await?)
    }

    pub async fn starts_its_key_again(&self) -> Result<Stands, Stop> {
        let stands = self.enters_for_its_key().await?;
        match stands {
            Stands::Waits | Stands::SameAppElsewhere => Ok(self.passes(Some(stands)).await?),
            Stands::Within | Stands::Opens => Err(Stop::HasItsKey),
            Stands::AnotherApp => Err(Stop::PlaceHeld),
        }
    }

    pub async fn lists_devices(&self) -> Result<Vec<Listed>, Stop> {
        let (hand, account) = (&self.for_key, self.account);
        let group = hand.query(ask::Group { account }).await?;
        Ok(devices(hand, account, &group).await?)
    }
}
