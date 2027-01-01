//! What people say about the canvas, beside its paper: a pin where something was said, and the talk
//! about the whole canvas or about the spot of it that a press on the paper takes hold of.
use canvas_contract::{CANVAS, PROGRAM, talk_id};
use conversation::frame::{self, Given};
use grida::math2::rect::Rectangle;
use messaging_trait::{Address, Head, NAME as MESSAGING, Part, Places, Resource};
use view::methods::Session;
use view::{CursorStyle, MouseButton, Rems};

use super::*;
use crate::paper::put_at;

/// How far a press goes before it draws round an area, in points of the screen.
const DRAWS: f32 = 4.;

const BESIDE: Rems = design::rem(340.);

/// How wide a pin is, which stands on the upper right corner of what it marks.
const PIN: f32 = 24.;

/// A spot where something was said.
#[derive(Clone, PartialEq, Eq)]
struct Pin {
    spot: Spot,
    /// Who spoke there first.
    by: Option<u64>,
}

#[derive(Default)]
pub struct Talks {
    seat: view::Seat,
    chain: Option<String>,
    runs_as: String,
    pins: Vec<Pin>,
    reading: Option<Task<()>>,
    is_open: bool,
    /// A link whose frame is known once the file is read.
    opening: Option<Spot>,
    /// What the talk is about, none for the whole canvas.
    about: Option<Spot>,
    /// Where a press on the paper began and has come to, on the canvas.
    pressed: Option<[[f32; 2]; 2]>,
}

fn spot_of(head: &Head) -> Option<Spot> {
    match head.at.timeline() {
        [part] => Spot::of_part(&part.kind, &part.id),
        _ => None,
    }
}

async fn pins(host: Host, resource: Resource) -> Result<Vec<Pin>, Error> {
    let heads = host.query_all(|page| messaging_trait::ask::Heads {
        of: Places::PartsOf(resource.clone()),
        page,
    });
    let heads = heads.await?;
    let heads = heads.iter().filter_map(|head| head.read());
    let said = heads.filter(|head| head.shown.is_some_and(|shown| shown > 0));
    let read = said.filter_map(|head| Some((spot_of(&head)?, head.at)));
    let read = read.map(|(spot, at)| {
        let page = PageRequest::default();
        let speakers = host.query(messaging_trait::ask::Speakers { at, page });
        async move {
            let speakers = speakers.await?.items;
            let speakers = speakers.iter().filter_map(|speaker| speaker.read());
            let first = speakers.min_by_key(|speaker| speaker.first);
            let by = first.and_then(|speaker| speaker.who.account());
            Ok::<Pin, Error>(Pin { spot, by })
        }
    });
    futures::future::try_join_all(read).await
}

impl Canvas {
    pub fn follows_who_keeps_what_is_said(&mut self, cx: &mut Context<Self>) {
        cx.follow_seat(self, MESSAGING, |view| &mut view.talks.seat, |_, _| {});
    }

    pub fn is_seated(&mut self, session: &Session, cx: &mut Context<Self>) {
        let runs_as = session.runs_as(PROGRAM);
        let is_known = self.talks.runs_as == runs_as;
        self.talks.runs_as = runs_as.to_owned();
        self.talks.chain = Some(session.chain_id.clone());
        let follows_a_canvas = !is_known && !self.path.is_empty();
        if follows_a_canvas {
            self.follows_what_is_said(cx);
        }
    }

    fn talked_about(&self) -> Resource {
        Resource::new(&self.talks.runs_as, CANVAS, &talk_id(&self.path))
    }

    /// Follows where on the canvas that is opened something was said.
    pub fn follows_what_is_said(&mut self, cx: &mut Context<Self>) {
        self.talks.pins.clear();
        if self.talks.runs_as.is_empty() {
            return;
        }
        let resource = self.talked_about();
        self.talks.reading = Some(cx.keep(
            move |_: &mut Canvas, reading| pins(reading.host(), resource.clone()),
            |view: &mut Canvas, pins, cx| match pins {
                Ok(pins) => {
                    view.talks.pins = pins;
                    cx.notify();
                }
                Err(refusal) => cx.log_refused("what is said about the canvas", &refusal),
            },
        ));
    }

    fn talks_about(&mut self, about: Option<Spot>, cx: &mut Context<Self>) {
        self.talks.is_open = true;
        self.talks.about = about;
        cx.notify();
    }

