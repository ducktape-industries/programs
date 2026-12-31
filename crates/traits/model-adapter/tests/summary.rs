//! A public count is made only from numbers, even when the adapter says more about a broken stream.
use model_adapter_trait::summary::public_counts;
use model_wire::{Class, Failure, SummaryEvent};

#[test]
fn a_dropped_summary_can_repeat_a_count_but_not_the_providers_words() {
    let counts =
        |why: &str| public_counts(&SummaryEvent::Failed(Failure::new(Class::Dropped, why)));
    for why in [
        "the model's reply ended after 7 events, before the model finished it",
        "the summary's stream ended after 7 events, before the model finished it",
        "summary: provider events=7, characters=22, trailing blanks=2",
    ] {
        assert_eq!(counts(why).as_deref(), Some(why));
        assert_eq!(counts(&format!("{why}: private words")), None);
    }
    assert_eq!(
        counts("the model called a private tool after 7 events"),
        None
    );
}
