//! Whose face stands on the screen and what it is drawn from (`design::face`): an account's as far
//! as the view's `Accounts` know it, a program's named by its id, or no one's yet.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ::design::names::{Names, Read, unnamed};
use ::design::wanted::Wanted;
use identity_role::{AccountNumber, Look, Nature, Shown};
use program::Principal;
use program::abi::BlobId;
use program::abi::open::Open;

use crate::design::Stirs;
use crate::feed::AskAgain;
use crate::host::unanswered;
use crate::methods::{BlobGet, Capability};
use crate::pictures::blob_get_id;
use crate::{Context, Entity, Image, SharedString, Task};

/// An account's picture, as far as it is known.
#[derive(Clone, Debug)]
pub enum Picture {
    /// None is set, or what is set could not be read or drawn.
    Unset,
    /// Whether there is one is not read yet, or its bytes are on their way.
    Coming,
    Drawn(Arc<Image>),
}

impl Picture {
    pub fn drawn(self) -> Option<Arc<Image>> {
        match self {
            Self::Drawn(picture) => Some(picture),
            Self::Unset | Self::Coming => None,
        }
    }
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Unset, Self::Unset) | (Self::Coming, Self::Coming) => true,
            (Self::Drawn(one), Self::Drawn(other)) => Arc::ptr_eq(one, other),
            _ => false,
        }
    }
}

/// What an account is, as far as identity says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Known {
    /// Not read yet.
    Coming,
    /// Identity was asked and cannot say: no card its linked network sent says it, or it does not know
    /// what the account's category is for.
    Unsaid,
    Is(Nature),
}

/// The one a face belongs to. A kept row whose deps hold it draws again when any of it moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Wearer {
    pub being: Known,
    /// The name the account goes by, with nothing a view writes beside it, so one account's
    /// pattern is the same in every view.
    pub name: SharedString,
    pub picture: Picture,
}

impl Wearer {
    pub fn new(being: Nature, name: impl Into<SharedString>, picture: Picture) -> Self {
        Self {
            being: Known::Is(being),
            name: name.into(),
            picture,
        }
    }

    /// No one known yet: an account still being read, or a reader who has none.
    pub fn unknown() -> Self {
        Self {
            being: Known::Coming,
            name: SharedString::default(),
            picture: Picture::Coming,
        }
    }

    /// No account at all, so no face will ever come: a group, everyone, a key none holds.
    pub fn nobody(words: impl Into<SharedString>) -> Self {
        Self {
            being: Known::Unsaid,
            name: words.into(),
            picture: Picture::Unset,
        }
    }

    /// A program named by its id, which no account is read for.
    pub fn program(id: impl Into<SharedString>) -> Self {
        Self::new(Nature::Program, id, Picture::Unset)
    }

    /// The chain itself, which acts through no account.
    pub fn chain() -> Self {
        Self::program("system")
    }
}

/// The pictures an account shows for what it is at; none until every one of them has come, so a
/// face never goes from one look to another by way of nothing.
#[derive(Clone, Debug, Default)]
pub struct Looks(Vec<Held>);

type Held = (Look, Arc<Image>);

impl Looks {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn of(&self, look: Look) -> Option<Arc<Image>> {
        let held = self.0.iter().find(|(held, _)| *held == look);
        held.map(|(_, picture)| Arc::clone(picture))
    }
}

impl FromIterator<Held> for Looks {
    fn from_iter<Every: IntoIterator<Item = Held>>(every: Every) -> Self {
        Self(every.into_iter().collect())
    }
}

impl PartialEq for Looks {
    fn eq(&self, other: &Self) -> bool {
        let same = |(one, other): (&Held, &Held)| one.0 == other.0 && Arc::ptr_eq(&one.1, &other.1);
        self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(same)
    }
}

/// A face and what the one who wears it is at, where the view knows it (`design::stirring`).
#[derive(Clone, Debug, PartialEq)]
pub struct Worn {
    pub wearer: Wearer,
    pub stirs: Option<Stirs>,
    pub looks: Looks,
}

