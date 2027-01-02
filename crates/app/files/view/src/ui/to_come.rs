//! What stands where a folder, a file or a history has not been read yet, under a pointer and a
//! finger alike.
use view::design::Lead;
use view::design::placeholder::{PAGE, ROWS};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Kit;

fn coming<'a>(id: &'static str, said: &'static str, k: &'a Kit) -> design::Coming<'a> {
    design::coming(id, said, &k.ladder, &k.theme)
}

pub(crate) fn few_lines(id: &'static str, said: &'static str, k: &Kit) -> Stateful<Div> {
    coming(id, said, k).inset().said(ROWS).build()
}

pub(crate) fn folder(is_a_card: bool, k: &Kit) -> AnyElement {
    let folder = coming("files-folder-reading", say!(reading_folder), k);
    let many = match is_a_card {
        true => ROWS,
        false => PAGE,
    };
    let folder = match k.ladder.touch {
        true => folder.rows(Lead::Icon, many),
        false => folder.names(Lead::Icon, many),
    };
    folder.build().into_any_element()
}

pub(crate) fn file(k: &Kit) -> AnyElement {
    let file = coming("files-file-reading", say!(reading_file), k);
    file.head(Lead::Icon).said(PAGE).build().into_any_element()
}

pub(crate) fn linked(k: &Kit) -> AnyElement {
    let linked = coming("files-linked-reading", say!(reading), k);
    linked
        .head(Lead::Icon)
        .said(PAGE)
        .build()
        .into_any_element()
}

pub(crate) fn history(id: &'static str, k: &Kit) -> AnyElement {
    let history = coming(id, say!(reading_history), k);
    history.rows(Lead::Icon, PAGE).build().into_any_element()
}

pub(crate) fn snapshot(k: &Kit) -> AnyElement {
    let snapshot = coming("files-snapshot-reading", say!(reading_snapshot), k);
    let snapshot = snapshot.head(Lead::Nothing).facts(4);
    snapshot.rows(Lead::Icon, PAGE).build().into_any_element()
}

pub(crate) fn found(k: &Kit) -> AnyElement {
    let found = coming("files-found-reading", say!(looking_for_it), k);
    found.rows(Lead::Icon, PAGE).build().into_any_element()
}
