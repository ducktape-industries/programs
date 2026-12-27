//! A value a person takes somewhere else: a key, an address, an id, a command. The whole of it is one
//! press that copies it. The glyph beside it says so before the press, and a check stands in the
//! glyph's place for a moment once the clipboard has it, or a cross where it was refused it.
use super::{Answers, Ladder, copies, done_icon, fonts, one_line, pressed, rem, space, spelled};
use crate::prelude::*;
use crate::{Div, Rems};

const GLYPH: &str = "copy";
const GLYPH_SIDE: Rems = rem(14.);
const OUTSIDE_THE_LINE: Rems = rem(2.);
const BESIDE_THE_WORDS: Rems = rem(4.);

pub struct ValueToCopy<'a> {
    id: SharedString,
    what: SharedString,
    value: String,
    shown: SharedString,
    heard: Option<SharedString>,
    is_mono: bool,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

pub fn value_to_copy<'a>(
    id: impl Into<SharedString>,
    what: impl Into<SharedString>,
    value: impl Into<String>,
    ladder: &'a Ladder,
    theme: &'a Theme,
) -> ValueToCopy<'a> {
    let value = value.into();
    ValueToCopy {
        id: id.into(),
        what: what.into(),
        shown: value.clone().into(),
        value,
        heard: None,
        is_mono: false,
        ladder,
        theme,
    }
}

fn is_a_key(shown: &str) -> bool {
    let mut named = ["sha256:", "sha1:"].into_iter();
    let digits = named.find_map(|hash| shown.strip_prefix(hash));
    (digits.unwrap_or(shown))
        .chars()
        .all(|letter| matches!(letter, '0'..='9' | 'a'..='f' | '…'))
}

impl ValueToCopy<'_> {
    pub fn shown(mut self, short: impl Into<SharedString>) -> Self {
        self.shown = short.into();
        self
    }

    pub fn heard(mut self, words: impl Into<SharedString>) -> Self {
        self.heard = Some(words.into());
        self
    }

    pub fn mono(mut self) -> Self {
        self.is_mono = true;
        self
    }

    pub fn copies<V: 'static>(
        self,
        given: &Answers,
        answers: fn(&mut V) -> &mut Answers,
        cx: &Context<V>,
    ) -> Div {
        let is_short_key = is_a_key(&self.shown) & (*self.shown != *self.value);
        let (value, control) = (self.value, self.id.clone());
        let press = cx.listener(move |_, _: &ClickEvent, _, cx| {
            copies(value.clone(), control.clone(), answers, cx);
        });
        let heard = self.heard.unwrap_or_else(|| match is_a_key(&self.shown) {
            true => spelled(&self.shown).into(),
            false => self.shown.clone(),
        });
        let (hover, reach) = match self.ladder.touch {
            true => (None, Rems(0.)),
            false => (Some(self.theme.surface_raised), OUTSIDE_THE_LINE),
        };
        let mark = done_icon(
            GLYPH,
            says!("Copied", "복사됨"),
            given.of(&self.id, cx),
            GLYPH_SIDE,
            self.theme,
        );
        let words = div()
            .min_w_0()
            .when(is_short_key, |words| one_line(words, self.ladder))
            .when(self.is_mono, |words| words.font_family(fonts::FAMILY_MONO))
            .child(self.shown);
        let whole = div()
            .id(ElementId::Name(self.id))
            .flex()
            .items_center()
            .gap(space::XS)
            .min_w_0()
            .min_h(self.ladder.hit)
            .px(BESIDE_THE_WORDS)
            .cursor_pointer()
            .when_some(hover, |whole, hover| {
                whole.hover(move |style| style.bg(hover))
            })
            .role(Role::Button)
            .aria_label(says!(
                format!("Copy {}", self.what),
                format!("{} 복사", self.what)
            ))
            .aria_description(heard)
            .focusable()
            .on_click(press)
            .consumes_click()
            .consumes_keys(["enter", "space"])
            .child(words)
            .child(mark.text_color(self.theme.muted));
        div()
            .flex()
            .min_w_0()
            .my(-reach)
            .mx(-BESIDE_THE_WORDS)
            .child(pressed(whole, self.ladder))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::short_hex;
    use crate::methods::{Capability, ClipboardWrite};
    use crate::testing::TestAppContext;

    const KEY: &str = "9f3a1b2c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6c21e";

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Shown {
        is_whole: bool,
        #[serde(skip)]
        answers: Answers,
    }

    impl crate::View for Shown {
        const NAME: &'static str = "Shown";
        const CAPABILITIES: &'static [Capability] = &[Capability::Clipboard];
    }

    impl crate::Render for Shown {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = *cx.global::<Theme>();
            let shown = match self.is_whole {
                true => KEY.to_owned(),
                false => short_hex(KEY),
            };
            value_to_copy("key", "node key", KEY, &window.ladder(), &theme)
                .shown(shown)
                .mono()
                .copies(&self.answers, |view| &mut view.answers, cx)
        }
    }

    #[test]
    fn a_key_is_read_letter_by_letter_and_a_command_as_its_words() {
        assert!(is_a_key(&short_hex(KEY)));
        assert!(!is_a_key("ducktape core check"));
        assert!(!is_a_key("10.0.0.1:4000"));
        assert!(is_a_key("sha256:9f3a1b2c…c21e"));
    }

    #[test]
    fn a_shortened_key_keeps_to_one_line_and_a_whole_one_goes_on() {
        let mut cx = TestAppContext::new();
        let shown = cx.open::<Shown>();
        cx.run_until_parked();
        assert_eq!(cx.cut(), ["9f3a1b2c…c21e"]);
        cx.update(&shown, |shown, _, cx| {
            shown.is_whole = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.has_text(KEY), "{:?}", cx.texts());
        assert_eq!(cx.cut(), [""; 0]);
    }

    #[test]
    fn the_whole_value_is_copied_and_the_press_is_answered_where_it_was_made() {
        let mut cx = TestAppContext::new();
        cx.host().handle::<ClipboardWrite>(|_| Ok(()));
        cx.open::<Shown>();
        cx.run_until_parked();
        assert!(cx.has_text("9f3a1b2c…c21e"), "{:?}", cx.texts());
        assert_eq!(cx.answers(), []);
        cx.simulate_click("key");
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<ClipboardWrite>(), [KEY]);
        assert_eq!(cx.answers(), [(1, "Copied")]);
        (cx.host())
            .refuse::<ClipboardWrite>("host_fault", "The browser did not let this page copy.");
        cx.simulate_click("key");
        cx.run_until_parked();
        assert_eq!(cx.answers(), [(2, "Failed")]);
    }
}