impl From<Wearer> for Worn {
    fn from(wearer: Wearer) -> Self {
        Self {
            wearer,
            stirs: None,
            looks: Looks::default(),
        }
    }
}

/// What identity says of an account's face.
#[derive(Clone, Debug)]
pub(crate) struct Card {
    pub being: Option<Nature>,
    pub name: SharedString,
    pub avatar: Option<BlobId>,
}

impl From<&identity_role::Known> for Card {
    fn from(face: &identity_role::Known) -> Self {
        Self {
            being: face.nature(),
            name: face.name.clone().into(),
            avatar: face.avatar,
        }
    }
}

impl Card {
    pub(crate) fn worn(&self, portraits: Option<&Entity<Portraits>>) -> Wearer {
        let avatar = self.avatar;
        Wearer {
            being: self.being.map_or(Known::Unsaid, Known::Is),
            name: self.name.clone(),
            picture: match portraits {
                Some(portraits) => portraits.tells(move |held| held.picture(avatar)),
                None => Picture::Coming,
            },
        }
    }
}

/// An entity (`cx.new(Portraits::new)`): the pictures faces are drawn from. A draw notes each one it
/// lacks, which is read once the draw is done, and what drew that one is drawn again when it lands.
#[derive(Default)]
pub struct Portraits {
    held: BTreeMap<BlobId, Option<Arc<Image>>>,
    reading: BTreeMap<BlobId, Task<()>>,
    /// Those no node answered for, each asked again at a later block: `heads` stands for that long.
    unanswered: BTreeSet<BlobId>,
    heads: Option<Task<()>>,
    wanted: Wanted<BTreeSet<BlobId>>,
    _heeding: Option<Task<()>>,
}

impl Portraits {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let wanted = Wanted::<BTreeSet<BlobId>>::default();
        let heeding = cx.heed(&wanted, |portraits, blobs, cx| {
            for blob in blobs {
                if portraits.is_unasked(blob) {
                    portraits.read(blob, cx);
                }
            }
        });
        Self {
            wanted,
            _heeding: Some(heeding),
            ..Self::default()
        }
    }

    fn looks(&self, shown: &[Open<Shown>]) -> Looks {
        let pictures: Vec<(Look, Picture)> = (shown.iter())
            .filter_map(Open::read)
            .map(|shown| (shown.look, self.picture(Some(shown.picture))))
            .collect();
        let still_coming = |(_, picture): &(Look, Picture)| *picture == Picture::Coming;
        if pictures.iter().any(still_coming) {
            return Looks::default();
        }
        let drawn = |(look, picture): (Look, Picture)| Some((look, picture.drawn()?));
        pictures.into_iter().filter_map(drawn).collect()
    }

    fn picture(&self, avatar: Option<BlobId>) -> Picture {
        let Some(blob) = avatar else {
            return Picture::Unset;
        };
        if self.is_unasked(blob) {
            self.wanted.note(|blobs| blobs.insert(blob));
        }
        match self.held.get(&blob) {
            Some(read) => read.clone().map_or(Picture::Unset, Picture::Drawn),
            None => Picture::Coming,
        }
    }

    fn is_unasked(&self, blob: BlobId) -> bool {
        let is_asked_again = self.heads.is_some() && self.unanswered.contains(&blob);
        !is_asked_again && !self.held.contains_key(&blob) && !self.reading.contains_key(&blob)
    }

    fn read(&mut self, id: BlobId, cx: &mut Context<Self>) {
        let ask = cx.host().ask::<BlobGet>(blob_get_id(&id));
        let task = cx.spawn(async move |this, cx| {
            let answer = ask.await;
            let lost = answer.as_ref().is_err_and(unanswered);
            let picture = answer.ok().flatten().and_then(|bytes| {
                let format = crate::picture::picture_format(&bytes)?;
                Some(Arc::new(Image::from_bytes(format, bytes)))
            });
            let _ = this.update(cx, |portraits, cx| {
                portraits.reading.remove(&id);
                if lost {
                    portraits.unanswered.insert(id);
                    return portraits.follow_heads(cx);
                }
                portraits.unanswered.remove(&id);
                if portraits.unanswered.is_empty() {
                    portraits.heads = None;
                }
                portraits.held.insert(id, picture);
                cx.notify();
            });
        });
        self.reading.insert(id, task);
    }

    fn follow_heads(&mut self, cx: &mut Context<Self>) {
        if self.heads.is_some() {
            return;
        }
        let host = cx.host();
        self.heads = Some(cx.spawn(async move |this, cx| {
            let mut again = AskAgain::new(host);
            while again.due().await {
                if this.update(cx, Self::ask_again).is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |portraits, _| portraits.heads = None);
        }));
    }

    fn ask_again(&mut self, cx: &mut Context<Self>) {
        let resting = (self.unanswered.iter()).filter(|id| !self.reading.contains_key(id));
        for id in resting.copied().collect::<Vec<_>>() {
            self.read(id, cx);
        }
    }
}

