//! The kit's gallery: every design component in its states, exported as frames for the design
//! system board, where each stands beside the same component drawn from `web/kit.css`.
use super::*;
use crate::faces::{Picture, Wearer};
use crate::testing::{Screen, export_screens};
use crate::{Input, TextField};
use identity_contract::{Being, Standing};

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Gallery {
    name: TextField,
    taken: TextField,
    key: TextField,
    search: TextField,
}

impl crate::View for Gallery {
    const NAME: &'static str = "Gallery";
    fn new(_: &mut Window, _: &mut crate::Context<Self>) -> Self {
        let mut gallery = Self::default();
        gallery.name.reset("Ada Lovelace");
        gallery.taken.reset("ada");
        gallery.key.reset("ed25519:7f3a91c2");
        gallery.search.reset("canvas");
        gallery
    }
}

fn none(_: &ClickEvent, _: &mut Window, _: &mut App) {}

fn worn(being: Being, name: &str) -> Wearer {
    Wearer::new(being, name.to_owned(), Picture::Unset)
}

fn person(name: &str, size: Face, theme: &Theme) -> AnyElement {
    face(worn(Being::Person, name), size, theme).into_any_element()
}

fn agent(name: &str, size: Face, theme: &Theme) -> AnyElement {
    let being = Being::Agent {
        standing: Standing::Active,
    };
    face(worn(being, name), size, theme).into_any_element()
}

fn shelf(
    id: &'static str,
    label: &'static str,
    ladder: &Ladder,
    theme: &Theme,
    items: Vec<AnyElement>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .child(section_head(id, label, ladder, theme))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(space::SM)
                .px(space::BLOCK)
                .py(space::SM)
                .children(items),
        )
}

fn choice(id: &'static str, label: &'static str) -> (ElementId, SharedString) {
    (ElementId::Name(id.into()), SharedString::from(label))
}

