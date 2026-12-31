//! One member: who the account is, the devices it acts with, the agents it
//! manages and what it signed lately. Expo `app/(tabs)/members/[number].tsx`
//! (board 91). What the reader may do about it is `trust`'s, as the desk's is.
//!
//! Who the account is ([`head`]) stands in one box ([`body`]) while the rest is
//! read and after: its face goes by a name, and flies once the way to it changes.
//!
//! Reads the member (`Member`) and the session's reader, chain and signing
//! key. Writes the page stack only: Back, and a manager or an agent opened
//! over this page (`Members::open`). Open DM and Explorer leave through the
//! host's links.
use identity_role::Known;
use view::design::{self, Ladder, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, Rems, Stateful, explorer};

use super::over_the_roster;
use super::parts::{face_key, name_key, quiet, you};
use crate::activity::{Recent, Signed};
use crate::member::{Member, Row, Stand};
use crate::ui::{WORDS, key_to_copy, leaving};
use crate::{
    Device, Group, Members, Told, name_or_number, no_account, opens, seat_badge, spoken,
    standing_badge, words,
};

pub(super) fn page(
    view: &Members,
    member: &Entity<Member>,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let read = member.get();
    let number = read.number;
    let stand = read.stand();
    let is_there = matches!(stand, Stand::Coming | Stand::Is(_));
    let (title, body) = match stand {
        Stand::Is(row) => {
            let whole = whole(view, (member, &read, row), cx, ladder, theme);
            (Some(row.called()), whole)
        }
        Stand::Coming => {
            let face = view.face(number);
            let coming = coming(view, face, cx, ladder, theme);
            (face.map(Known::called), coming)
        }
        Stand::Refused(refusal) => {
            let refused = crate::refused(refusal, cx, ladder, theme);
            (None, refused.into_any_element())
        }
        Stand::Nobody => {
            let nobody = no_account(number, ladder, theme);
            (None, nobody.into_any_element())
        }
    };
    let title = title.filter(|name| !name.is_empty());
    let is_named = title.is_some();
    let unnamed = || match number < identity_role::FOREIGN {
        true => words::account_title(number),
        false => say!(account).to_owned(),
    };
    design::page(
        "members-member",
        title.unwrap_or_else(unnamed),
        over_the_roster(view, cx),
        ladder,
        theme,
    )
    .when(is_there, |page| {
        let explorer = design::icon_button(
            "members-explorer-open",
            design::icon("compass", ladder.icon),
            say!(explorer),
            ladder,
            theme,
            opens(explorer::account(number)),
        );
        let page = match is_named {
            true => page.goes_on(name_key(number)),
            false => page.still_read(),
        };
        page.when(view.me == Some(number), |page| {
            page.mark(you(ladder, theme))
        })
        .caption(view.numbered(number))
        .trailing(explorer)
    })
    .child(body)
    .into_any_element()
}

fn coming(
    view: &Members,
    face: Option<&Known>,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let reads = crate::ui::account_to_come("members-loading", face, ladder, theme);
    let who = face.map(|face| head(view, (face, None), cx, ladder, theme));
    body(who).child(reads).into_any_element()
}

fn body(who: Option<Div>) -> Stateful<Div> {
    div()
        .id("members-detail")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(space::BLOCK)
        .children(who)
}

fn whole(
    view: &Members,
    (member, read, row): (&Entity<Member>, &Member, &Row),
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let explorer = explorer::account(row.number);
    let status =
        (!row.is_linked()).then(|| crate::status::section(view, (member, row), cx, ladder, theme));
    let who = head(view, (row, Some(row)), cx, ladder, theme);
    let mut body = body(Some(who))
        .children(bio(row, ladder))
        .children(status)
        .child(actions(view, row, explorer, ladder, theme))
        .children(
            crate::trust::told(view, row, ladder, theme)
                .map(|told| told.px(space::BLOCK).pb(space::LG)),
        );
    if row.is_linked() {
        return body.into_any_element();
    }
    body = body.children(devices(view, row, cx, ladder, theme));
    body = body.children(manages(view, member, cx, ladder, theme));
    body = body.children(crate::owned::policies(view, &read.policies, ladder, theme));
    let signs = !row.devices.is_empty();
    if signs {
        body = body.children(activity(&read.activity, member, ladder, theme));
    }
    let stands_still = !signs || crate::member::is_read(&read.activity);
    let is_said = stands_still && row.group() == Group::Agents;
    if is_said {
        let note = say!(its_manager_renames_suspends_or_revokes);
        body = body.child(quiet("members-managed-in-agents", note, ladder, theme));
    }
    body.into_any_element()
}