    fn shuts_the_talk(&mut self, cx: &mut Context<Self>) {
        self.talks.is_open = false;
        self.talks.about = None;
        self.talks.pressed = None;
        cx.notify();
    }

    pub(super) fn opens_at(&mut self, at: Option<At>) {
        self.talks.about = None;
        self.talks.pressed = None;
        self.talks.opening = None;
        self.talks.is_open = false;
        self.frame = match at {
            Some(At::Talk(spot)) => {
                self.talks.opening = Some(spot);
                None
            }
            Some(At::Frame(frame)) => Some(frame),
            None => None,
        };
    }

    /// A comment opens with the frame it is about in sight, even when it is the whole frame.
    pub fn leads_to_what_is_talked_about(&mut self) {
        let Some(spot) = self.talks.opening.as_ref() else {
            return;
        };
        let is_frame = |id: &str| self.frames().iter().any(|frame| frame.id == id);
        let mut at = match spot {
            Spot::Node(id) => id.clone(),
            Spot::Area { frame, .. } => frame.clone(),
        };
        let Some(document) = self.on_screen().and_then(Store::document) else {
            return;
        };
        let up = document::parents(document.links());
        while let Some(parent) = up.get(at.as_str()).filter(|_| !is_frame(&at)) {
            at = (*parent).to_owned();
        }
        self.frame = is_frame(&at).then_some(at);
        self.talks.is_open = true;
        self.talks.about = self.talks.opening.take();
    }

    /// Where a spot is on the canvas, while its frame is drawn.
    fn stands(&self, spot: &Spot) -> Option<Rectangle> {
        let mut drawings = self.drawn.iter().flat_map(Drawn::drawings);
        match spot {
            Spot::Node(id) => drawings.find_map(|drawing| drawing.bounds(id)),
            Spot::Area {
                frame,
                x,
                y,
                width,
                height,
            } => {
                let frame = drawings.find_map(|drawing| drawing.bounds(frame))?;
                Some(Rectangle {
                    x: frame.x + *x as f32,
                    y: frame.y + *y as f32,
                    width: *width as f32,
                    height: *height as f32,
                })
            }
        }
    }

    /// The thing on top at a point of the canvas, or what lies behind the one that is talked about
    /// already, so that another press goes on from a button's words to the button.
    fn thing_at(&self, at: [f32; 2]) -> Option<Spot> {
        let hits = |drawing: &Drawing| Some(drawing.hits(at)).filter(|hits| !hits.is_empty());
        let hits = self.drawn.as_ref()?.drawings().find_map(hits)?;
        let held = match &self.talks.about {
            Some(Spot::Node(id)) => hits.iter().position(|hit| hit == id),
            _ => None,
        };
        let next = held.map_or(0, |held| (held + 1) % hits.len());
        hits.into_iter().nth(next).map(Spot::Node)
    }

    /// The area between two points of the canvas, of the frame the first of them is in.
    fn area_between(&self, [from, to]: [[f32; 2]; 2]) -> Option<Spot> {
        let holds = |area: &Area| {
            let within = |axis: usize| {
                let end = area.at[axis] + area.size[axis];
                (area.at[axis]..end).contains(&from[axis])
            };
            within(0) && within(1)
        };
        let (frame, area) = self.areas.iter().find(|(_, area)| holds(area))?;
        let start = |axis: usize| from[axis].min(to[axis]) - area.at[axis];
        let long = |axis: usize| (from[axis] - to[axis]).abs();
        Some(Spot::Area {
            frame: frame.clone(),
            x: start(0).round() as i32,
            y: start(1).round() as i32,
            width: long(0).round() as u32,
            height: long(1).round() as u32,
        })
    }

    fn has_drawn(&self) -> Option<[[f32; 2]; 2]> {
        let [from, to] = self.talks.pressed?;
        let far = (from[0] - to[0]).hypot(from[1] - to[1]) * self.stage.scale();
        (far >= DRAWS).then_some([from, to])
    }

    /// `paper` whose presses take hold of what to talk about.
    fn lifts(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        let drawn = self.has_drawn();
        let pressed = self.talks.pressed.take();
        cx.notify();
        let spot = match drawn {
            Some(drawn) => self.area_between(drawn),
            None => pressed.and_then(|[at, _]| self.thing_at(at)),
        };
        if spot.is_some() {
            self.talks_about(spot, cx);
        }
    }

