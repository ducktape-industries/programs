//! What the chosen nodes have, beside the desk's paper: each fact in the control it is set with. A
//! field is taken when it is left, when Enter is pressed and before anything else is done.
use std::collections::BTreeMap;

use super::layers::title;
use super::*;
use crate::editor::facts::{Act, Fact, Line, Of, Phase, Section, Shown, Value};

const WIDTH: view::Rems = view::design::rem(272.);

/// The fields that are shown, by what they are of.
#[derive(Default)]
pub struct Fields(BTreeMap<String, Kept>);

/// A field, and what it was given to show.
struct Kept {
    of: Of,
    shown: Shown,
    field: TextField,
    /// None once what was typed is taken: it is given what stands then.
    given: Option<String>,
}

/// The choices of a fact, open.
pub struct Choices {
    of: Of,
    at: view::Point<Pixels>,
    name: &'static str,
    picked: usize,
    names: Vec<&'static str>,
}

/// A number as a field shows it: to the hundredth, without what says nothing.
fn figure(number: f32) -> String {
    let number = (f64::from(number) * 100.).round() / 100.;
    // No zero is less than none.
    (number + 0.).to_string()
}

/// What a field shows of a fact, none for one that is no field's.
fn worded(shown: &Shown) -> Option<String> {
    match shown {
        Shown::Number(number) => Some(figure(*number)),
        Shown::Share(share) => Some(format!("{}%", figure(share * 100.))),
        Shown::Words(words) => Some(words.clone()),
        Shown::Colour(colour) => Some(colour::hex(*colour)),
        Shown::Is(_) | Shown::One(..) | Shown::Picture(..) => None,
    }
}

/// What typing `typed` over a fact says, if it says anything.
fn read(shown: &Shown, typed: &str) -> Option<Value> {
    let number = || {
        let typed = typed.trim().trim_end_matches('%').trim_end();
        let number: f32 = typed.replace(',', ".").parse().ok()?;
        number.is_finite().then_some(number)
    };
    match shown {
        Shown::Number(_) => number().map(Value::Number),
        Shown::Share(_) => number().map(|number| Value::Number((number / 100.).clamp(0., 1.))),
        Shown::Words(_) => Some(Value::Text(typed.to_owned())),
        Shown::Colour(was) => colour::read(typed, *was).map(Value::Color),
        Shown::Is(_) | Shown::One(..) | Shown::Picture(..) => None,
    }
}

fn key(of: Of) -> String {
    format!("canvas/fact:{of:?}")
}

impl Fields {
    /// Gives each field what stands now, unless it is being typed in and the same stands still.
    fn follow(&mut self, sections: &[Section]) {
        let lines = sections.iter().flat_map(|section| &section.lines);
        let facts = lines.flat_map(|line| &line.facts);
        let mut kept = BTreeMap::new();
        for fact in facts {
            let Some(words) = worded(&fact.shown) else {
                continue;
            };
            let key = key(fact.of);
            let mut field = self.0.remove(&key).unwrap_or_else(|| Kept {
                of: fact.of,
                shown: fact.shown.clone(),
                field: TextField::default(),
                given: None,
            });
            if field.given.as_ref() != Some(&words) {
                field.field.reset(words.clone());
                field.given = Some(words);
            }
            field.shown.clone_from(&fact.shown);
            kept.insert(key, field);
        }
        self.0 = kept;
    }
}

impl Desk {
    /// Sets what was typed in the fields and is not set yet.
    pub fn takes_typed(&mut self) {
        let mut typed = Vec::new();
        for kept in self.fields.0.values_mut() {
            let Some(given) = &kept.given else {
                continue;
            };
            let now = kept.field.text();
            if now != *given {
                typed.extend(read(&kept.shown, &now).map(|value| (kept.of, value)));
                kept.given = None;
            }
        }
        for (of, value) in typed {
            self.editing.sets_fact(of, value, Phase::Kept);
        }
    }
}

impl Choices {
    pub fn drawn(
        &self,
        lit: usize,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Canvas>,
    ) -> design::Menu {
        let moved = cx.processor(|view: &mut Canvas, lit: usize, _, cx| view.lights(lit, cx));
        let menu = design::menu(MENU, self.name, self.at, theme);
        let menu = menu.active(lit).on_move(moved);
        let names = self.names.iter().enumerate();
        names.fold(menu, |menu, (index, name)| {
            let of = self.of;
            let picks = cx.listener(move |view: &mut Canvas, _: &ClickEvent, window, cx| {
                view.acts(cx, |desk, _| {
                    desk.popup = None;
                    let value = Value::Index(index);
                    desk.editing.sets_fact(of, value, Phase::Kept);
                });
                window.focus(PAPER);
            });
            let id = ElementId::Name(format!("canvas/choice:{index}").into());
            let item = design::menu_item(id, *name, ladder, theme, picks);
            menu.item(item.picked(index == self.picked))
        })
    }
}