fn head(
    view: &Members,
    (face, whole): (&Known, Option<&Row>),
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let standing = standing_badge("members-standing", face, ladder, theme);
    let mut badges = crate::trust::badges(view, face, ladder, theme);
    if let Some(seat) = whole.and_then(|row| row.seat) {
        badges.push(seat_badge(seat, ladder, theme));
    }
    design::wraps(div(), ladder)
        .flex()
        .gap(space::LG)
        .p(space::BLOCK)
        .pb(space::LG)
        .child(design::face_goes_on(
            face_key(face.number),
            view.worn(face, ladder.avatar_detail, theme),
        ))
        .child(
            design::room(div(), WORDS)
                .flex()
                .flex_col()
                .gap(space::XXS)
                .children(standing.map(|badge| div().flex().child(badge)))
                .child(account_line(view, (face, whole), cx, ladder, theme))
                .when(!badges.is_empty(), |column| {
                    column.child(div().flex().flex_wrap().gap(space::XS).children(badges))
                }),
        )
}

fn account_line(
    view: &Members,
    (face, whole): (&Known, Option<&Row>),
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let what = face.kind_word();
    let has_devices = face.group() != Group::Programs && !face.is_linked();
    let devices = whole.filter(|_| has_devices);
    let devices = devices.map(|row| format!(" · {}", words::devices(row.devices.len())));
    let devices = devices.unwrap_or_default();
    let line = div()
        .id("members-account-line")
        .flex()
        .flex_wrap()
        .items_baseline()
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(ladder.secondary)
        .text_color(theme.muted);
    match face.manager() {
        Some(manager) => {
            let who = name_or_number(view.names(), manager);
            let who = (who, spoken(view.names(), manager));
            let open = cx.listener(move |view, _: &ClickEvent, _, cx| view.open(manager, cx));
            let line = view.accounts.once_named(line, [who.0.as_str()]);
            line.child(format!("{what} · {} ", say!(managed_by_in_text)))
                .child(inline_link("members-manager", who, open, ladder, theme))
                .child(devices)
        }
        None => line.child(format!("{what}{devices}")),
    }
}

fn bio(row: &Row, ladder: &Ladder) -> Option<Stateful<Div>> {
    let bio = row.bio.clone().filter(|bio| !bio.trim().is_empty())?;
    Some(
        div()
            .id("members-bio")
            .px(space::BLOCK)
            .pb(space::LG)
            .text_type(ladder.secondary)
            .child(bio),
    )
}

fn actions(view: &Members, row: &Row, explorer: String, ladder: &Ladder, theme: &Theme) -> Div {
    let dm = view.dm_link(row);
    div()
        .flex()
        .flex_wrap()
        .gap(space::SM)
        .px(space::BLOCK)
        .pb(space::LG)
        .children(
            dm.map(|link| small_button("members-open-dm", say!(open_dm), link, ladder, theme)),
        )
        .children(
            crate::ui::approvals_link(view, row).map(|link| {
                small_button("members-approvals", say!(approvals), link, ladder, theme)
            }),
        )
        .child(small_button(
            "members-explorer",
            say!(explorer),
            explorer,
            ladder,
            theme,
        ))
        .children(crate::trust::verbs(view, row, ladder, theme))
}

fn devices(
    view: &Members,
    row: &Row,
    cx: &Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let count = row.devices.len();
    let head = design::section_head("members-devices", say!(devices), ladder, theme)
        .child(count.to_string());
    let mut section = vec![head.into_any_element()];
    if row.devices.is_empty() {
        section.push(quiet("members-no-devices", say!(no_devices), ladder, theme));
    }
    let rows = row.devices.iter().enumerate();
    section.extend(rows.map(|(index, device)| device_row(view, index, device, cx, ladder, theme)));
    section
}

fn device_row(
    view: &Members,
    index: usize,
    device: &Device,
    cx: &Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let glyph = match device.hex() == view.signer {
        true => "smartphone",
        false => "key-round",
    };
    let label = device.title(index);
    let added = div()
        .flex_none()
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words::added(device.added_at));
    let row = design::row(format!("members-device-{index}"), ladder, theme);
    row.min_h(ladder.row_tall)
        .child(design::lead(
            design::icon(glyph, ladder.icon_row).text_color(theme.muted),
        ))
        .child(
            design::row_words(design::one_line(div(), ladder).child(label))
                .child(
                    div()
                        .text_type(ladder.secondary)
                        .text_color(theme.muted)
                        .child(key_to_copy(view, index, device, cx, ladder, theme)),
                )
                .children(leaving(index, device, ladder, theme)),
        )
        .child(added)
        .into_any_element()
}

