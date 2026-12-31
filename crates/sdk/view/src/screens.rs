//! What a program's view calls itself and the screens it offers, as the manifest in the program's code says them: the
//! names the app's rail and the sidebar show, so a link to a screen reads by the same ones (`labels`).
use borsh::{BorshDeserialize, BorshSerialize};

use crate::wire::manifest::{self, Manifest, SaidText, Says};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Screens {
    name: Text,
    about: Text,
    places: Vec<(String, Text)>,
    icon: String,
}

/// A text of the manifest, and what a network knows its pack by and it says in each language where the view brings any
/// but English.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
struct Text {
    english: String,
    said: Option<(String, SaidText)>,
}

impl Text {
    fn of(says: &Says, english: String) -> Text {
        let said = says.text(&english).cloned();
        Text {
            english,
            said: said.map(|said| (says.of.clone(), said)),
        }
    }

    /// In the language spoken, as the view itself would say it.
    fn now(&self) -> &str {
        match &self.said {
            Some((of, said)) => ::design::sentence::carried(of, &said.name, &said.lines),
            None => &self.english,
        }
    }
}

impl Screens {
    /// None for a manifest this build does not read.
    pub(crate) fn read(section: &[u8]) -> Option<Screens> {
        let text = std::str::from_utf8(section).ok()?;
        let Manifest {
            name,
            description,
            icon,
            ..
        } = Manifest::parse(text)?;
        let says = manifest::says(text);
        let places = manifest::places(text).into_iter();
        let places = places.map(|place| (place.route, Text::of(&says, place.name)));
        Some(Screens {
            places: places.collect(),
            name: Text::of(&says, name),
            about: Text::of(&says, description),
            icon,
        })
    }

    pub(crate) fn name(&self) -> &str {
        self.name.now()
    }

    pub(crate) fn title(&self) -> Option<&str> {
        Some(self.name()).filter(|title| !title.trim().is_empty())
    }

    pub(crate) fn name_in_english(&self) -> &str {
        &self.name.english
    }

    /// What the view is for, none where it does not say.
    pub(crate) fn about(&self) -> Option<&str> {
        Some(self.about.now()).filter(|about| !about.is_empty())
    }

    /// The icon the view is listed with, by the name one is drawn by, none where it names none.
    pub(crate) fn icon(&self) -> Option<&str> {
        self.icon.strip_prefix("icons/")?.strip_suffix(".svg")
    }

    /// What the view calls the screen a link's path opens, none for a path that is no screen it offers by name.
    pub(crate) fn place(&self, path: &[String]) -> Option<&str> {
        let route = path.join("/");
        let (_, name) = self.places.iter().find(|(place, _)| *place == route)?;
        Some(name.now())
    }
}
