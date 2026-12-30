use super::*;

#[test]
fn variants_only_append() {
    let ops = ["Offer", "Found", "Commit", "Seal", "SealToWords", "CarryOn"];
    assert_eq!(describe::variants::<Op>(), ops);
    let asked = [
        "Keys",
        "Stand",
        "Group",
        "Commits",
        "Welcome",
        "Packages",
        "AtEpoch",
        "Versions",
        "Words",
        "WordsToSeal",
    ];
    assert_eq!(describe::variants::<Query>(), asked);
    assert_eq!(describe::variants::<Reply>(), asked);
    assert_eq!(describe::variants::<Stand>(), ["Live", "Replaced", "Left"]);
    assert_eq!(describe::variants::<Carried>(), ["Same", "Next"]);
    assert_eq!(describe::variants::<Under>(), ["Epoch", "Version"]);
    assert_eq!(describe::variants::<Ask>(), ["Open", "Wait"]);
    assert_eq!(
        describe::variants::<Answer>(),
        ["Plain", "Waiting", "Broken", "Ready"]
    );
}

#[test]
fn what_a_secret_is_bound_to_reads_the_same_for_good() {
    let under = Under::Epoch {
        generation: 1,
        epoch: 2,
    };
    let at_an_epoch = [
        &[22, 0, 0, 0][..],
        b"ducktape/mls/secret/v1",
        &[3, 0, 0, 0],
        b"net",
        &15u64.to_le_bytes(),
        &4u32.to_le_bytes(),
        &[0],
        &1u64.to_le_bytes(),
        &2u64.to_le_bytes(),
    ];
    assert_eq!(secret_bound_to(b"net", 15, 4, under), at_an_epoch.concat());
    let below = secret_bound_to(b"net", 15, 4, Under::Version(5));
    assert!(below.ends_with(&[1, 5, 0, 0, 0]));
    let for_words = [
        &[21, 0, 0, 0][..],
        b"ducktape/mls/words/v1",
        &[3, 0, 0, 0],
        b"net",
        &15u64.to_le_bytes(),
        &4u32.to_le_bytes(),
    ];
    assert_eq!(words_bound_to(b"net", 15, 4), for_words.concat());
    assert_eq!(place(15), "mls/15");
}
