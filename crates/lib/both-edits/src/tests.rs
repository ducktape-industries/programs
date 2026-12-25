use super::*;

const LIST: &str = "milk\neggs\nbread\nsalt";

const NOTE: &str = "The meeting is at three on the fifth floor.";

#[test]
fn what_only_one_of_them_changed_is_as_they_left_it() {
    let theirs = "goat milk\neggs\nbread\nsalt";
    let mine = "milk\neggs\nbread\nsea salt";
    let two = "goat milk\neggs\nbread\nsea salt";
    assert_eq!(both(LIST, theirs, LIST), theirs);
    assert_eq!(both(LIST, LIST, mine), mine);
    assert_eq!(both(LIST, theirs, mine), two);
    assert_eq!(both(LIST, mine, theirs), two);
    let removed = "eggs\nbread\nsalt";
    assert_eq!(both(LIST, removed, mine), "eggs\nbread\nsea salt");
}

#[test]
fn lines_beside_each_other_are_each_as_their_writer_left_them() {
    let theirs = "goat milk\neggs\nbread\nsalt";
    let mine = "milk\nsix eggs\nbread\nsalt";
    let added = "milk\nbutter\neggs\nbread\nsalt";
    assert_eq!(both(LIST, theirs, mine), "goat milk\nsix eggs\nbread\nsalt");
    assert_eq!(
        both(LIST, theirs, added),
        "goat milk\nbutter\neggs\nbread\nsalt"
    );
    assert_eq!(
        both(LIST, added, mine),
        "milk\nbutter\nsix eggs\nbread\nsalt"
    );
}

#[test]
fn what_both_added_at_one_place_is_all_there_the_standing_words_first() {
    let theirs = format!("{LIST}\n\nAda: call the baker");
    let mine = format!("{LIST}\n\nJess: ask for change");
    let two = format!("{LIST}\n\nAda: call the baker\nJess: ask for change");
    assert_eq!(both(LIST, &theirs, &mine), two);
    assert_eq!(both(LIST, &theirs, &theirs), theirs, "the same words once");
    let ended = both("The end.", "The end. Bye!", "The end. So long!");
    assert_eq!(ended, "The end. Bye! So long!");
}

#[test]
fn two_words_of_one_line_are_each_as_their_writer_left_them() {
    let theirs = NOTE.replace("three", "four");
    let mine = NOTE.replace("fifth", "sixth");
    let two = theirs.replace("fifth", "sixth");
    assert_eq!(both(NOTE, &theirs, &mine), two);
    assert_eq!(both(NOTE, &mine, &theirs), two);
}

#[test]
fn a_word_both_changed_stands_as_each_wrote_it_and_the_line_once() {
    let (four, five) = (NOTE.replace("three", "four"), NOTE.replace("three", "five"));
    assert_eq!(both(NOTE, &four, &five), NOTE.replace("three", "four five"));
    assert_eq!(both(NOTE, &five, &four), NOTE.replace("three", "five four"));
    assert_eq!(both(NOTE, &four, &four), four, "the same change once");
}

#[test]
fn a_line_both_wrote_anew_stands_as_each_wrote_it_never_word_between_word() {
    let theirs = "The meeting moves to Friday because of the holiday.";
    let mine = "We cancel the meeting because nobody can come.";
    let began = "The meeting is at three because of the launch.";
    assert_eq!(both(began, theirs, mine), format!("{theirs}\n{mine}"));
    let two = both("Eggs", "Six eggs", "Twelve eggs");
    assert_eq!(two, "Six eggs\nTwelve eggs");
    assert_eq!(both("", "theirs", "mine"), "theirs\nmine");
}

#[test]
fn a_line_one_removed_and_the_other_changed_stays() {
    let removed = "milk\nbread\nsalt";
    let changed = "milk\nsix eggs\nbread\nsalt";
    assert_eq!(both(LIST, removed, changed), changed);
    assert_eq!(both(LIST, changed, removed), changed);
}

#[test]
fn a_text_cleared_keeps_only_the_lines_someone_changed_since() {
    let changed = "milk\nsix eggs\nbread\nsalt";
    assert_eq!(both(LIST, changed, ""), "six eggs");
    assert_eq!(both(LIST, "", changed), "six eggs");
    assert_eq!(both(LIST, LIST, ""), "");
    assert_eq!(both(LIST, "", ""), "");
}

#[test]
fn a_text_put_in_place_of_another_leaves_the_line_someone_changed_since() {
    let changed = "milk\nsix eggs\nbread\nsalt";
    assert_eq!(
        both(LIST, changed, "Order it online."),
        "six eggs\nOrder it online."
    );
    assert_eq!(
        both(LIST, "Order it online.", changed),
        "Order it online.\nsix eggs"
    );
}

#[test]
fn words_that_come_to_stand_beside_each_other_do_not_run_together() {
    assert_eq!(both("a b c d", "a c d", "a b d"), "a d");
}

#[test]
fn past_what_is_compared_the_changed_part_is_one_change() {
    let long = |word: &str| vec![word; MOST_COMPARED].join("\n");
    let (theirs, mine) = (long("theirs"), long("mine"));
    assert_eq!(
        both(&long("began"), &theirs, &mine),
        format!("{theirs}\n{mine}")
    );
    let (began, now) = (long("began"), long("now"));
    let headed = |text: &str| format!("Head\n{text}\nTail");
    assert_eq!(
        both(
            &headed(&began),
            &headed(&now),
            &headed(&began).replace("Tail", "The tail")
        ),
        headed(&now).replace("Tail", "The tail")
    );
}

#[test]
fn a_last_line_that_ends_or_not_is_the_same_line() {
    assert_eq!(both("a\nb", "a\nb\n", "A\nb"), "A\nb\n");
    assert_eq!(both("a\nb\n", "a\nb\n", "a\nB\n"), "a\nB\n");
}

/// The next of a fixed row of numbers under `end`.
fn next(row: &mut u64, end: usize) -> usize {
    *row = row.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    ((*row >> 33) % end as u64) as usize
}

fn edited(row: &mut u64, text: &str, by: &str) -> String {
    let mut words = words(text);
    let written: Vec<String> = (0..8).map(|n| format!("{by}{n}")).collect();
    for word in written.iter().take(1 + next(row, written.len())) {
        let at = next(row, words.len() + 1);
        let to = (at + next(row, 5)).min(words.len());
        let joint = if next(row, 3) == 0 { "\n" } else { " " };
        words.splice(at..to, [joint, word, joint]);
    }
    words.concat()
}

#[test]
fn whatever_the_two_change_each_word_they_put_in_stands_once_and_none_runs_into_another() {
    let began = "a b c d\n\ne f g\nh i j k l\nm";
    let count = |text: &str, word: &str| text.split_whitespace().filter(|on| *on == word).count();
    let mut row = 1;
    for _ in 0..4_000 {
        let (stands, written) = (edited(&mut row, began, "s"), edited(&mut row, began, "w"));
        let two = both(began, &stands, &written);
        let said = || format!("{stands:?} and {written:?}: {two:?}");
        for word in stands.split_whitespace().chain(written.split_whitespace()) {
            let is_kept = (count(&stands, word) > 0) & (count(&written, word) > 0);
            let is_put_in = !began.contains(word);
            assert!(
                !is_put_in || (count(&two, word) == 1),
                "{word} of {}",
                said()
            );
            assert!(!is_kept || (count(&two, word) > 0), "{word} of {}", said());
        }
        for word in two.split_whitespace() {
            let was = count(&stands, word) + count(&written, word);
            assert!(was > 0, "{word} is nobody's: {}", said());
        }
    }
}
