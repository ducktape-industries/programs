//! My boards: who sees them and New board, over a row for each that opens it.
use super::*;

impl Kit {
    fn refused(&self, why: String, again: AnyElement) -> Div {
        row()
            .flex_wrap()
            .gap(space::SM)
            .px(space::BLOCK)
            .py(space::SM)
            .child(div().text_color(self.t.danger).child(why))
            .child(again)
    }
}

impl Sketches {
    pub(super) fn shelf(&self, k: &Kit, cx: Cx) -> Div {
        let heading =
            (!k.l.touch).then(|| design::heading("boards-head", say!(my_boards), 1, &k.t));
        let words = div()
            .flex()
            .flex_col()
            .flex_1()
            .flex_basis(design::rem(200.))
            .min_w_0()
            .gap(space::XXS)
            .children(heading)
            .child(design::quiet(say!(anyone_on_this_network_can), &k.t));
        let head = row()
            .flex_none()
            .flex_wrap()
            .gap(space::MD)
            .px(space::BLOCK)
            .py(space::MD)
            .border_b_1()
            .border_color(k.t.border)
            .child(words)
            .children((self.has_an_account()).then(|| k.creates(self, cx)));
        let mut pane = div()
            .id("boards")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col();
        let around = || div().px(space::BLOCK).py(space::SM);
        if let Creating::Refused(why) = &self.creating {
            pane = pane.child(around().text_color(k.t.danger).child(why.clone()));
        }
        if let Some(refused) = self.session.seed.failed() {
            let again = k.button("retry-seed", say!(retry), true, cx, |v, cx| v.seed(cx));
            pane = pane.child(k.refused(design::sentence(refused), again));
        }
        let mine = self.mine.as_ref();
        if let Some(refused) = mine.and_then(|mine| mine.failed().or(mine.stale())) {
            let again = k.button("retry", say!(retry), true, cx, |v, cx| v.list(cx));
            pane = pane.child(k.refused(design::sentence(refused), again));
        }
        if let Some(elsewhere) = &self.elsewhere {
            pane = pane.child(around().child(self.elsewhere_line(elsewhere, k, cx)));
        }
        if let Some(nobody) = self.nobody() {
            let yours = say!(your_boards);
            pane = pane.child(nobody.screen("boards-nobody", "pencil", yours, &k.l, &k.t, cx));
        }
        let boards = mine.map_or(&[][..], Paged::rows);
        if !boards.is_empty() {
            let numbers: Vec<u64> = boards.iter().map(|board| board.id).collect();
            let list = k.walked(
                ("boards-list", say!(my_boards)),
                &self.walks.boards,
                &numbers,
                cx,
            );
            let (list, made) = design::partly(list, mine.is_some_and(Paged::goes_on));
            let lines = boards.iter().enumerate().map(|(at, board)| {
                let id = format!("board-{}", board.id);
                let address = self.session.link(&Address::Board(board.id));
                k.line(&made, at, id, title(board), |row| {
                    let opens = design::chevron(&k.l, &k.t);
                    row.when_some(address, |row, address| row.resource(address))
                        .child(k.named(title(board)))
                        .child(opens)
                })
            });
            pane = pane.child(list.flex().flex_col().children(lines));
        }
        if mine.is_some_and(Paged::is_loading) {
            let boards = design::coming("boards-reading", say!(reading_your_boards), &k.l, &k.t);
            let boards = boards.names(design::Lead::Nothing, design::placeholder::PAGE);
            pane = pane.child(boards.build());
        }
        let has_none = mine.is_some_and(|mine| {
            !mine.is_loading() & mine.failed().is_none() & mine.rows().is_empty()
        });
        if has_none {
            let none = design::quiet(say!(you_have_made_no_board), &k.t);
            pane = pane.child(around().child(none.id("boards-none")));
        }
        let further = mine.map_or(Further::Ended, Paged::further);
        let more = k.more(
            further,
            ("more-boards", say!(boards_in_text)),
            cx,
            |v, cx| {
                if let Some(mine) = &mut v.mine {
                    mine.more(cx);
                }
            },
        );
        let nowhere = self.visits.led_nowhere(|v| &mut v.visits, &k.l, &k.t, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .children(nowhere)
            .child(pane.children(more.map(|more| more.px(space::BLOCK))))
    }
}
