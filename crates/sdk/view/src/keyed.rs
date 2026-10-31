//! Rows drawn from data, each filed under the id its key gives it: an item
//! whose id an earlier item took is left out, so two rows never share one.
use crate::ElementId;
use std::collections::HashSet;

pub fn keyed<T, Id: Into<ElementId>>(
    items: impl IntoIterator<Item = T>,
    id_of: impl Fn(&T) -> Id,
) -> impl Iterator<Item = (ElementId, T)> {
    let mut taken = HashSet::new();
    items.into_iter().filter_map(move |item| {
        let id: ElementId = id_of(&item).into();
        taken.insert(id.clone()).then_some((id, item))
    })
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use crate::testing::TestAppContext;
    use serde::{Deserialize, Serialize};

    #[derive(Default, Serialize, Deserialize)]
    struct Accounts {
        names: Vec<String>,
    }
    impl View for Accounts {
        const NAME: &'static str = "Accounts";
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self {
                names: vec!["codex".into(), "codex-2".into(), "codex".into()],
            }
        }
    }
    impl Render for Accounts {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().id("accounts").children(
                keyed(&self.names, |name| {
                    SharedString::from(format!("account-{name}"))
                })
                .map(|(id, name)| div().id(id).child(name.clone())),
            )
        }
    }

    #[test]
    fn rows_repeating_a_key_draw_once_under_it() {
        let mut cx = TestAppContext::new();
        cx.open::<Accounts>();
        assert_eq!(cx.texts(), ["codex", "codex-2"]);
    }
}
