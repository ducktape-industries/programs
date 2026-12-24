//! One program's page: what the code behind its name declares of its view, read once for each code
//! that name comes to run, and the op being sent to it.
use abi::BlobId;
use view::methods::CarriedView;
use view::prelude::*;
use view::wire::manifest::Manifest;

use crate::sending::Sending;
use crate::state::blob_ref;

pub(crate) struct OpenProgram {
    pub(crate) name: String,
    code: Option<BlobId>,
    manifest: Loadable<Option<Manifested>>,
    pub(crate) sending: Option<Entity<Sending>>,
}

pub(crate) enum Declared<'a> {
    Reading,
    Refused(&'a Error),
    Nothing(Unlisted),
    Asks(&'a Manifest),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unlisted {
    NoCode,
    NoView,
    NoListedView,
    Unreadable,
    AsksNothing,
}

impl Unlisted {
    pub(crate) fn sentence(self) -> &'static str {
        match self {
            Unlisted::NoCode => "The node does not hold this code yet.",
            Unlisted::NoView => {
                "This program draws nothing: no view, so nothing is asked of the host."
            }
            Unlisted::NoListedView => "This app cannot read this view's manifest.",
            Unlisted::Unreadable => {
                "Its view carries a manifest this app cannot read: built for another wire, or asking a capability this app does not have."
            }
            Unlisted::AsksNothing => "Its view asks nothing of the host.",
        }
    }
}

impl OpenProgram {
    pub(crate) fn open(name: String) -> Self {
        Self {
            name,
            code: None,
            manifest: Loadable::Idle,
            sending: None,
        }
    }

    pub(crate) fn runs(&mut self, code: BlobId, cx: &mut Context<Self>) {
        if self.code == Some(code) {
            return;
        }
        self.code = Some(code);
        self.manifest = Loadable::Idle;
        let ask = cx.host().ask::<BlobManifest>(blob_ref(&code));
        cx.load(self, ask, |page| &mut page.manifest);
    }

    pub(crate) fn ask(&mut self) {
        if self.manifest.failed().is_some() {
            self.code = None;
        }
    }

    pub(crate) fn rest(&mut self) {
        self.sending = None;
    }

    pub(crate) fn blob(&self) -> Option<&Manifested> {
        self.manifest.ready()?.as_ref()
    }

    pub(crate) fn manifest(&self) -> Option<&Manifest> {
        self.blob()?.view.as_ref()?.manifest.as_ref()
    }

    pub(crate) fn declared(&self, listed: bool) -> Declared<'_> {
        let blob = match &self.manifest {
            Loadable::Idle | Loadable::Loading(_) => return Declared::Reading,
            Loadable::Failed(refusal) => return Declared::Refused(refusal),
            Loadable::Ready(blob) | Loadable::Reloading(blob, _) => blob,
        };
        let manifest = match blob.as_ref().map(|blob| &blob.view) {
            None => return Declared::Nothing(Unlisted::NoCode),
            Some(None) if listed => return Declared::Nothing(Unlisted::NoListedView),
            Some(None) => return Declared::Nothing(Unlisted::NoView),
            Some(Some(CarriedView { manifest: None, .. })) => {
                return Declared::Nothing(Unlisted::Unreadable);
            }
            Some(Some(CarriedView {
                manifest: Some(manifest),
                ..
            })) => manifest,
        };
        if manifest.capabilities.is_empty() {
            Declared::Nothing(Unlisted::AsksNothing)
        } else {
            Declared::Asks(manifest)
        }
    }
}
