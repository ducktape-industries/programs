use super::*;

pub(super) fn sanitize_interactivity(
    interactivity: &mut Interactivity,
    walk: &Walk,
) -> Result<(), &'static str> {
    interactivity.aria.sanitize();
    interactivity.role = crate::aria::view_role(interactivity.role);
    let aria = &mut interactivity.aria;
    if interactivity.role == Some(gpui::Role::Heading)
        && aria.level.is_some_and(|level| !(1..=6).contains(&level))
    {
        aria.level = None;
    }
    aria.active_descendant &= !interactivity.focusable && interactivity.focus_handle.is_none();
    if let Some(motion) = interactivity.motion.as_deref_mut() {
        motion.sanitize();
    }
    for style in interactivity.styles() {
        walk.style(style)?;
    }
    let decided_by_pointer = [interactivity.hover, interactivity.file_drag_over]
        .into_iter()
        .flatten()
        .chain(interactivity.group_hover.as_ref().map(|group| group.style));
    if decided_by_pointer
        .into_iter()
        .any(|style| walk.sets_display(style))
    {
        return Err("a style the pointer decides sets display");
    }
    let mut keys = interactivity
        .consumes_keys
        .iter()
        .chain(&interactivity.consumes_own_keys)
        .chain(&interactivity.consumes_keys_at_rest);
    let os = gpui::OperatingSystem::Unknown;
    if keys.any(|key| gpui::Keystroke::parse_with_os(key, os).is_err()) {
        return Err("a consumed key gpui cannot read");
    }
    if interactivity.consumes_click && interactivity.on_click.is_none() {
        return Err("consumes a click it does not take");
    }
    Ok(())
}
