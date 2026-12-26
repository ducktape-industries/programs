//! The keys a press owes to what it opened, while that is still read. The debt ends at the person's
//! next press, key or Tab: the keys are where he works by then, and moving them would send what he
//! types somewhere else.
use crate::prelude::*;

/// Where the keys are owed. The view hears the person through it on its root, and pays as it settles.
#[derive(Clone, Copy, Debug)]
pub struct KeysOwed<To>(Option<To>);

impl<To> Default for KeysOwed<To> {
    fn default() -> Self {
        Self(None)
    }
}

impl<To: Clone + 'static> KeysOwed<To> {
    pub fn owe(&mut self, to: To) {
        self.0 = Some(to);
    }

    pub fn to(&self) -> Option<To> {
        self.0.clone()
    }

    pub fn end(&mut self) {
        self.0 = None;
    }

    pub fn ends_at_an_act<V: 'static, E: InteractiveElement>(
        &self,
        root: E,
        owed: fn(&mut V) -> &mut Self,
        cx: &Context<V>,
    ) -> E {
        if self.0.is_none() {
            return root;
        }
        let ends = move |view: &mut V, cx: &mut Context<V>| {
            owed(view).end();
            cx.notify();
        };
        let inside = cx.listener(move |view, _: &MouseDownEvent, _, cx| ends(view, cx));
        let outside = cx.listener(move |view, _: &MouseDownEvent, _, cx| ends(view, cx));
        let typed = cx.listener(move |view, key: &KeyDownEvent, _, cx| {
            if !key.is_held {
                ends(view, cx);
            }
        });
        let tabbed = cx.listener(move |view, key: &KeyUpEvent, _, cx| {
            if key.keystroke.key == "tab" {
                ends(view, cx);
            }
        });
        root.capture_any_mouse_down(inside)
            .on_mouse_down_out(outside)
            .capture_key_down(typed)
            .capture_key_up(tabbed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestAppContext;

    const LIST: &str = "ports-list";
    const SEARCH: &str = "ports-search";

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Ports {
        sought: TextField,
        is_read: bool,
        #[serde(skip)]
        keys: KeysOwed<&'static str>,
    }

    impl View for Ports {
        const NAME: &'static str = "Ports";
        const CAPABILITIES: &'static [Capability] = &[Capability::Host];

        fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
            cx.observe_self(|view, window, _| {
                if let Some(to) = view.keys.to().filter(|_| view.is_read) {
                    view.keys.end();
                    window.focus(to);
                }
            })
            .detach();
        }
    }

    impl Render for Ports {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let open = cx.listener(|view, _: &ClickEvent, _, cx| {
                view.keys.owe(LIST);
                cx.notify();
            });
            let root = div().id("ports").role(Role::Group).aria_label("Ports");
            let root = self.keys.ends_at_an_act(root, |view| &mut view.keys, cx);
            let listed = div().id(LIST).role(Role::ListBox).aria_label("The ports");
            root.child(
                div()
                    .id("ports-open")
                    .role(Role::Button)
                    .aria_label("Open")
                    .focusable()
                    .on_click(open),
            )
            .child(Input::new(SEARCH, &self.sought, "Search the ports"))
            .children(self.is_read.then(|| listed.focusable()))
        }
    }

    fn keys_after(acts: impl FnOnce(&mut TestAppContext)) -> Option<String> {
        let mut cx = TestAppContext::new();
        let view = cx.open::<Ports>();
        cx.simulate_focus("ports-open");
        cx.simulate_enter("ports-open");
        acts(&mut cx);
        cx.update(&view, |view, _, cx| {
            view.is_read = true;
            cx.notify();
        });
        cx.run_until_parked();
        cx.focused()?.key().map(str::to_owned)
    }

    #[test]
    fn the_keys_go_to_what_was_opened_as_it_is_read() {
        assert_eq!(keys_after(|_| {}).as_deref(), Some(LIST));
        let lets_enter_up = |cx: &mut TestAppContext| cx.simulate_key_up("ports-open", "enter");
        assert_eq!(keys_after(lets_enter_up).as_deref(), Some(LIST));
    }

    #[test]
    fn the_keys_stay_where_the_person_put_them_meanwhile() {
        let presses = |cx: &mut TestAppContext| {
            cx.simulate_mouse_down(SEARCH, MouseDownEvent::default());
        };
        assert_eq!(keys_after(presses).as_deref(), Some(SEARCH));
        let types = |cx: &mut TestAppContext| {
            cx.simulate_focus(SEARCH);
            cx.simulate_key_down(SEARCH, "o");
        };
        assert_eq!(keys_after(types).as_deref(), Some(SEARCH));
        let tabs = |cx: &mut TestAppContext| {
            cx.simulate_tab(true);
            cx.simulate_key_up(SEARCH, "tab");
        };
        assert_eq!(keys_after(tabs).as_deref(), Some(SEARCH));
    }
}
