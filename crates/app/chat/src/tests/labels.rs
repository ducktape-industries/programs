//! A room link's label read the way a view reads it: through chat's own schema, page by page.
use super::*;

#[test]
fn a_room_link_reads_as_its_name_and_a_missing_room_as_none() {
    let chat = Chat::with_channel(PostPolicy::Open);
    let general = vec!["general".to_owned()];
    let missing = vec!["nowhere".to_owned()];
    for limit in [1, 20] {
        assert_eq!(
            conformance::labels::read::<crate::Chat>(
                &chat.store,
                chat.env(Origin::Root, None),
                &[missing.clone(), general.clone()],
                limit,
            ),
            vec![
                (general.clone(), Some("#general".to_owned())),
                (missing.clone(), None),
            ]
        );
    }
}
