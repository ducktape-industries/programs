use super::*;
use crate::methods::Haptic;
use crate::slots::Kind;
use gpui::{CursorStyle, Role};

impl Interactivity {
    pub(crate) fn shows_a_hand_where_it_answers(&mut self, touch: bool) {
        let has_a_pointer = !touch;
        let shows_a_hand =
            has_a_pointer && (self.interactions.as_ref()).is_some_and(|it| it.answers_a_press());
        if shows_a_hand {
            (self.base_style.mouse_cursor).get_or_insert(CursorStyle::PointingHand);
        }
    }

    pub(crate) fn into_wire(
        self: Box<Self>,
        lowering: &mut Lowering<'_>,
    ) -> Option<Box<wire::Interactivity>> {
        let identified = self.id.is_some();
        self.interactions
            .map(|interactions| interactions.into_wire(identified, lowering))
    }
}

impl Interactions {
    fn answers_a_press(&self) -> bool {
        let is_slid = self.pans.is_some();
        !self.on_click.is_empty() && !is_slid && answers_a_press(self.role, &self.aria)
    }

    fn into_wire(
        mut self: Box<Self>,
        identified: bool,
        lowering: &mut Lowering<'_>,
    ) -> Box<wire::Interactivity> {
        let consumes_keys_at_rest = self.hears_its_shortcuts(lowering);
        if let Some(handle) = &self.scroll_handle
            && identified
        {
            handle.track(lowering.slots(), lowering.current_path());
        }
        if self.dense && identified {
            lowering.mark_dense();
        }
        let answers = self.answers_a_press();
        let mut aria = self.aria;
        if !self.a11y_actions.is_empty() {
            let offered: std::rc::Rc<[i32]> =
                aria.custom_actions.iter().map(|(id, _)| *id).collect();
            aria.actions = self
                .a11y_actions
                .into_iter()
                .map(|(action, listener)| {
                    let listener = std::cell::RefCell::new(listener);
                    let offered = offered.clone();
                    let route = lowering.route(
                        Kind::Action(action),
                        move |data: &Option<wire::ActionData>,
                              window: &mut Window,
                              app: &mut App| {
                            if let Some(wire::ActionData::CustomAction(id)) = data
                                && !offered.contains(id)
                            {
                                return;
                            }
                            (listener.borrow_mut())(data.as_ref(), window, app)
                        },
                    );
                    (action, route)
                })
                .collect();
        }
        let detent = self.detent || lowering.touch() && is_a_row(self.role);
        let has_a_look = self.active.is_some()
            || (self.motion.as_ref()).is_some_and(|motion| motion.press.is_some());
        let active = match lowering.touch() && detent && answers && !has_a_look {
            true => Some(Box::new(crate::design::held_down())),
            false => self.active,
        };
        let tooltip = self.tooltip.map(|tooltip| {
            let request = lowering.tooltip(tooltip.build);
            wire::Tooltip {
                request,
                hoverable: tooltip.hoverable,
            }
        });
        Box::new(wire::Interactivity {
            role: self.role,
            aria,
            focusable: self.focusable,
            tab_stop: self.tab_stop.or(self.focusable.then_some(true)),
            tab_index: self.tab_index,
            tab_group: self.tab_group,
            focus: self.focus.map(|style| lowering.style(&style)),
            in_focus: self.in_focus.map(|style| lowering.style(&style)),
            focus_within: self.focus_within.map(|style| lowering.style(&style)),
            retired_scroll_overlay: None,
            focus_visible: match self.focus_visible {
                Some(style) => Some(lowering.style(&style)),
                None => self
                    .focusable
                    .then(|| lowering.style(&crate::design::focus_ring(lowering.theme().accent))),
            },
            focus_handle: self.focus_handle.map(|handle| handle.id),
            occlude: self.occlude,
            block_mouse_except_scroll: self.block_mouse_except_scroll,
            hover_listener_mode: match self.hover_listener_mode {
                gpui::HoverListenerMode::InputModalityAware => {
                    wire::HoverListenerMode::InputModalityAware
                }
                gpui::HoverListenerMode::InputModalityIndependent => {
                    wire::HoverListenerMode::InputModalityIndependent
                }
            },
            group: self.group,
            hover: self.hover.map(|style| lowering.style(&style)),
            file_drag_over: self.file_drag_over.map(|style| lowering.style(&style)),
            active: active.map(|style| lowering.style(&style)),
            group_hover: self
                .group_hover
                .map(|(group, style)| wire::GroupRefinement {
                    group,
                    style: lowering.style(&style),
                }),
            group_active: self
                .group_active
                .map(|(group, style)| wire::GroupRefinement {
                    group,
                    style: lowering.style(&style),
                }),
            on_click: match answers {
                true => route_felt(self.on_click, lowering, Kind::Click, Haptic::Touch, |_| {
                    true
                }),
                false => route_plain(self.on_click, lowering, Kind::Click),
            },
            on_aux_click: route_felt(
                self.on_aux_click,
                lowering,
                Kind::AuxClick,
                Haptic::Catch,
                |app| app.inner.dirty.get(),
            ),
            consumes_click: self.consumes_click,
            on_mouse_down: route_buttons(
                self.mouse_down,
                lowering,
                Kind::MouseDown,
                |e: &gpui::MouseDownEvent| e.button,
            ),
            capture_mouse_down: route_plain(
                self.capture_mouse_down,
                lowering,
                Kind::CaptureMouseDown,
            ),
            on_mouse_down_out: route_plain(self.mouse_down_out, lowering, Kind::MouseDownOut),
            on_mouse_up: route_buttons(
                self.mouse_up,
                lowering,
                Kind::MouseUp,
                |e: &gpui::MouseUpEvent| e.button,
            ),
            capture_mouse_up: route_plain(self.capture_mouse_up, lowering, Kind::CaptureMouseUp),
            on_mouse_up_out: route_buttons(
                self.mouse_up_out,
                lowering,
                Kind::MouseUpOut,
                |e: &gpui::MouseUpEvent| e.button,
            ),
            on_mouse_pressure: route_plain(self.mouse_pressure, lowering, Kind::MousePressure),
            capture_mouse_pressure: route_plain(
                self.capture_mouse_pressure,
                lowering,
                Kind::CaptureMousePressure,
            ),
            on_mouse_move: route_plain(self.mouse_move, lowering, Kind::MouseMove),
            on_mouse_exit: route_plain(self.mouse_exit, lowering, Kind::MouseExit),
            on_press_cancel: route_plain(self.press_cancel, lowering, Kind::PressCancel),
            on_scroll_wheel: route_plain(self.scroll_wheel, lowering, Kind::ScrollWheel),
            on_pinch: route_plain(self.pinch, lowering, Kind::Pinch),
            capture_pinch: route_plain(self.capture_pinch, lowering, Kind::CapturePinch),
            on_key_down: route_plain(self.key_down, lowering, Kind::KeyDown),
            capture_key_down: route_plain(self.capture_key_down, lowering, Kind::CaptureKeyDown),
            on_key_up: route_plain(self.key_up, lowering, Kind::KeyUp),
            capture_key_up: route_plain(self.capture_key_up, lowering, Kind::CaptureKeyUp),
            on_modifiers_changed: route_plain(
                self.modifiers_changed,
                lowering,
                Kind::ModifiersChanged,
            ),
            consumes_keys: self.consumes_keys,
            consumes_own_keys: self.consumes_own_keys,
            consumes_keys_at_rest,
            on_hover: self
                .on_hover
                .map(|listener| lowering.route(Kind::Hover, listener)),
            on_file_drop_exit: route_plain(self.on_file_drop_exit, lowering, Kind::FileDropExit),
            on_file_drop: route_plain(self.on_file_drop, lowering, Kind::FileDrop),
            tooltip,
            on_back: self
                .on_back
                .map(|listener| lowering.route(Kind::Back, listener)),
            page: self.page,
            pans: self.pans,
            title_row: self.title_row,
            detent,
            full_bleed: self.full_bleed,
            stays: self.stays,
            resource: self.resource,
            scrolls: self.scrolls.map(crate::element::wire_id),
            leads: self.leads.map(crate::element::wire_id),
            on_focus_within: self
                .on_focus_within
                .map(|listener| lowering.route(Kind::FocusWithin, listener)),
            motion: self
                .motion
                .map(|motion| Box::new(motion.into_wire(lowering))),
        })
    }
}

