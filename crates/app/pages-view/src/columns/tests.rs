//! Column widths: a column no one sized shares what the kept ones leave, whatever it holds, and
//! is never narrower than the least it is given; kept widths are drawn as kept; a drag moves one
//! column and stops at its insets; and a table slides only while its columns reach past the page,
//! its bar with it.
use super::*;

fn widths(count: usize, kept: &[u32], room: f32, least: f32) -> Vec<f32> {
    Columns::of(count, kept, least).in_a_room(room)
}

fn close(drawn: &[f32], wanted: &[f32]) -> bool {
    let same_count = drawn.len() == wanted.len();
    let each_close =
        (drawn.iter().zip(wanted)).all(|(drawn, wanted)| (drawn - wanted).abs() < 1e-4);
    same_count & each_close
}

#[test]
fn columns_no_one_sized_share_the_room_equally() {
    assert!(close(&widths(3, &[], 12., 0.5), &[4., 4., 4.]));
    assert!(widths(0, &[], 12., 0.5).is_empty());
}

#[test]
fn columns_without_a_kept_width_share_what_the_kept_ones_leave_so_a_narrowed_table_fits() {
    let drawn = widths(3, &[200], 12., 0.5);
    assert!(close(&drawn, &[2., 5., 5.]), "{drawn:?}");
    let gained_columns = widths(4, &[1500, 1500], 40., 0.5);
    assert!(
        close(&gained_columns, &[15., 15., 5., 5.]),
        "{gained_columns:?}"
    );
    let all_kept = widths(2, &[250, 1200], 40., 0.5);
    assert!(close(&all_kept, &[2.5, 12.]), "{all_kept:?}");
}

#[test]
fn a_column_without_a_kept_width_is_never_narrower_than_the_least() {
    let drawn = widths(3, &[1000], 12., 0.5);
    assert!(close(&drawn, &[10., 1., 1.]), "{drawn:?}");
    let widened_past_the_page = widths(3, &[1300], 12., 0.5);
    assert!(
        close(&widened_past_the_page, &[13., 0.5, 0.5]),
        "{widened_past_the_page:?}"
    );
}

#[test]
fn a_table_lays_its_lines_out_no_narrower_than_the_kept_columns_and_the_least_of_the_others() {
    let narrowest = |kept: &[u32]| Columns::of(3, kept, 0.5).narrowest();
    assert_eq!(narrowest(&[]), 1.5);
    assert_eq!(narrowest(&[1000]), 11.);
    assert_eq!(narrowest(&[1000, 200, 300]), 15.);
    assert!(Columns::of(3, &[1000], 0.5).some_share());
    assert!(!Columns::of(3, &[1000, 200, 300], 0.5).some_share());
}

#[test]
fn a_table_is_slid_only_where_what_stands_beside_it_leaves_its_columns_too_little_room() {
    let table = Table {
        columns: Columns::of(4, &[], 5.),
        beside: 3.,
        least_lane: Rems(0.),
    };
    let slid = |across: f32, showing| {
        let page = Page {
            across,
            column: across,
            left: 0.,
        };
        table.slid_on(page, SlidTo { rems: 2., showing }).slide
    };
    assert_eq!(slid(23., None), Slide::default());
    assert_eq!(slid(22., None), Slide { rems: 1., most: 1. });
    assert_eq!(slid(18., None), Slide { rems: 2., most: 5. });
    assert_eq!(slid(18., Some(3)), Slide { rems: 5., most: 5. });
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

#[test]
fn a_table_slides_the_ways_it_has_columns_left_to_show_and_one_sharing_its_page_nowhere() {
    let ways = |rems: f32, most: f32| Slide { rems, most }.slides();
    assert_eq!(ways(0., 0.), Slides::Nowhere);
    assert_eq!(ways(0., 8.), Slides::OneWay(Pans::Left));
    assert_eq!(ways(3., 8.), Slides::EitherWay);
    assert_eq!(ways(8., 8.), Slides::OneWay(Pans::Right));
    for columns in 1..40 {
        for tenth in 100..400 {
            let room = tenth as f32 / 10.;
            let shared = widths(columns, &[], room, 0.);
            assert_eq!(Slide::of(5., &shared, room).slides(), Slides::Nowhere);
        }
    }
    let narrowed = Slide::of(9., &[10., 10.], 12.);
    assert_eq!(narrowed.slides(), Slides::OneWay(Pans::Right));
}

#[test]
fn the_bar_under_a_table_is_as_long_as_what_is_in_sight_and_a_drag_along_it_reaches_the_end() {
    let bar = |rems: f32, shortest: f32| Bar::of(Slide { rems, most: 30. }, 10., shortest);
    let (start, end) = (bar(0., 1.), bar(30., 1.));
    assert_eq!((start.before, start.thumb), (0., 2.5));
    assert_eq!(end.before + end.thumb, 10.);
    assert_eq!(end.before * end.slid_by_a_rem, 30.);
    assert_eq!(bar(0., 4.).thumb, 4.);
}

#[test]
fn a_column_the_keys_come_to_is_slid_into_sight_and_no_further() {
    let widths = [10., 10., 10.];
    let at = |rems: f32, column: usize, room: f32| {
        Slide::of(rems, &widths, room)
            .showing(column, &widths, room)
            .rems
    };
    assert_eq!(at(0., 1, 12.), 8., "its end reaches the page's edge");
    assert_eq!(at(8., 1, 12.), 8., "in sight already");
    assert_eq!(at(18., 0, 12.), 0., "back to its start");
    assert!(at(0., 0, 12.).is_sign_positive(), "the start is one place");
    assert_eq!(at(0., 2, 6.), 20., "wider than the page, from its start");
}