/// What an account's picture is read with, and asked again with where no node answered.
pub(crate) const READ_WITH: [Capability; 3] =
    [Capability::Blob, Capability::Chain, Capability::Host];

/// The faces of the accounts a view shows, as its `Accounts` hold them: drawing one not read yet
/// is what asks for it.
#[derive(Clone, Default)]
pub struct Faces {
    pub(crate) names: Names,
    pub(crate) portraits: Option<Entity<Portraits>>,
    /// Which of `READ_WITH` their view's manifest leaves out, so that the app refuses it.
    pub(crate) undeclared: Option<Capability>,
}

impl Faces {
    pub fn names(&self) -> &Names {
        &self.names
    }

    pub fn portraits(&self) -> Option<&Entity<Portraits>> {
        let undeclared = self.undeclared;
        debug_assert_eq!(undeclared, None, "a view that draws faces declares this");
        self.portraits.as_ref()
    }

    /// The name account `account` goes by, once it is known.
    pub fn name(&self, account: AccountNumber) -> Option<&str> {
        self.names.name(&Principal::Account(account))
    }

    pub fn of(&self, account: AccountNumber) -> Wearer {
        match self.names.read(account) {
            Read::Coming => Wearer::unknown(),
            Read::Nobody => Wearer {
                being: Known::Unsaid,
                name: unnamed(&Principal::Account(account)).into(),
                picture: Picture::Unset,
            },
            Read::Is(face) => self.wearing(face),
        }
    }

    /// The one whose face a view already holds as identity shows it, from `Who` or `Find`; of an
    /// account's own record ask [`Faces::of`], since a record says nothing of the picture the network
    /// lends.
    pub fn wearing(&self, shown: &identity_role::Known) -> Wearer {
        Card::from(shown).worn(self.portraits())
    }

    /// Account `account`'s face at `stirs`; its first draw reads the pictures it shows for that.
    pub fn stirring(&self, account: AccountNumber, stirs: Option<Stirs>) -> Worn {
        let wearer = self.of(account);
        let looks = match (self.names.read(account), &self.portraits) {
            (Read::Is(face), Some(portraits)) if stirs.is_some() => {
                let shown = face.looks.clone();
                portraits.tells(move |portraits| portraits.looks(&shown))
            }
            _ => Looks::default(),
        };
        Worn {
            wearer,
            stirs,
            looks,
        }
    }

    /// The one who did something: an account's, or the chain's own.
    pub fn by(&self, principal: &Principal) -> Wearer {
        match principal {
            Principal::Account(account) => self.of(*account),
            Principal::Root => Wearer::chain(),
        }
    }

    pub fn same_as(&self, other: &Self) -> bool {
        self.names == other.names && self.portraits.is_some() == other.portraits.is_some()
    }
}