impl crate::Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut crate::Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let (l, t) = (&ladder, &theme);
        let shelved = |id, label, items: Vec<AnyElement>| shelf(id, label, l, t, items);
        let buttons = vec![
            button("plain", "Plain", l, t, none).into_any_element(),
            button("primary", "Primary", l, t, none)
                .kind(Kind::Primary)
                .into_any_element(),
            button("quiet", "Quiet", l, t, none)
                .kind(Kind::Quiet)
                .into_any_element(),
            button("outline", "Outline", l, t, none)
                .kind(Kind::Outline)
                .into_any_element(),
            button("danger", "Danger", l, t, none)
                .kind(Kind::Danger)
                .into_any_element(),
            button("selected", "Selected", l, t, none)
                .selected(true)
                .into_any_element(),
            button("disabled", "Disabled", l, t, none)
                .enabled(false)
                .into_any_element(),
            button("primary-disabled", "Primary off", l, t, none)
                .kind(Kind::Primary)
                .enabled(false)
                .into_any_element(),
            button("busy", "Saving…", l, t, none)
                .kind(Kind::Primary)
                .busy(true)
                .into_any_element(),
            button("small", "Small", l, t, none)
                .small()
                .into_any_element(),
            button("checked", "Checked", l, t, none)
                .checked(true)
                .into_any_element(),
            button("unchecked", "Unchecked", l, t, none)
                .checked(false)
                .into_any_element(),
        ];
        let icon_buttons = vec![
            icon_button("close", icon("x", l.icon), "Close", l, t, none).into_any_element(),
            icon_button("add", icon("plus", l.icon), "Add", l, t, none)
                .filled(Woken::Awake)
                .into_any_element(),
            icon_button("bell", icon("bell", l.icon), "Notify", l, t, none)
                .toggled(true)
                .into_any_element(),
            icon_button("off", icon("trash", l.icon), "Delete", l, t, none)
                .enabled(false)
                .into_any_element(),
        ];
        let choices = [
            choice("day", "Day"),
            choice("week", "Week"),
            choice("month", "Month"),
        ];
        let controls = vec![
            strip(
                composite("tabs", Role::TabList, "Filter")
                    .orientation(Orientation::Horizontal)
                    .wrap()
                    .active(1, 3)
                    .build()
                    .flex()
                    .child(item(
                        tab("tab-all", "All", false, l, t, none),
                        Role::Tab,
                        false,
                    ))
                    .child(item(
                        tab("tab-mine", "Mine", true, l, t, none),
                        Role::Tab,
                        true,
                    ))
                    .child(item(
                        tab("tab-done", "Done", false, l, t, none),
                        Role::Tab,
                        false,
                    )),
                l,
                t,
            )
            .into_any_element(),
            segmented("period", "Period", l, t, Some(1), choices, |_, _, _| {}).into_any_element(),
            switch("switch-on", "On", true, true, l, t, none).into_any_element(),
            switch("switch-off", "Off", false, true, l, t, none).into_any_element(),
            switch("switch-disabled", "Disabled", true, false, l, t, none).into_any_element(),
        ];
        let fields = vec![
            div()
                .w(rem(280.))
                .child(
                    field(Input::new("name", &self.name, "Name"), l, t)
                        .label("Name")
                        .caption("As others see it"),
                )
                .into_any_element(),
            div()
                .w(rem(280.))
                .child(
                    field(Input::new("taken", &self.taken, "Handle"), l, t)
                        .label("Handle")
                        .problem("That handle is taken"),
                )
                .into_any_element(),
            div()
                .w(rem(280.))
                .child(
                    field(Input::new("key", &self.key, "Key"), l, t)
                        .label("Key")
                        .mono(),
                )
                .into_any_element(),
            div()
                .w(rem(280.))
                .child(field(Input::new("search", &self.search, "Search"), l, t).lead("search"))
                .into_any_element(),
        ];
        let rows = div()
            .w_full()
            .flex()
            .flex_col()
            .child(
                row("row-person", l, t)
                    .child(person("Ada", l.avatar, t))
                    .child(
                        row_words(row_title("Ada Lovelace", l, t)).child(row_caption(
                            "ada · account 21",
                            l,
                            t,
                        )),
                    )
                    .child(chevron(l, t)),
            )
            .child(
                row("row-node", l, t)
                    .child(row_words(row_title("lat-build-1", l, t)))
                    .child(status("row-node-status", "Synced", Tone::Good, t)),
            )
            .child(div().px(space::BLOCK).child(setting_row(
                "setting",
                "Sounds",
                "Play a sound when someone mentions you",
                switch("setting-switch", "Sounds", true, true, l, t, none),
                l,
                t,
            )));
        let tags = vec![
            badge("badge-plain", "agent", l, t.muted, t.surface).into_any_element(),
            badge("badge-success", "live", l, t.success, t.success_soft).into_any_element(),
            badge("badge-warning", "behind", l, t.warning, t.warning_soft).into_any_element(),
            badge("badge-danger", "refused", l, t.danger, t.danger_soft).into_any_element(),
            badge("badge-agent", "codex", l, t.highlight, t.highlight_soft).into_any_element(),
            status("status-good", "Synced", Tone::Good, t).into_any_element(),
            status("status-warning", "Behind", Tone::Warning, t).into_any_element(),
            status("status-danger", "Down", Tone::Danger, t).into_any_element(),
            status("status-quiet", "Idle", Tone::Quiet, t).into_any_element(),
        ];
        let numbers = vec![
            figure("figure-blocks", "Blocks", "893,201", l, t)
                .note("12 a minute")
                .into_any_element(),
            figure("figure-members", "Members", "5", l, t).into_any_element(),
            div()
                .w(rem(200.))
                .flex()
                .flex_col()
                .gap(space::SM)
                .child(meter("meter-low", "Disk", "40%", 0.4, l, t))
                .child(meter("meter-warning", "Memory", "85%", 0.85, l, t))
                .child(meter("meter-full", "Queue", "100%", 1., l, t).note("Full since 09:12"))
                .into_any_element(),
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(space::XXS)
                .child(meter("line-low", "Disk", "40%", 0.4, l, t).in_a_line())
                .child(
                    meter("line-full", "Queue", "100%", 1., l, t)
                        .note("Full since 09:12")
                        .beside_the_note("As of 09:14")
                        .in_a_line(),
                )
                .into_any_element(),
        ];
        let faces = vec![
            person("Ada", l.avatar_inline, t),
            person("Ada", l.avatar, t),
            person("Ada", l.avatar_sheet, t),
            person("Ada", l.avatar_detail, t),
            agent("tech", l.avatar, t),
            agent("tech", l.avatar_sheet, t),
        ];
        let words = vec![
            heading("words-page", "Page title", 1, t).into_any_element(),
            heading("words-section", "Section title", 2, t).into_any_element(),
            quiet("Quiet words", t).into_any_element(),
            mono("a3f9c2e1").into_any_element(),
            eyebrow("Fingerprint", l, t).into_any_element(),
            link(
                "words-link",
                "forge/programs",
                "duck://duckpond/forge/programs",
                l,
                t,
            )
            .into_any_element(),
        ];
        let sheet = div()
            .w(rem(360.))
            .flex()
            .flex_col()
            .border_1()
            .border_color(t.border)
            .child(
                sheet_head("sheet-head", t)
                    .child(
                        div()
                            .text_type(l.caption)
                            .text_color(t.muted)
                            .child("ada · 2m"),
                    )
                    .child(div().text_type(l.body).child("Ship the canvas")),
            )
            .child(sheet_row("sheet-reply", "Reply", l, t, none).icon("reply"))
            .child(
                sheet_row("sheet-link", "Copy link", l, t, none)
                    .icon("link")
                    .hint("⌘L"),
            )
            .child(
                sheet_row("sheet-delete", "Delete", l, t, none)
                    .icon("trash")
                    .danger(),
            );
        let form = div()
            .w(rem(360.))
            .flex()
            .flex_col()
            .border_1()
            .border_color(t.border)
            .child(sheet_title("form-head", "Add member", l, t))
            .child(div().p(design::space::BLOCK).child(form_verbs(
                button("form-cancel", "Cancel", l, t, none).kind(Kind::Quiet),
                button("form-add", "Add", l, t, none).kind(Kind::Primary),
            )));
        let states = vec![
            div()
                .w(rem(360.))
                .h(rem(200.))
                .border_1()
                .border_color(t.border)
                .child(empty_state(
                    "empty",
                    "inbox",
                    "No messages yet",
                    "Messages posted here show up in order.",
                    l,
                    t,
                ))
                .into_any_element(),
            div()
                .w(rem(360.))
                .child(refused(
                    "read",
                    "The node could not be reached.",
                    l,
                    t,
                    none,
                ))
                .into_any_element(),
            placeholder::region(
                "loading",
                "Members",
                div()
                    .flex()
                    .flex_col()
                    .children((0..placeholder::ROWS).map(|index| {
                        row(("loading-row", index), l, t)
                            .child(placeholder::face(l.avatar, t.surface_raised))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(placeholder::line(
                                        l.body,
                                        placeholder::TITLE,
                                        t.surface_raised,
                                    ))
                                    .child(placeholder::line(
                                        l.caption,
                                        placeholder::CAPTION,
                                        t.surface_raised,
                                    )),
                            )
                    })),
            )
            .w(rem(360.))
            .into_any_element(),
        ];
        let menu_shown = !l.touch;
        page("kit", "Kit", Nav::Child, l, t)
            .caption("Every component as design.rs draws it")
            .trailing(icon_button(
                "kit-more",
                icon("ellipsis", l.icon),
                "More",
                l,
                t,
                none,
            ))
            .child(
                div()
                    .id("kit-body")
                    .flex()
                    .flex_col()
                    .child(shelved("buttons", "Buttons", buttons))
                    .child(shelved("icon-buttons", "Icon buttons", icon_buttons))
                    .child(shelved("controls", "Tabs, segments and switches", controls))
                    .child(shelved("fields", "Fields", fields))
                    .child(shelved("rows", "Rows", vec![rows.into_any_element()]))
                    .child(shelved("tags", "Badges and status", tags))
                    .child(shelved("numbers", "Figures and meters", numbers))
                    .child(shelved("faces", "Avatars", faces))
                    .child(shelved("words", "Words", words))
                    .child(shelved(
                        "sheets",
                        "Sheets",
                        vec![sheet.into_any_element(), form.into_any_element()],
                    ))
                    .child(shelved("states", "Empty, refused and loading", states)),
            )
            .when(menu_shown, |page| {
                page.child(
                    menu("menu", "Message", gpui::point(px(760.), px(64.)), t)
                        .item(menu_item("menu-reply", "Reply", l, t, none).icon("reply"))
                        .item(menu_item("menu-copy", "Copy", l, t, none).icon("copy"))
                        .item(
                            menu_item("menu-delete", "Delete", l, t, none)
                                .icon("trash")
                                .danger(),
                        ),
                )
            })
    }
}

const SCREENS: [Screen; 2] = [
    Screen {
        name: "gallery-desktop",
        state: "gallery",
        width: 1100,
        height: 2000,
        touch: false,
    },
    Screen {
        name: "gallery-phone",
        state: "gallery",
        width: 390,
        height: 3600,
        touch: true,
    },
];

#[test]
fn export_kit_gallery() {
    let open = |_: &str| {
        let mut cx = crate::testing::TestAppContext::new();
        cx.open::<Gallery>();
        cx
    };
    export_screens(
        "KIT_GALLERY_EXPORT",
        "kit-gallery",
        &SCREENS,
        open,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}

#[test]
fn the_gallery_draws_under_both_ladders_without_a_fault() {
    for touch in [false, true] {
        let mut cx = crate::testing::TestAppContext::new();
        cx.open::<Gallery>();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.has_text("Every component as design.rs draws it"));
        assert_eq!(cx.find("menu").is_some(), !touch);
    }
}
