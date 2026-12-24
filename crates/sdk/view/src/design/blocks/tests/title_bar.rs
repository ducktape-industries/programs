use super::*;

#[test]
fn only_a_touch_action_supplies_the_vertical_space() {
    let theme = Theme::light();
    let (plain, styles) = lower_styled(title_bar("Title", None, &TOUCH, &theme));
    let pad = look(&plain, &styles).padding;
    assert_eq!(pad.left, Some(space::BLOCK.into()));
    assert_eq!(pad.top, Some(space::MD.into()));
    assert_eq!(pad.bottom, pad.top);
    for ladder in [&POINTER, &TOUCH] {
        let action = div().size(ladder.hit).into_any_element();
        let bar = title_bar("Title", Some(action), ladder, &theme);
        let (row, styles) = lower_styled(bar);
        let control = row.children().last().unwrap();
        assert_eq!(look(control, &styles).size.height, Some(ladder.hit.into()));
        let inset = look(&row, &styles).padding;
        assert_eq!(inset.left, pad.left);
        assert_eq!(inset.top, if ladder.touch { None } else { pad.top });
        assert_eq!(inset.bottom, inset.top);
    }
}
