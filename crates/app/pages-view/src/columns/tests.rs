//! Column widths: a word is never split, a Korean letter asks twice the room of a Latin one,
//! kept widths are drawn as kept, and a drag moves one column and stops at its cell's insets.
use super::*;

const TEXT: f32 = 1.;
const INSETS: f32 = 1.;

fn close(drawn: &[f32], wanted: &[f32]) -> bool {
    let same_count = drawn.len() == wanted.len();
    let each_close =
        (drawn.iter().zip(wanted)).all(|(drawn, wanted)| (drawn - wanted).abs() < 1e-4);
    same_count & each_close
}

#[test]
fn a_column_is_never_narrower_than_its_longest_word_whatever_its_neighbour_holds() {
    let first = asks(&["단계", "하이브리드 MLS suite"], TEXT, INSETS);
    let second = asks(
        &[
            "전환 비용",
            "기존 그룹을 새 suite로 옮기려면 모든 구성원이 새 키 묶음을 올리고 그룹을 다시 만들어야 하며, 그동안 오가는 메시지는 두 suite를 함께 다뤄야 합니다",
        ],
        TEXT,
        INSETS,
    );
    assert_eq!(first.least, 5. + INSETS);
    for room in [8., 20., 40.] {
        let drawn = widths(&[first, second], &[], room);
        assert!(drawn[0] >= first.least, "room {room}: {drawn:?}");
        assert!(drawn[1] >= second.least, "room {room}: {drawn:?}");
    }
}

#[test]
fn a_korean_letter_asks_a_whole_em_and_a_latin_letter_or_a_space_half_of_one() {
    let korean = asks(&["가나 다라"], TEXT, 0.);
    let latin = asks(&["ab cd"], TEXT, 0.);
    assert_eq!(korean.whole, 4.5);
    assert_eq!(latin.whole, 2.5);
    assert_eq!(korean.least, 2.);
    assert_eq!(latin.least, 2.);
}

#[test]
fn columns_whose_lines_all_fit_fill_the_room_by_their_longest_lines() {
    let short = Asks {
        least: 1.,
        whole: 2.,
    };
    let long = Asks {
        least: 1.,
        whole: 6.,
    };
    assert!(close(&widths(&[short, long], &[], 16.), &[4., 12.]));
}

#[test]
fn columns_too_long_for_the_room_keep_their_words_and_share_the_rest_by_what_they_lack() {
    let short = Asks {
        least: 2.,
        whole: 4.,
    };
    let long = Asks {
        least: 2.,
        whole: 20.,
    };
    let drawn = widths(&[short, long], &[], 9.);
    assert!(
        close(&drawn, &[2. + 5. * 2. / 20., 2. + 5. * 18. / 20.]),
        "{drawn:?}"
    );
    let no_room = widths(&[short, long], &[], 3.);
    assert!(close(&no_room, &[2., 2.]), "{no_room:?}");
}

#[test]
fn a_kept_width_holds_and_the_columns_without_one_share_what_it_leaves() {
    let column = Asks {
        least: 1.,
        whole: 4.,
    };
    let drawn = widths(&[column, column, column], &[500], 13.);
    assert!(close(&drawn, &[5., 4., 4.]), "{drawn:?}");
    let all_kept = widths(&[column, column], &[250, 1200], 40.);
    assert!(close(&all_kept, &[2.5, 12.]), "{all_kept:?}");
}

#[test]
fn a_kept_width_under_its_columns_longest_word_is_drawn_as_kept() {
    let column = Asks {
        least: 3.,
        whole: 9.,
    };
    assert!(close(&widths(&[column], &[100], 40.), &[1.]));
}

#[test]
fn a_dragged_column_moves_alone_stops_at_its_insets_and_keeps_hundredths_of_a_rem() {
    let mut sizing = Sizing::begun(6, 0, vec![4., 8.], 3.);
    sizing.moved = 2.5;
    assert!(close(&sizing.widths(), &[6.5, 8.]));
    assert_eq!(sizing.kept(), vec![650, 800]);
    sizing.moved = -3.;
    assert!(close(&sizing.widths(), &[3., 8.]));
    assert!(sizing.drags(&Sizing::begun(6, 0, Vec::new(), 0.)));
    assert!(!sizing.drags(&Sizing::begun(6, 1, Vec::new(), 0.)));
}
