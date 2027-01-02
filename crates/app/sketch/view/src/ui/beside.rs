//! The looks and the acts of what is chosen, in one row beside it: over it, or wherever else around it
//! nothing is drawn. With a drawing tool in hand the row holds the looks of what it draws, at the toolbar.
use super::acts::Whose;
use super::*;
use crate::drawing::{crosses, dash_glyph, fill_glyph};
use crate::next::ROOM;
use crate::scene::{between, covers, enclose, overlap};
use design::spacing;
use sketch_contract::{Area, Dash, Field, Font, Object, Shade};

const INKS: [(Color, Words); 12] = [
    (Color::Ink, crate::sentences::black),
    (Color::Gray, crate::sentences::grey),
    (Color::Purple, crate::sentences::violet),
    (Color::LightViolet, crate::sentences::light_violet),
    (Color::Blue, crate::sentences::blue),
    (Color::LightBlue, crate::sentences::light_blue),
    (Color::Red, crate::sentences::red),
    (Color::LightRed, crate::sentences::light_red),
    (Color::Green, crate::sentences::green),
    (Color::LightGreen, crate::sentences::light_green),
    (Color::Ochre, crate::sentences::yellow),
    (Color::Orange, crate::sentences::orange),
];
const FILLS: [(Option<Shade>, Words); 4] = [
    (None, crate::sentences::no_fill),
    (Some(Shade::Semi), crate::sentences::semi_fill),
    (Some(Shade::Solid), crate::sentences::solid_fill),
    (Some(Shade::Pattern), crate::sentences::pattern_fill),
];
const DASHES: [(Dash, Words); 4] = [
    (Dash::Draw, crate::sentences::draw),
    (Dash::Dashed, crate::sentences::dashed),
    (Dash::Dotted, crate::sentences::dotted),
    (Dash::Solid, crate::sentences::solid),
];
const SIZES: [&str; 4] = ["S", "M", "L", "XL"];
const FONTS: [(Font, Words, &str); 2] = [
    (Font::Sans, crate::sentences::sans, fonts::FAMILY_UI),
    (Font::Mono, crate::sentences::mono, fonts::FAMILY_MONO),
];
const PARTS: [Part; 5] = [
    Part::Color,
    Part::Fill,
    Part::Line,
    Part::Size,
    Part::Letters,
];
const INKS_IN_A_LINE: usize = 6;
const ACTS: usize = 3;
pub(crate) const CHOICES: &str = "choices";

/// One of the looks an object has, each behind a button of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Color,
    Fill,
    Line,
    Size,
    Letters,
}

impl Part {
    fn is_of(self, kind: Kind) -> bool {
        match self {
            Part::Color | Part::Size => true,
            Part::Fill => matches!(kind, Kind::Rectangle | Kind::Ellipse | Kind::Diamond),
            Part::Line => !matches!(kind, Kind::Text | Kind::Note),
            Part::Letters => kind != Kind::Stroke,
        }
    }
    fn id(self) -> &'static str {
        match self {
            Part::Color => "style-color",
            Part::Fill => "style-fill",
            Part::Line => "style-line",
            Part::Size => "style-size",
            Part::Letters => "style-letters",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Part::Color => say!(color),
            Part::Fill => say!(fill),
            Part::Line => say!(line_style),
            Part::Size => say!(size),
            Part::Letters => say!(font),
        }
    }
    fn choices(self) -> usize {
        match self {
            Part::Color => INKS_IN_A_LINE,
            Part::Fill => FILLS.len(),
            Part::Line => DASHES.len(),
            Part::Size => SIZES.len(),
            Part::Letters => FONTS.len(),
        }
    }
}

/// The looks that are on: those of what is chosen, else those the next object gets.
struct Looks {
    color: Color,
    fill: Option<Shade>,
    dash: Dash,
    size: u32,
    font: Font,
}

/// Where the row stands on the paper, and whether what it opens goes up from it.
struct Spot {
    at: [f32; 2],
    is_up: bool,
}

/// How large the row and what it opens are, and what of the paper's height is theirs.
struct Space {
    row: [f32; 2],
    choices: f32,
    top: f32,
    bottom: f32,
}