    pub fn takes_hold(&self, paper: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let only_looks = !self.talks.is_open || self.in_place;
        if only_looks {
            return paper;
        }
        let began = cx.listener(|view: &mut Canvas, event: &MouseDownEvent, _, _| {
            let at = view.stage.on_canvas(view.stage.on_paper(event.position));
            view.talks.pressed = Some([at, at]);
        });
        let went = cx.listener(|view: &mut Canvas, event: &MouseMoveEvent, _, cx| {
            let at = view.stage.on_canvas(view.stage.on_paper(event.position));
            if let Some([_, to]) = &mut view.talks.pressed {
                *to = at;
                cx.notify();
            }
        });
        let let_go = cx.listener(|view: &mut Canvas, _: &(), _, cx| {
            view.talks.pressed = None;
            cx.notify();
        });
        paper
            .role(Role::Group)
            .aria_label(say!(canvas))
            .focusable()
            .tab_index(0)
            .cursor(CursorStyle::Crosshair)
            // A press that nothing takes selects the words it is drawn over.
            .on_click(cx.listener(|_: &mut Canvas, _: &ClickEvent, _, _| {}))
            .consumes_click()
            .on_mouse_down(MouseButton::Left, began)
            .on_mouse_move(went)
            .capture_any_mouse_up(cx.listener(Canvas::lifts))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Canvas::lifts))
            .on_press_cancel(let_go)
    }

    /// The pins, and the edge round what is talked about or being drawn round, over the paper.
    pub fn talked_over(&self, cx: &mut Context<Self>) -> Vec<Div> {
        if self.in_place {
            return Vec::new();
        }
        let theme = *cx.global::<Theme>();
        let scale = self.stage.scale();
        let on_paper = |at: Rectangle| {
            let area = Area {
                at: [at.x, at.y],
                size: [at.width, at.height],
            };
            let seen = self.stage.seen(area)?;
            Some((seen, [at.width * scale, at.height * scale]))
        };
        let drawn = self.has_drawn().map(|[from, to]| Rectangle {
            x: from[0].min(to[0]),
            y: from[1].min(to[1]),
            width: (from[0] - to[0]).abs(),
            height: (from[1] - to[1]).abs(),
        });
        let about = self.talks.about.as_ref().filter(|_| self.talks.is_open);
        let round = drawn.or_else(|| self.stands(about?)).and_then(on_paper);
        let round = round.map(|(at, [wide, high])| {
            let edge = div()
                .w(px(wide))
                .h(px(high))
                .border_2()
                .border_color(theme.accent);
            put_at(at, edge)
        });
        let pins = self.talks.pins.iter().filter_map(|pin| {
            let (at, [wide, _]) = on_paper(self.stands(&pin.spot)?)?;
            let corner = [at[0] + wide - PIN / 4., at[1] - PIN * 3. / 4.];
            let corner = [corner[0], corner[1].max(0.)];
            Some(put_at(corner, self.pin(pin, &theme, cx)))
        });
        round.into_iter().chain(pins).collect()
    }

    fn pin(&self, pin: &Pin, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_open = self.talks.is_open && self.talks.about.as_ref() == Some(&pin.spot);
        let accounts = self.drew.accounts();
        let name = pin.by.and_then(|by| accounts.names().called_or_number(by));
        let said = name.map_or(say!(comment).to_owned(), |name| say!(comment_by, name));
        let face = pin.by.map(|by| accounts.faces().of(by));
        let side = design::rem(f64::from(PIN - 6.));
        let spot = pin.spot.clone();
        let opens = cx.listener(move |view: &mut Canvas, _: &ClickEvent, _, cx| {
            view.talks_about(Some(spot.clone()), cx);
        });
        let ground = match is_open {
            true => theme.accent,
            false => theme.background,
        };
        div()
            .id(ElementId::Name(
                format!("canvas/pin:{}:{}", pin.spot.kind(), pin.spot.id()).into(),
            ))
            .role(Role::Button)
            .focusable()
            .aria_label(said)
            .size(px(PIN))
            .flex()
            .items_center()
            .justify_center()
            .rounded_t_full()
            .rounded_br_full()
            .bg(ground)
            .border_1()
            .border_color(theme.accent)
            .cursor(CursorStyle::PointingHand)
            .children(face.map(|face| design::face(face, side, theme)))
            .on_click(opens)
    }

    /// The button that shows what is said about the canvas.
    pub fn talk_button(
        &self,
        ladder: &design::Ladder,
        cx: &Context<Self>,
    ) -> impl IntoElement + Styled + use<> {
        let theme = *cx.global::<Theme>();
        let press =
            cx.listener(
                |view: &mut Canvas, _: &ClickEvent, _, cx| match view.talks.is_open {
                    true => view.shuts_the_talk(cx),
                    false => view.talks_about(None, cx),
                },
            );
        let glyph = design::icon("message-square", ladder.icon);
        let button =
            design::icon_button("canvas/talk", glyph, say!(comments), ladder, &theme, press);
        button.toggled(self.talks.is_open)
    }

    /// The talk about what was taken hold of, or about the canvas.
    pub fn with_talk(
        &self,
        viewer: Stateful<Div>,
        ladder: &design::Ladder,
        cx: &mut Context<Self>,
    ) -> Div {
        let paper = self.drawn(viewer, cx).flex_1().min_w_0().min_h_0();
        let both = div().flex().flex_1().min_h_0().child(paper);
        if !self.talks.is_open {
            return both;
        }
        let talk = self.talk(ladder, cx);
        match design::one_page(BESIDE, cx) {
            true => both.flex_col().child(talk.w_full().flex_1().border_t_1()),
            false => both.child(talk.w(BESIDE).h_full().flex_none().border_l_1()),
        }
    }

    fn talk(&self, ladder: &design::Ladder, cx: &mut Context<Self>) -> Div {
        let theme = *cx.global::<Theme>();
        let about = self.talks.about.as_ref();
        let name = match about {
            Some(spot) => self.called(spot),
            None => say!(whole_canvas).to_owned(),
        };
        let mut place = Address::of(self.talked_about());
        let part = about.map(|spot| Part::new(spot.kind(), &talk_id(&spot.id())));
        place.anchor.extend(part);
        let link = (self.talks.chain.as_ref())
            .zip(self.talks.seat.program())
            .and_then(|(chain, keeps)| view::talk::link_to(chain, keeps, &place, None));
        let of = about
            .map(|spot| format!("{}:{}", spot.kind(), spot.id()))
            .unwrap_or_default();
        let talk = link.map(|link| {
            view::embed(SharedString::from(format!("canvas/talk:{of}")), link)
                .body()
                .shares_layer()
                .given(frame::encode(&Given::default()))
                .w_full()
                .flex_1()
                .min_h_0()
        });
        let shut = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
            view.shuts_the_talk(cx);
        });
        let whole = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
            view.talks_about(None, cx);
        });
        let back = about.map(|_| {
            let glyph = design::icon("chevron-left", ladder.icon);
            design::icon_button(
                "canvas/talk-whole",
                glyph,
                say!(comments_on_canvas),
                ladder,
                &theme,
                whole,
            )
        });
        let glyph = design::icon("x", ladder.icon);
        let shut =
            design::icon_button("canvas/talk-shut", glyph, say!(close), ladder, &theme, shut);
        let title = design::heading("canvas/talk-title", name, 1, &theme);
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::MD)
            .py(design::space::SM)
            .border_b_1()
            .border_color(theme.border)
            .children(back)
            .child(title.flex_1().min_w_0().truncate())
            .child(shut);
        let hint = about.is_none().then(|| {
            let hint = match ladder.touch {
                true => say!(press_what_you_mean),
                false => say!(press_what_you_mean_or),
            };
            design::quiet(hint, &theme)
                .flex_none()
                .px(design::space::MD)
                .py(design::space::SM)
        });
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .border_color(theme.border)
            .child(head)
            .children(hint)
            .children(talk)
    }

    /// What a spot is called over its talk.
    fn called(&self, spot: &Spot) -> String {
        let document = self.on_screen().and_then(Store::document);
        let named = |id: &str| document.and_then(|document| document.name(id));
        match spot {
            Spot::Node(id) => named(id).unwrap_or_else(|| say!(something_that_is_gone).to_owned()),
            Spot::Area { frame, .. } => match named(frame) {
                Some(frame) => say!(an_area_of, frame),
                None => say!(something_that_is_gone).to_owned(),
            },
        }
    }
}
