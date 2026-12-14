use super::*;

#[test]
fn only_a_touch_action_supplies_the_vertical_space_in_either_section_size() {
    let theme = Theme::light();
    for (section, gap) in [(Section::REGULAR, space::MD), (Section::COMPACT, space::SM)] {
        let (plain, styles) = lower_styled(section.title_bar("Title", None, &TOUCH, &theme));
        let pad = look(&plain, &styles).padding;
        assert_eq!(pad.top, Some(gap.into()));
        assert_eq!(pad.bottom, pad.top);
        for ladder in [&POINTER, &TOUCH] {
            let action = div().size(ladder.hit).into_any_element();
            let bar = section.title_bar("Title", Some(action), ladder, &theme);
            let (row, styles) = lower_styled(bar);
            let control = row.children().last().unwrap();
            assert_eq!(look(control, &styles).size.height, Some(ladder.hit.into()));
            let inset = look(&row, &styles).padding;
            assert_eq!(inset.left, pad.left);
            assert_eq!(inset.top, if ladder.touch { None } else { pad.top });
            assert_eq!(inset.bottom, inset.top);
        }
    }
}