impl Interactions {
    fn hears_its_shortcuts(&mut self, lowering: &Lowering<'_>) -> Vec<SharedString> {
        let mut at_rest = Vec::new();
        for heard in std::mem::take(&mut self.shortcuts) {
            let keys = heard.shortcut.written(lowering.app_state());
            let consumed = match (heard.hears, heard.shortcut.is_for_rest()) {
                (Hears::Itself, _) => &mut self.consumes_own_keys,
                (_, true) => &mut at_rest,
                (_, false) => &mut self.consumes_keys,
            };
            consumed.extend(keys);
            let listeners = match heard.hears {
                Hears::First => &mut self.capture_key_down,
                Hears::Within | Hears::Itself => &mut self.key_down,
            };
            listeners.push(heard.listener());
        }
        at_rest
    }
}

/// Whether a press is answered to the hand: not on what is read or on what says it is off. The one
/// picked already answers as any does, since only the view knows what else its press does, such as
/// closing the sheet it stands in. What a finger slides (`design::slide_to`) takes no press of one,
/// and is never asked.
fn answers_a_press(role: Option<Role>, aria: &wire::Aria) -> bool {
    aria.disabled != Some(true) && !is_read(role)
}

pub(crate) fn is_read(role: Option<Role>) -> bool {
    matches!(role, Some(Role::Document | Role::Figure | Role::Article))
}

