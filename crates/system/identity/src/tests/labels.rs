//! An account link's label read the way a view reads it: through identity's own schema, page by page.
use super::*;

#[test]
fn an_account_link_reads_as_its_name_and_any_other_path_as_none() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let account = vec![alice.to_string()];
    let paths = [
        account.clone(),
        vec!["999".to_owned()],
        vec!["group".to_owned(), "5".to_owned()],
        vec!["alice".to_owned()],
    ];
    let reader = env(Origin::Root, None, 100);
    let labels = conformance::labels::read::<Identity>(&store, reader, &paths, 1);
    let named: Vec<_> = labels
        .into_iter()
        .filter(|(_, label)| label.is_some())
        .collect();
    assert_eq!(named, vec![(account, Some("Alice".to_owned()))]);
}
