//! The README says what each name of the wire does, so none enters without its row there.
use std::collections::BTreeSet;

use crate::methods;

const README: &str = include_str!("../../README.md");

fn section(from: &str, to: &str) -> &'static str {
    let (_, rest) = README.split_once(from).expect("the section opens");
    let (section, _) = rest.split_once(to).expect("the section ends");
    section
}

fn rows(section: &str) -> BTreeSet<&str> {
    let mut names = BTreeSet::new();
    for line in section.lines() {
        let Some((name, said)) = line
            .strip_prefix("| `")
            .and_then(|row| row.split_once("` | "))
        else {
            continue;
        };
        assert!(
            !said.trim_end_matches(" |").is_empty(),
            "{name} says nothing"
        );
        assert!(names.insert(name), "{name} has two rows");
    }
    names
}

#[test]
fn every_name_a_view_asks_by_has_its_row() {
    let said = rows(section("## What a view asks\n", "### Names that went\n"));
    let asked = methods::ALL.iter().copied().collect::<BTreeSet<_>>();
    assert_eq!(said, asked);
}

#[test]
fn every_former_name_has_the_one_in_its_place() {
    let said = rows(section(
        "### Names that went\n",
        "### Names nothing took over\n",
    ));
    let former = methods::former::ALL
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    assert_eq!(said, former);
}

#[test]
fn a_name_ends_only_with_what_it_leaves_an_older_view_without() {
    let said = rows(section(
        "### Names nothing took over\n",
        "## What a view draws",
    ));
    let gone = methods::GONE.iter().copied().collect::<BTreeSet<_>>();
    assert_eq!(said, gone);
}
