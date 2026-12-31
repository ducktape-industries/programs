//! `roads.toml`, read.
use std::sync::LazyLock;

use serde::Deserialize;

const LISTED: &str = include_str!("../roads.toml");

/// Where a road begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Of {
    /// What a page, or what stands in for it while it is closed, asks the app.
    Page,
    /// What a page puts into what it draws.
    Drawn,
    /// An op of identity's that a page has the person's key sign.
    Identity,
    /// What a program's code asks the network it runs on.
    Chain,
    /// What a program's code may do on a computer it is placed on.
    Computer,
    /// What that code asks the halo there.
    Ask,
    /// A way round these, which no list in the code names.
    Around,
}

/// One road out of a program: open until something closes it, or closed, the person being asked or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Road {
    pub of: Of,
    pub name: String,
    pub open_until: Option<String>,
    pub asked: bool,
}

impl Road {
    pub fn is_open(&self) -> bool {
        self.open_until.is_some()
    }

    pub fn name_in_the_code(&self) -> &str {
        self.op_and_part()
            .map_or(self.name.as_str(), |(whole, _)| whole)
    }

    pub fn op_and_part(&self) -> Option<(&str, &str)> {
        self.name.split_once('/')
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    road: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    of: Of,
    names: Vec<String>,
    open_until: Option<String>,
    #[serde(default)]
    asked: bool,
    why: String,
}

impl Row {
    fn roads(self) -> impl Iterator<Item = Road> {
        let is_said_twice = self.asked && self.open_until.is_some();
        assert!(!is_said_twice, "open or asked, not both: {:?}", self.names);
        assert!(!self.why.is_empty(), "no reason: {:?}", self.names);
        let Row {
            of,
            open_until,
            asked,
            ..
        } = self;
        self.names.into_iter().map(move |name| Road {
            of,
            name,
            open_until: open_until.clone(),
            asked,
        })
    }
}

static ROADS: LazyLock<Vec<Road>> = LazyLock::new(|| {
    let list: List = toml::from_str(LISTED).expect("roads.toml reads as a list of roads");
    list.road.into_iter().flat_map(Row::roads).collect()
});

pub fn roads(of: Of) -> impl Iterator<Item = &'static Road> {
    ROADS.iter().filter(move |road| road.of == of)
}

pub fn road(of: Of, name: &str) -> &'static Road {
    let listed = roads(of).find(|road| road.name == name);
    listed.unwrap_or_else(|| panic!("roads.toml lists no {name}"))
}
