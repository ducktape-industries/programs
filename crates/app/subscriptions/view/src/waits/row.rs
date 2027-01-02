//! One question and the actions its sender offers, folded or told in full.
use super::*;
use view::relative;

impl Now {
    pub(crate) fn requests(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.waits.is_present() {
            return None;
        }
        if let Some(why) = self.waits.refusal() {
            let again = cx.listener(|view, _: &ClickEvent, _, cx| {
                view.waits.read.try_anew();
                view.follow_waits(cx);
                cx.notify();
            });
            return Some(
                design::refused("waits", design::sentence(why), ladder, theme, again)
                    .into_any_element(),
            );
        }
        let said = self.waits_said();
        let head = div()
            .id("waits-head")
            .px(if self.slim() { space::SM } else { side(ladder) })
            .py(space::SM)
            .text_type(ladder.body)
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.warning)
            .child(said.clone());
        let (ladder, theme) = (*ladder, *theme);
        let paint = cx.processor(move |view: &mut Now, at: usize, _, cx| {
            view.wait_row(&view.waits.drawn[at], &ladder, &theme, cx)
                .into_any_element()
        });
        let paint = move |at: usize, window: &mut Window, app: &mut App| paint(at, window, app);
        let rows = view::list("waits-rows", self.waits.rows.clone(), paint)
            .with_sizing_behavior(ListSizingBehavior::Infer)
            .w_full()
            .flex_none();
        let list = div()
            .id("waits-list")
            .flex_none()
            .flex()
            .flex_col()
            .role(Role::List)
            .aria_label(said)
            .child(rows);
        Some(
            div()
                .id("waits")
                .flex_none()
                .flex()
                .flex_col()
                .child(head)
                .child(list)
                .pb(space::SM)
                .into_any_element(),
        )
    }

    fn waits_said(&self) -> SharedString {
        match self.waits.count() {
            0 => NOTHING.into(),
            1 => say!(n1_thing_waits_on_you).into(),
            many => say!(many_things_wait_on_you, many).into(),
        }
    }

    fn wait_row(
        &self,
        waiting: &Waiting,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = waiting.id();
        let told = self.waits.told.as_deref() == Some(id);
        let link = waiting
            .row
            .link
            .as_deref()
            .and_then(|path| ducklink::on_chain(&self.reader.as_ref()?.0, path));
        let (_, rest) = waiting.context();
        let said = (told && !rest.is_empty()).then(|| {
            let lines = rest.lines().filter(|line| !line.trim().is_empty());
            let words = div()
                .flex()
                .flex_col()
                .gap(space::SM)
                .text_type(ladder.body)
                .text_color(theme.foreground)
                .children(lines.map(|line| div().child(line.to_owned())));
            let said = self
                .under_the_lead(words, ladder)
                .id(format!("wait-{id}-said"));
            let Some(link) = link.clone() else {
                return said;
            };
            let raised = theme.hover;
            let said = pressable(said, rest.to_owned())
                .hover(move |style| style.bg(raised))
                .on_click(Self::opens(&link, cx))
                .resource(link);
            design::pressed_row(said, ladder)
        });
        let presses = self.wait_presses(waiting, link, told, ladder, theme, cx);
        div()
            .id(format!("wait-{id}"))
            .role(Role::ListItem)
            .flex_none()
            .flex()
            .flex_col()
            .motion(design::folds())
            .child(self.wait_head(waiting, told, ladder, theme, cx))
            .when(self.slim() && told, |d| {
                let (caption, _) = waiting.context();
                let question = div().text_type(ladder.body).child(waiting.row.text.clone());
                let place = div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(caption.to_owned());
                d.child(
                    div()
                        .px(space::SM)
                        .pb(space::SM)
                        .flex()
                        .flex_col()
                        .gap(space::XS)
                        .child(question)
                        .when(!caption.is_empty(), |d| d.child(place)),
                )
            })
            .children(said)
            .children(presses.map(|presses| {
                self.under_the_lead(presses, ladder)
                    .when(told, |d| d.pt(space::SM))
            }))
            .when(told || !self.slim(), |d| d.pb(space::SM))
    }

    fn under_the_lead(&self, words: Div, ladder: &Ladder) -> Div {
        if self.slim() {
            return words.w_full().px(space::SM);
        }
        in_columns(ladder)
            .child(div().flex_none().w(FACE))
            .child(design::beside(words))
    }

    fn wait_head(
        &self,
        waiting: &Waiting,
        told: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = waiting.id();
        let row = &waiting.row;
        let question = &row.text;
        let (caption_line, rest) = waiting.context();
        let context = !caption_line.is_empty();
        let slim = self.slim();
        let side = if slim { now_line::FACE.side } else { FACE };
        let asks = self.waits.still_asks(id);
        let due = waiting.due() && asks;
        let face = match row.who {
            Some(who) => {
                let worn = self
                    .accounts
                    .faces()
                    .stirring(who, due.then_some(Stirs::Asking));
                design::stirring(worn, side, theme)
            }
            None => div()
                .size(side)
                .flex()
                .items_center()
                .justify_center()
                .child(design::icon("message-circle", ladder.icon_row).text_color(theme.muted)),
        };
        let rim = due.then_some(Rim::AsksAPerson);
        let lead = design::rimmed(format!("wait-{id}-face"), face, side, rim, theme);
        let who = row.who.map(|who| {
            self.accounts
                .names()
                .member(&Principal::Account(who))
                .to_string()
        });
        let age = row
            .at
            .0
            .and_then(|at| cx.timed(move |now| design::ago_in_words(now, at)));
        let has_preview = !told && !rest.is_empty();
        let head = if slim {
            let words = match told {
                false => design::one_line(div(), ladder).child(question.replace(['\n', '\r'], " ")),
                true => {
                    let sender = who
                        .iter()
                        .chain(&age)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" · ");
                    div().text_color(theme.muted).child(sender)
                }
            };
            let head = div()
                .id(format!("wait-{id}-head"))
                .w_full()
                .flex()
                .items_center()
                .min_h(now_line::HEIGHT)
                .gap(if ladder.narrow { space::XXS } else { space::SM })
                .px(if ladder.narrow { space::XS } else { space::SM });
            design::wraps(head, ladder)
                .child(lead)
                .child(design::beside(words).text_type(ladder.secondary))
        } else {
            in_columns(ladder)
                .id(format!("wait-{id}-head"))
                .py(rem(10.))
                .child(lead)
                .child(self.wait_words(waiting, told, who.as_deref(), ladder, theme, cx))
        };
        if !asks {
            return head.role(Role::Group).aria_label(question.to_owned());
        }
        let turned = id.to_owned();
        let turns = cx.listener(move |view, _: &ClickEvent, _, cx| view.turn_wait(&turned, cx));
        let description = [
            who,
            context.then(|| caption_line.to_owned()),
            age,
            has_preview.then(|| rest.to_owned()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(". ");
        let raised = theme.hover;
        let head = head
            .hover(move |style| style.bg(raised))
            .aria_expanded(told)
            .when(!description.is_empty(), |head| {
                head.aria_description(description)
            })
            .on_click(turns)
            .child(
                on_the_first_line(ladder)
                    .child(design::fold_mark(told, ladder.icon_row).text_color(theme.faint)),
            );
        design::pressed_row(pressable(head, question.to_owned()), ladder)
    }

    fn wait_words(
        &self,
        waiting: &Waiting,
        told: bool,
        who: Option<&str>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = waiting.id();
        let question = &waiting.row.text;
        let (caption_line, rest) = waiting.context();
        let context = !caption_line.is_empty();
        let has_preview = !told && !rest.is_empty();
        let due = waiting.due() && self.waits.still_asks(id);
        let measure = !told && waiting.due() && waiting.press().is_some();
        let title = div()
            .text_type(ladder.body)
            .font_weight(if due {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .text_color(if due | told {
                theme.foreground
            } else {
                theme.muted
            })
            .when(!told && !measure, |title| title.line_clamp(QUESTION_LINES))
            .child(question.to_owned());
        let caption = div()
            .flex()
            .items_start()
            .gap(space::XS)
            .text_type(ladder.secondary)
            .text_color(theme.muted);
        let dot = || div().flex_none().child("·");
        let asker = who.map(|name| {
            let asker = div().id(format!("wait-{id}-who")).flex_none();
            asker.max_w(relative(0.4)).truncate().child(name.to_owned())
        });
        let age = waiting
            .row
            .at
            .0
            .map(|at| design::aged(format!("wait-{id}-ago"), at, design::ago_in_words));
        let caption = caption
            .children(asker)
            .when(context && who.is_some(), |d| d.child(dot()))
            .when(context, |d| {
                d.child(
                    div()
                        .min_w_0()
                        .when(!told, |line| line.truncate())
                        .child(caption_line.to_owned()),
                )
            })
            .when(age.is_some() && (context || who.is_some()), |d| {
                d.child(dot())
            })
            .children(age.map(|age| div().flex_none().child(age)));
        let words = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(title)
            .child(caption);
        let preview = |words: Div| {
            words.child(
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .when(!measure || context, |d| d.line_clamp(PREVIEW_LINES))
                    .child(rest.to_owned()),
            )
        };
        let words = words.when(has_preview && !context, preview);
        let words = match measure {
            true => self.folded_question(waiting, words, ladder, cx),
            false => words,
        };
        design::beside(div())
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(words)
            .when(has_preview && context, preview)
    }

    fn folded_question(
        &self,
        waiting: &Waiting,
        words: Div,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Div {
        let room =
            ladder.body.line_h() * QUESTION_LINES as f32 + space::XXS + ladder.secondary.line_h();
        let clip = div().flex().flex_col();
        let id = waiting.id.clone();
        let fits = self.waits.fits.contains(&id);
        let placed = cx.listener(move |view, bounds: &Bounds<Pixels>, _, cx| {
            let height = bounds.size.height;
            let whole = height > px(0.) && height <= room.to_pixels(cx.rem_size());
            let changed = match whole {
                true => view.waits.fits.insert(id.clone()),
                false => view.waits.fits.remove(&id),
            };
            if changed {
                cx.notify();
            }
        });
        let measure = sensor(format!("wait-{}-size", waiting.id()), words)
            .flex_shrink_0()
            .on_bounds(placed);
        clip.when(!fits, |clip| clip.max_h(room).overflow_hidden())
            .child(measure)
    }

    fn wait_presses(
        &self,
        waiting: &Waiting,
        link: Option<String>,
        told: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let id = waiting.id();
        let (out, refused) = match self.waits.given.get(id) {
            Some(Given::Sent { pressed, .. }) => (Some(pressed), None),
            Some(Given::Refused(said)) => (None, Some(said.clone())),
            Some(Given::Finished(pressed)) => {
                let said = match pressed {
                    Pressed::Answers { says } => say!(you_answered_it, it = says),
                    Pressed::Clears => match waiting.clears()?.0.leaves_it {
                        Unanswered::Declined => say!(declined).to_owned(),
                        _ => say!(cleared).to_owned(),
                    },
                };
                return Some(
                    div().child(
                        div()
                            .id(format!("wait-{id}-receipt"))
                            .flex()
                            .items_center()
                            .gap(space::XS)
                            .min_h(ladder.hit)
                            .text_type(ladder.body)
                            .text_color(theme.success)
                            .child(design::icon("check", ladder.icon_row))
                            .child(div().min_w_0().child(said)),
                    ),
                );
            }
            None => (None, None),
        };
        if self.slim() & !told {
            if let Some(pressed) = out {
                let label = match pressed {
                    Pressed::Answers { says } => says.clone(),
                    Pressed::Clears => waiting.clears()?.1.to_owned(),
                };
                return Some(div().child(design::spinner(
                    format!("wait-{id}-sending"),
                    label,
                    theme,
                )));
            }
            return refused.map(|said| div().child(refusal(id, said, ladder, theme)));
        }
        let is_answering = matches!(out, Some(Pressed::Answers { .. }));
        let is_clearing = out == Some(&Pressed::Clears);
        let changed = self.waits.has_changed(waiting) && out.is_none();
        let whole = self.waits.whole(waiting, self.slim());
        let answer = if changed {
            let given = id.to_owned();
            let shows =
                cx.listener(move |view, _: &ClickEvent, _, cx| view.show_what_changed(&given, cx));
            Some(
                design::button(format!("wait-{id}-changed"), CHANGED, ladder, theme, shows)
                    .wraps()
                    .into_any_element(),
            )
        } else {
            waiting.press().filter(|_| whole).map(|press| {
                let shown = waiting.clone();
                let says = press.says.clone();
                let answers = cx.listener(move |view, click: &ClickEvent, _, cx| {
                    if click.click_count() > 1 {
                        return;
                    }
                    view.press_wait(&shown, Pressed::Answers { says: says.clone() }, cx);
                });
                let said = press.says.clone();
                design::button(
                    format!("wait-{id}-answer"),
                    said.clone(),
                    ladder,
                    theme,
                    answers,
                )
                .named(say!(answer_it, it = said))
                .wraps()
                .kind(Kind::Primary)
                .busy(is_answering)
                .enabled(!is_clearing)
                .into_any_element()
            })
        };
        let opens_here = told || (waiting.due() && waiting.press().is_none() && !changed);
        let open = link.filter(|_| opens_here).map(|link| {
            let opens = Self::opens(&link, cx);
            let open = design::button(
                format!("wait-{id}-open"),
                crate::sentences::open,
                ladder,
                theme,
                opens,
            )
            .leads_to(Some(link));
            if self.slim() { open.wraps() } else { open }.into_any_element()
        });
        let clear = waiting
            .clears()
            .filter(|_| told && !changed)
            .map(|(_, word)| {
                let shown = waiting.clone();
                let clears = cx.listener(move |view, click: &ClickEvent, _, cx| {
                    if click.click_count() > 1 {
                        return;
                    }
                    view.press_wait(&shown, Pressed::Clears, cx)
                });
                let clear = design::button(format!("wait-{id}-clear"), word, ladder, theme, clears)
                    .kind(Kind::Quiet)
                    .busy(is_clearing)
                    .enabled(!is_answering);
                if self.slim() { clear.wraps() } else { clear }.into_any_element()
            });
        let has_other = open.is_some() || clear.is_some();
        let empty = !has_other && answer.is_none() && refused.is_none();
        if empty {
            return None;
        }
        let beside = open.into_iter().chain(clear);
        let presses = match ladder.touch {
            false if self.slim() => div()
                .flex()
                .flex_col()
                .gap(space::XS)
                .children(answer)
                .children(beside),
            true => {
                let halves = beside.map(|press| div().flex_1().min_w_0().child(press));
                let halves = div().flex().gap(space::SM).children(halves);
                div()
                    .flex()
                    .flex_col()
                    .gap(space::SM)
                    .children(answer)
                    .when(has_other, |d| d.child(halves))
            }
            false => {
                let answer = answer.map(|answer| div().max_w_full().child(answer));
                div()
                    .flex()
                    .flex_wrap()
                    .gap(space::XS)
                    .children(answer)
                    .children(beside)
            }
        };
        let refused = refused.map(|said| refusal(id, said, ladder, theme));
        Some(
            div()
                .flex()
                .flex_col()
                .gap(space::SM)
                .child(presses)
                .children(refused),
        )
    }

    fn opens(
        link: &str,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let link = link.to_owned();
        cx.listener(move |_, _: &ClickEvent, _, cx| cx.host().open_link_beside(&link))
    }
}

fn refusal(id: &str, said: String, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let said = div()
        .id(format!("wait-{id}-refused"))
        .text_type(ladder.secondary)
        .text_color(theme.danger)
        .child(said);
    design::alerted(said)
}

fn pressable(press: Stateful<Div>, name: impl Into<SharedString>) -> Stateful<Div> {
    press.role(Role::Button).aria_label(name).focusable()
}

fn side(ladder: &Ladder) -> Rems {
    if ladder.touch { rem(16.) } else { rem(20.) }
}

fn in_columns(ladder: &Ladder) -> Div {
    div()
        .w_full()
        .flex()
        .items_start()
        .gap(rem(12.))
        .px(side(ladder))
}

fn on_the_first_line(ladder: &Ladder) -> Div {
    div()
        .flex_none()
        .h(ladder.body.line_h())
        .flex()
        .items_center()
}