impl Kit {
    fn across(&self, buttons: usize) -> f32 {
        let buttons = buttons as f32;
        let gaps = f32::from((space::XXS * (buttons + 1.)).to_pixels(self.rem));
        gaps + f32::from((self.l.hit * buttons + space::HAIR).to_pixels(self.rem))
    }
    fn space(&self, size: [f32; 2], buttons: usize) -> Space {
        let row = self.tall().to_pixels(self.rem);
        let lines = self.l.hit + space::XXS + self.tall() + space::SM;
        let past = self.tall() + space::SM + space::XXS;
        let foot = (self.foot() + space::SM + space::XXS).to_pixels(self.rem);
        Space {
            row: [self.across(buttons), row.into()],
            choices: lines.to_pixels(self.rem).into(),
            top: past.to_pixels(self.rem).into(),
            bottom: size[1] - f32::from(foot),
        }
    }
}

impl Editor {
    /// The first place around what is chosen that the row fits in and where nothing is drawn.
    fn place_beside(&self, space: &Space) -> Option<Spot> {
        let (scene, camera) = (&self.paper.scene, self.lens.camera);
        let chosen = scene.reached(&self.selected)?;
        let is_seen = overlap(chosen, self.lens.view());
        let (lo, hi) = (camera.screen(chosen.origin), camera.screen(chosen.corner()));
        let [wide, high] = space.row;
        let [x, y] = [lo[0].midpoint(hi[0]), lo[1].midpoint(hi[1])];
        let (x, y) = (x - wide / 2., y - high / 2.);
        let (over, under) = (lo[1] - ROOM - high, hi[1] + ROOM);
        let (right, left) = (hi[0] + ROOM, lo[0] - ROOM - wide);
        let places = [
            ([x, over], &[true][..]),
            ([x, under], &[false]),
            ([right, y], &[true, false]),
            ([left, y], &[true, false]),
        ];
        let places = places.into_iter().filter_map(|([x, y], ways)| {
            let edge = spacing::SM as f32;
            let x = x.min(self.lens.sheet.size[0] - edge - wide).max(edge);
            let has_room = |is_up: &bool| match is_up {
                true => (y - space.choices >= space.top) & (y + high <= space.bottom),
                false => (y >= space.top) & (y + high + space.choices <= space.bottom),
            };
            let is_up = ways.iter().copied().find(has_room)?;
            Some(Spot { at: [x, y], is_up })
        });
        let is_clear = |spot: &Spot| {
            let [x, y] = spot.at;
            let (lo, hi) = (camera.paper([x, y]), camera.paper([x + wide, y + high]));
            self.is_clear(between(lo, hi), chosen)
        };
        places.into_iter().filter(|_| is_seen).find(is_clear)
    }

    fn is_clear(&self, place: Area, chosen: Area) -> bool {
        let scene = &self.paper.scene;
        let both = enclose(place, chosen);
        let is_in_the_way = |id: u64| match scene.line(&scene.objects[&id]) {
            Some(line) => crosses(line, place),
            None => !scene.reach(id).is_some_and(|reach| covers(reach, both)),
        };
        !scene.within(place).into_iter().any(is_in_the_way)
    }
}