impl Canvas {
    pub fn lights(&mut self, lit: usize, cx: &mut Context<Self>) {
        if let Some(desk) = &mut self.desk {
            desk.lit = lit;
            cx.notify();
        }
    }

    pub fn properties(&mut self, ladder: &design::Ladder, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let Some(desk) = &mut self.desk else {
            return div().into_any_element();
        };
        let sections = desk.editing.facts();
        desk.fields.follow(&sections);
        let sections: Vec<Div> = (sections.iter())
            .map(|section| self.section(section, ladder, &theme, cx))
            .collect();
        div()
            .id("canvas/properties")
            .role(Role::Group)
            .aria_label(say!(properties))
            .flex_none()
            .w(WIDTH)
            .h_full()
            .overflow_y_scroll()
            .border_l_1()
            .border_color(theme.border)
            .child(div().flex().flex_col().children(sections))
            .into_any_element()
    }

    fn section(
        &self,
        section: &Section,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let adds = section.adds.map(|act| {
            let name = say!(add_to, what = section.title);
            act_button(act, "plus", name, ladder, theme, cx).into_any_element()
        });
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .pr(design::space::SM)
            .child(title(section.title, theme))
            .children(adds);
        let lines = section.lines.iter();
        let lines: Vec<Div> = lines
            .map(|line| self.line(line, ladder, theme, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .pb(design::space::SM)
            .border_b_1()
            .border_color(theme.border)
            .child(head)
            .children(lines)
    }

    fn line(
        &self,
        line: &Line,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let facts = line.facts.iter();
        let facts: Vec<AnyElement> = facts
            .map(|fact| self.fact(fact, ladder, theme, cx))
            .collect();
        let shapes = line.shapes.map(|(act, is_shaped)| {
            let shapes = act_button(act, "pencil", say!(shape_gradient), ladder, theme, cx);
            shapes.toggled(is_shaped).into_any_element()
        });
        let stop = line.shapes.filter(|(_, is_shaped)| *is_shaped);
        let stop = stop.and_then(|(act, _)| match act {
            Act::Shape(target, index) => Some(Act::AddStop(target, index)),
            _ => None,
        });
        let stop = stop.map(|act| {
            act_button(act, "plus", say!(add_a_stop), ladder, theme, cx).into_any_element()
        });
        let removes = (line.removes)
            .map(|act| act_button(act, "x", say!(remove), ladder, theme, cx).into_any_element());
        div()
            .flex()
            .items_center()
            .gap(design::space::XXS)
            .px(design::space::MD)
            .py(design::space::XXS)
            .children(facts)
            .children(shapes)
            .children(stop)
            .children(removes)
    }

    fn fact(
        &self,
        fact: &Fact,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let of = fact.of;
        let id = key(of);
        let named = |control: AnyElement| {
            let name = div().flex_none().text_type(ladder.secondary);
            let name = name.text_color(theme.muted).child(fact.name);
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(design::space::XS)
                .child(name)
                .child(div().flex_1().min_w_0().child(control))
                .into_any_element()
        };
        match &fact.shown {
            Shown::Number(_) | Shown::Words(_) => named(self.field(fact, ladder, theme, cx)),
            Shown::Share(_) => {
                // Beside a colour a share says itself by its sign.
                let field = self.field(fact, ladder, theme, cx);
                match of {
                    Of::Bound(_, None) => named(field),
                    _ => div()
                        .w(view::design::rem(56.))
                        .child(field)
                        .into_any_element(),
                }
            }
            Shown::Is(is) => {
                let turned = Value::Bool(!is);
                let turns = cx.listener(move |view: &mut Canvas, _: &ClickEvent, _, cx| {
                    let value = turned.clone();
                    view.acts(cx, |desk, _| {
                        desk.takes_typed();
                        desk.editing.sets_fact(of, value, Phase::Kept);
                    });
                });
                let box_ = design::checkbox(
                    ElementId::Name(id.into()),
                    fact.name,
                    *is,
                    true,
                    ladder,
                    theme,
                    turns,
                );
                div().flex_1().child(box_).into_any_element()
            }
            Shown::One(picked, names) => {
                let choice = self.choice(fact, *picked, names, ladder, theme, cx);
                match of {
                    Of::Bound(_, None) => named(choice),
                    _ => div().flex_1().child(choice).into_any_element(),
                }
            }
            Shown::Colour(colour) => {
                let shown = *colour;
                let opens =
                    cx.listener(move |view: &mut Canvas, event: &ClickEvent, window, cx| {
                        let picker = colour::Picker::of(of, shown, event.position());
                        view.opens_popup(Popup::Colour(picker), 0, window, cx);
                    });
                let swatch = div()
                    .id(ElementId::Name(format!("{id}:swatch").into()))
                    .role(Role::Button)
                    .aria_label(say!(choose_a_colour))
                    .focusable()
                    .flex_none()
                    .size(ladder.icon)
                    .border_1()
                    .border_color(theme.border_strong)
                    .bg(crate::drawing::color(*colour))
                    .on_click(opens)
                    .consumes_click();
                let field = self.field(fact, ladder, theme, cx);
                let mut row = div().flex_1().min_w_0().flex().items_center();
                // Beside the kind of paint, which is no wider than its word, all six digits show.
                row.style().flex_grow = Some(3.);
                row.gap(design::space::XS)
                    .child(swatch)
                    .child(div().flex_1().min_w_0().child(field))
                    .into_any_element()
            }
            Shown::Picture(target, index) => {
                let (target, index) = (*target, *index);
                let opens =
                    cx.listener(move |view: &mut Canvas, event: &ClickEvent, window, cx| {
                        view.replaces_a_picture(target, index, event.position(), window, cx);
                    });
                let id = ElementId::Name(id.into());
                let replaces = design::button(id, say!(replace_picture), ladder, theme, opens);
                div().flex_1().child(replaces.small()).into_any_element()
            }
        }
    }

    fn field(
        &self,
        fact: &Fact,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = key(fact.of);
        let kept = self.desk.as_ref().and_then(|desk| desk.fields.0.get(&id));
        let Some(kept) = kept else {
            return div().into_any_element();
        };
        let takes = |view: &mut Canvas, cx: &mut Context<Canvas>| {
            view.acts(cx, |desk, _| desk.takes_typed());
        };
        let field = view::Input::new(ElementId::Name(id.clone().into()), &kept.field, fact.name)
            .autocorrect(false)
            .on_submit(cx.listener(move |view: &mut Canvas, _: &(), _, cx| takes(view, cx)));
        let field = design::field_box(field, ladder, theme)
            .w_full()
            .text_type(ladder.secondary);
        div()
            .id(ElementId::Name(format!("{id}:left").into()))
            .on_focus_within(
                cx.listener(move |view: &mut Canvas, is_within: &bool, _, cx| {
                    if !is_within {
                        takes(view, cx);
                    }
                }),
            )
            .child(field)
            .into_any_element()
    }

    fn choice(
        &self,
        fact: &Fact,
        picked: usize,
        names: &[&'static str],
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shown = names.get(picked).copied().unwrap_or_default();
        let (of, name, names) = (fact.of, fact.name, names.to_vec());
        let opens = cx.listener(move |view: &mut Canvas, event: &ClickEvent, window, cx| {
            let choices = Choices {
                of,
                at: event.position(),
                name,
                picked,
                names: names.clone(),
            };
            view.opens_popup(Popup::Choices(choices), picked, window, cx);
        });
        let id = ElementId::Name(key(of).into());
        let said = design::heard([name.to_owned(), shown.to_owned()]);
        design::button(id, shown, ladder, theme, opens)
            .small()
            .named(said)
            .into_any_element()
    }
}

/// A press that does `act` to a list of the chosen nodes.
fn act_button<N: Into<view::SharedString>>(
    act: Act,
    glyph: &'static str,
    name: N,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Canvas>,
) -> design::IconButton<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<N>> {
    let does = cx.listener(move |view: &mut Canvas, _: &ClickEvent, _, cx| {
        view.acts(cx, |desk, _| {
            desk.takes_typed();
            desk.editing.acts(act);
        });
    });
    let id = ElementId::Name(format!("canvas/act:{act:?}").into());
    let glyph = design::icon(glyph, ladder.icon_row);
    design::icon_button(id, glyph, name, ladder, theme, does)
}
