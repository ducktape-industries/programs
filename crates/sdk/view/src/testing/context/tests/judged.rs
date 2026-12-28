use super::*;
use crate::testing::{authored_path, chain};

#[derive(Default, Serialize, Deserialize)]
struct Shelf;

impl View for Shelf {
    const NAME: &'static str = "Shelf";
}

impl Render for Shelf {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rows = crate::uniform_list("rows", 3, |range, _, _| {
            range
                .map(|row| crate::div().child(crate::div().id("name").child(format!("row {row}"))))
                .collect::<Vec<_>>()
        });
        crate::div().id("shelf").w(crate::px(300.)).child(rows)
    }
}

#[test]
#[should_panic(expected = "width 300 past the body's 200 at shelf")]
fn a_tree_no_frame_moved_is_judged_by_a_width_it_was_not() {
    let mut cx = TestAppContext::new();
    cx.open::<Shelf>();
    cx.fits = Some((200., crate::design::TOUCH));
    cx.simulate_drawn(true);
}

#[test]
fn a_node_is_found_by_the_path_it_is_filed_under() {
    let mut cx = TestAppContext::new();
    cx.open::<Shelf>();
    let mut filed = Vec::new();
    chain(cx.root(), &mut |chain| {
        let node = *chain.last().unwrap();
        if node.identity().is_some() {
            filed.push((authored_path(chain), std::ptr::from_ref(node)));
        }
        false
    });
    assert_eq!(filed.len(), 5, "the shelf, its rows and a name in each");
    let found = |path: &[wire::ElementIdWire]| {
        let chain = Focus::Path(path.to_vec()).chain(cx.root())?;
        chain.last().map(|node| std::ptr::from_ref(*node))
    };
    for (path, node) in &filed {
        assert_eq!(found(path), Some(*node), "{path:?}");
    }
    let (mut past, _) = filed.pop().unwrap();
    past[2] = wire::ElementIdWire::Integer(7);
    assert_eq!(found(&past), None);
}
