//! How wide a list's row is: as wide as its list, however its author lays out what is in it.
use super::*;
use gpui::{Length, relative};

const LAID: [&str; 4] = ["flex", "grid", "block", "narrow"];

#[derive(Default, Serialize, Deserialize)]
struct Lists {
    #[serde(skip)]
    plain: ListState,
    #[serde(skip)]
    kept: ListState,
}

impl View for Lists {
    const NAME: &'static str = "Lists";
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        let rows = || ListState::new(LAID.len(), ListAlignment::Top, px(0.));
        Self {
            plain: rows(),
            kept: rows(),
        }
    }
}

fn row(list: &str, at: usize) -> Stateful<Div> {
    let id = format!("{list}-{}", LAID[at]);
    let within = div().id(format!("{id}-within")).flex().child("words");
    let row = div().id(id).child(within);
    match LAID[at] {
        "flex" => row.flex().flex_col(),
        "grid" => row.grid(),
        "narrow" => row.flex().w(px(40.)),
        _ => row.p(px(1.)),
    }
}

impl Render for Lists {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let remembered = cx.processor(|_, at: usize, _, cx| {
            let drawn = cx.memo(("remembered", at), at, move |_, _, _| row("plain", at));
            drawn.into_any_element()
        });
        let kept = list("kept", self.kept.clone(), |at, _, _| {
            row("kept", at).into_any_element()
        });
        let uniform = uniform_list("uniform", LAID.len(), |range, _, _| {
            range.map(|at| row("uniform", at)).collect::<Vec<_>>()
        });
        div()
            .child(list("plain", self.plain.clone(), remembered))
            .child(kept.rows_read((), |_, _, _| RowsMoved::All))
            .child(uniform)
    }
}

#[test]
fn a_row_is_as_wide_as_its_list_unless_it_names_a_width() {
    let mut cx = TestAppContext::new();
    cx.open::<Lists>();
    let whole: Option<Length> = Some(relative(1.).into());
    for list in ["plain", "kept", "uniform"] {
        let width = |of: &str| cx.style(&format!("{list}-{of}")).size.width;
        assert_eq!([width("flex"), width("grid")], [whole; 2], "{list}");
        assert_eq!(width("block"), None, "{list}: a block fills it as it is");
        assert_eq!(width("narrow"), Some(px(40.).into()), "{list}");
        assert_eq!(width("flex-within"), None, "{list}: only the row itself");
    }
}