impl Sketches {
    fn first(&self) -> Option<&Object> {
        let e = &self.editor;
        let mut chosen = e.selected.iter();
        chosen.find_map(|id| e.paper.scene.objects.get(id))
    }
    fn current(&self, field: Field) -> Option<Value> {
        if let Some(o) = self.first() {
            return match field {
                Field::Dash => Some(Value::Dash(o.dash())),
                _ => o.value(field).cloned(),
            };
        }
        let mut style = self.editor.style.iter();
        style.find(|v| v.field() == field).cloned()
    }
    fn looks(&self) -> Looks {
        let fill = match (self.current(Field::Fill), self.current(Field::Shade)) {
            (Some(Value::Fill(Some(_))), Some(Value::Shade(s))) => Some(s),
            (Some(Value::Fill(Some(_))), _) => Some(Shade::Semi),
            _ => None,
        };
        Looks {
            color: match self.current(Field::Color) {
                Some(Value::Color(c)) => c,
                _ => Color::Ink,
            },
            fill,
            dash: match self.current(Field::Dash) {
                Some(Value::Dash(d)) => d,
                _ => Dash::Draw,
            },
            size: match self.current(Field::Weight) {
                Some(Value::Weight(n)) => n.clamp(1, 4),
                _ => 1,
            },
            font: match self.current(Field::Font) {
                Some(Value::Font(Font::Mono)) => Font::Mono,
                _ => Font::Sans,
            },
        }
    }
    fn parts(&self) -> impl Iterator<Item = Part> {
        let e = &self.editor;
        let chosen = e.selected.iter();
        let chosen = chosen.filter_map(|id| Some(e.paper.scene.objects.get(id)?.kind));
        let kinds: Vec<Kind> = match e.hand.tool {
            Tool::Draw(kind) => vec![kind],
            _ => chosen.collect(),
        };
        let is_any = move |part: &Part| kinds.iter().any(|kind| part.is_of(*kind));
        let is_for_the_next = e.selected.is_empty() & !matches!(e.hand.tool, Tool::Draw(_));
        PARTS
            .into_iter()
            .filter(move |part| is_for_the_next | is_any(part))
    }
    fn choices(&self, part: Part, k: &Kit, cx: Cx) -> Div {
        let looks = self.looks();
        let pen = ink(&k.t, looks.color);
        let choice =
            |id: String, glyph: AnyElement, name: &str, is_on, values: Vec<Value>, cx: Cx| {
                let closes = !k.compact;
                k.press(id, glyph, name, Press::Choice(is_on), cx, move |v, cx| {
                    v.style(values.clone(), cx);
                    if closes {
                        v.editor.panel = Panel::None;
                    }
                })
            };
        let line = || row().gap(space::XXS);
        match part {
            Part::Color => {
                let in_a_line = match k.compact {
                    true => INKS.len() / 3,
                    false => INKS_IN_A_LINE,
                };
                let lines = INKS.chunks(in_a_line).map(|inks| {
                    let inks = inks.iter().map(|&(c, name)| {
                        let dot = div().size(k.l.icon).rounded_full().bg(ink(&k.t, c));
                        let (dot, id) = (dot.into_any_element(), format!("color-{c:?}"));
                        let is_on = c == looks.color;
                        choice(id, dot, name.said(), is_on, vec![Value::Color(c)], cx)
                    });
                    line().children(inks.collect::<Vec<_>>())
                });
                let lines: Vec<Div> = lines.collect();
                div().flex().flex_col().gap(space::XXS).children(lines)
            }
            Part::Fill => line().children(FILLS.map(|(shade, name)| {
                let values = match shade {
                    None => vec![Value::Fill(None)],
                    Some(s) => vec![Value::Fill(Some(looks.color)), Value::Shade(s)],
                };
                let id = format!("fill-{}", name.english());
                let glyph = fill_glyph(&k.t, pen, shade);
                choice(id, glyph, name.said(), shade == looks.fill, values, cx)
            })),
            Part::Line => line().children(DASHES.map(|(dash, name)| {
                let id = format!("dash-{}", name.english());
                let glyph = dash_glyph(k.t.foreground, dash);
                let is_on = dash == looks.dash;
                choice(id, glyph, name.said(), is_on, vec![Value::Dash(dash)], cx)
            })),
            Part::Size => line().children(std::array::from_fn::<_, 4, _>(|i| {
                let (n, name) = (i as u32 + 1, SIZES[i]);
                let values = vec![Value::Weight(n), Value::Size(n)];
                let (id, said) = (format!("size-{name}"), say!(size_name, name));
                choice(id, k.letters(name), &said, n == looks.size, values, cx)
            })),
            Part::Letters => line().children(FONTS.map(|(font, name, family)| {
                let id = format!("font-{}", name.english());
                let glyph = div().font_family(family).child(say!(aa));
                let is_on = font == looks.font;
                let values = vec![Value::Font(font)];
                choice(id, glyph.into_any_element(), name.said(), is_on, values, cx)
            })),
        }
    }
    /// All the looks at once, as a phone shows them over its tools.
    pub(super) fn styles(&self, k: &Kit, cx: Cx) -> Div {
        let parts: Vec<Div> = self.parts().map(|part| self.choices(part, k, cx)).collect();
        div()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .p(space::XXS)
            .bg(k.t.background)
            .border_1()
            .border_color(k.t.border)
            .rounded(design::rem(5.))
            .children(parts)
    }
    fn part(&self, part: Part, k: &Kit, cx: Cx) -> AnyElement {
        let looks = self.looks();
        let pen = ink(&k.t, looks.color);
        let glyph = match part {
            Part::Color => {
                let dot = div().size(k.l.icon).rounded_full().bg(pen);
                dot.into_any_element()
            }
            Part::Fill => fill_glyph(&k.t, pen, looks.fill),
            Part::Line => dash_glyph(k.t.foreground, looks.dash),
            Part::Size => k.letters(SIZES[looks.size as usize - 1]),
            Part::Letters => {
                let mut fonts = FONTS.iter().filter(|(font, _, _)| *font == looks.font);
                let family = fonts
                    .next()
                    .map_or(fonts::FAMILY_UI, |(_, _, family)| family);
                let letters = div().font_family(family).child(say!(aa));
                letters.into_any_element()
            }
        };
        let is_open = matches!(self.editor.panel, Panel::Style(open) if open == part);
        let opens = move |v: &mut Sketches, _: Cx| {
            v.editor.panel = match is_open {
                true => Panel::None,
                false => Panel::Style(part),
            };
        };
        let id = part.id().to_owned();
        k.press(id, glyph, part.name(), Press::Opens(is_open), cx, opens)
    }
    fn row_beside(&self, parts: &[Part], has_acts: bool, k: &Kit, cx: Cx) -> Div {
        let looks: Vec<AnyElement> = parts.iter().map(|part| self.part(*part, k, cx)).collect();
        let row = k.island().shadow_md().children(looks);
        if !has_acts {
            return row;
        }
        let duplicate = DUPLICATE.tip(say!(duplicate), cx);
        row.child(k.rule())
            .child(k.icon("copy", &duplicate, true, cx, Self::duplicate))
            .child(k.icon("trash", say!(delete), true, cx, |v, cx| v.erase(cx)))
            .child(self.drops("more-chosen", Whose::Chosen, k, cx))
    }
    fn leaves_the_looks(&mut self, key: &KeyDownEvent, w: &mut Window, cx: Cx) {
        if key.keystroke.key.as_str() == "escape" {
            self.close();
            self.focus_editor(w);
            cx.notify();
        }
    }
    pub(super) fn beside(&self, k: &Kit, cx: Cx) -> Option<AnyElement> {
        let e = &self.editor;
        let open = match e.panel {
            Panel::None | Panel::More(_) => None,
            Panel::Style(part) => Some(part),
            _ => return None,
        };
        let draws = matches!(e.hand.tool, Tool::Draw(_));
        let has_acts = !draws & !e.selected.is_empty();
        let is_shown = e.hand.is_still() & (draws | has_acts);
        if !is_shown {
            return None;
        }
        let parts: Vec<Part> = self.parts().collect();
        let size = e.lens.sheet.size;
        let space = k.space(size, parts.len() + if has_acts { ACTS } else { 0 });
        let [wide, high] = space.row;
        let beside = e.place_beside(&space).filter(|_| has_acts);
        let Spot { at, is_up } = beside.unwrap_or(Spot {
            at: [(size[0] - wide) / 2., space.bottom - high],
            is_up: true,
        });
        let choices = open.and_then(|part| {
            let place = parts.iter().position(|one| *one == part)?;
            let most = size[0] - at[0] - k.across(part.choices()) - spacing::SM as f32;
            let left = (k.across(place) - f32::from(space::XXS.to_pixels(k.rem))).min(most);
            let island = k
                .island()
                .id(CHOICES)
                .role(Role::Group)
                .aria_label(part.name());
            let island = island.focusable().absolute().left(px(left)).shadow_md();
            let away = k.tall() + space::SM;
            let island = match is_up {
                true => island.bottom(away),
                false => island.top(away),
            };
            let island = island.on_key_down(cx.listener(Self::leaves_the_looks));
            Some(island.child(self.choices(part, k, cx)))
        });
        let row = self.row_beside(&parts, has_acts, k, cx).id("looks");
        let row = row.role(Role::Toolbar).aria_label(say!(styles));
        let row = row.on_key_down(cx.listener(Self::leaves_the_looks));
        let both = div().absolute().left(px(at[0])).top(px(at[1]));
        let both = both.child(row).children(choices);
        Some(both.into_any_element())
    }
}