fn manages(
    view: &Members,
    member: &Entity<Member>,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let read = member.get();
    let managed = &read.managed;
    if managed.rows().is_empty() {
        return Vec::new();
    }
    let agents: Vec<&Known> = managed.rows().iter().collect();
    let head = design::section_head("members-manages", say!(manages), ladder, theme)
        .child(crate::known(&agents, managed.goes_on()));
    let mut shown = vec![head.into_any_element()];
    for (id, agent) in view::keyed(agents, |agent| format!("members-manages-{}", agent.number)) {
        let wearer = view.wearer(agent);
        shown.push(managed_row(id, agent, wearer, cx, ladder, theme));
    }
    shown.extend(crate::owned::more(
        ("members-manages-more", say!(agents_in_text)),
        managed.further(),
        member,
        crate::member::managed_slot,
        ladder,
        theme,
    ));
    shown
}

fn managed_row(
    id: ElementId,
    agent: &Known,
    wearer: Wearer,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let number = agent.number;
    let about = words::agent(number);
    let life = agent.life();
    let words = design::row_words(design::one_line(div(), ladder).child(agent.name.clone()));
    let row = design::pressed(design::row(id, ladder, theme), ladder)
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .aria_label(agent.name.clone())
        .aria_description(format!("{about} · {life}"))
        .focusable()
        .on_click(cx.listener(move |view, _: &ClickEvent, _, cx| view.open(number, cx)))
        .child(design::lead(design::face(wearer, ladder.avatar, theme)))
        .child(words.child(design::row_caption(about, ladder, theme)))
        .children(standing_badge(
            "members-manages-standing",
            agent,
            ladder,
            theme,
        ))
        .child(design::chevron(ladder, theme));
    row.into_any_element()
}

fn activity(
    recent: &Loadable<Recent>,
    member: &Entity<Member>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let head = design::section_head("members-activity", say!(recent_activity), ladder, theme);
    let number = member.get().number;
    let body = match recent {
        Loadable::Idle | Loadable::Loading(_) => {
            let id = "members-activity-loading";
            let acts = design::coming(id, say!(reading_activity), ladder, theme);
            let acts = acts.rows(design::Lead::Nothing, design::placeholder::ROWS);
            vec![acts.build().into_any_element()]
        }
        Loadable::Failed(refusal) => {
            let read = Member::read_activity;
            let refused = crate::again("members-activity", refusal, (member, read), ladder, theme);
            vec![refused.into_any_element()]
        }
        Loadable::Ready(recent) | Loadable::Reloading(recent, _) if recent.items.is_empty() => {
            vec![quiet(
                "members-no-activity",
                say!(no_activity_recorded),
                ladder,
                theme,
            )]
        }
        Loadable::Ready(recent) | Loadable::Reloading(recent, _) => recent
            .items
            .iter()
            .enumerate()
            .map(|(index, signed)| signed_row(number, index, signed, ladder, theme))
            .collect(),
    };
    std::iter::once(head.into_any_element())
        .chain(body)
        .collect()
}

fn signed_row(
    number: u64,
    index: usize,
    signed: &Signed,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let open = opens(explorer::sent(number, signed.height, signed.position));
    let when = design::wraps(div(), ladder)
        .flex()
        .items_baseline()
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(inline_link(
            format!("members-tx-{index}"),
            (words::place(signed), words::opens(signed)),
            open,
            ladder,
            theme,
        ))
        .child(design::aged("ago", signed.time, after_the_place));
    design::row(format!("members-signed-{index}"), ladder, theme)
        .min_h(ladder.row_tall)
        .child(
            design::row_words(design::one_line(div(), ladder).child(signed.title.clone()))
                .child(when),
        )
        .into_any_element()
}

fn after_the_place(now: u64, then: u64) -> String {
    format!(" · {}", design::ago(now, then))
}

fn small_button(
    id: &'static str,
    label: &'static str,
    link: String,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    design::open_button(id, label, link, ladder, theme).small()
}

fn inline_link(
    id: impl Into<ElementId>,
    (label, spoken): (String, String),
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let line = ladder.body.line.unwrap_or(ladder.body.size);
    div()
        .relative()
        .flex_none()
        .max_w_full()
        .min_h(line)
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(ladder.body)
        .text_color(theme.foreground)
        .text_decoration_1()
        .whitespace_normal()
        .child(label)
        .child(
            design::hit(id, Rems(0.), line, px(0.), ladder)
                .role(Role::Link)
                .aria_label(spoken)
                .focusable()
                .on_click(click),
        )
}