/// Whether what the node says it is makes it one of the rows of a list to pick from.
fn is_a_row(role: Option<Role>) -> bool {
    matches!(
        role,
        Some(
            Role::ListBoxOption
                | Role::TreeItem
                | Role::MenuItem
                | Role::MenuItemCheckBox
                | Role::MenuItemRadio
        )
    )
}

/// A finger's press that is felt as `haptic` where it did something, unless what it did said a feel
/// of its own. Every press of a view comes through here, so no view says these.
fn route_felt<E: 'static>(
    listeners: Vec<EventListener<E>>,
    lowering: &Lowering<'_>,
    kind: Kind,
    haptic: Haptic,
    did_something: fn(&App) -> bool,
) -> Option<u32> {
    (!listeners.is_empty()).then(|| {
        lowering.route(kind, move |event: &E, window, app| {
            feel(haptic, did_something, app, |app| {
                for listener in &listeners {
                    listener(event, window, app);
                }
            });
        })
    })
}

/// Runs what a finger's press does and says `haptic` for it, by [`route_felt`]'s rule.
pub(crate) fn feel(
    haptic: Haptic,
    did_something: fn(&App) -> bool,
    app: &mut App,
    does: impl FnOnce(&mut App),
) {
    let (host, dirty) = (app.host(), app.inner.dirty.replace(false));
    let felt = host.felt();
    does(app);
    if app.touch() && did_something(app) && host.felt() == felt {
        host.feel_for_the_view(haptic);
    }
    app.inner.dirty.set(dirty | app.inner.dirty.get());
}

fn route_plain<E: 'static>(
    listeners: Vec<EventListener<E>>,
    lowering: &Lowering<'_>,
    kind: Kind,
) -> Option<u32> {
    (!listeners.is_empty()).then(|| {
        lowering.route(kind, move |event: &E, window, app| {
            for listener in &listeners {
                listener(event, window, app);
            }
        })
    })
}

fn route_buttons<E: 'static>(
    listeners: Vec<ButtonBinding<E>>,
    lowering: &Lowering<'_>,
    kind: Kind,
    button: fn(&E) -> MouseButton,
) -> Option<u32> {
    (!listeners.is_empty()).then(|| {
        lowering.route(kind, move |event: &E, window, app| {
            for binding in &listeners {
                if binding.button.is_none_or(|wanted| wanted == button(event)) {
                    (binding.listener)(event, window, app);
                }
            }
        })
    })
}
