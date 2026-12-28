//! The way to an account for a reader who has none: a button where the app takes them there, and none
//! where it would do nothing.
use super::*;
use crate::methods::{Capability, HostMethods, HostShow, Hosted, Method, Place};
use crate::nobody::Nobody;
use crate::wire::ACCOUNT_STEP_LEVEL;

#[derive(Default, Serialize, Deserialize)]
struct Mine;

impl View for Mine {
    const NAME: &'static str = "Mine";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
}

impl Render for Mine {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, ladder) = (Theme::light(), window.ladder());
        Nobody::NoAccount.screen("mine", "bookmark", "what you saved", &ladder, &theme, cx)
    }
}

#[test]
fn the_frame_that_first_draws_it_asks_the_app_what_it_does() {
    let mut driver = crate::driver::Driver::<Mine>::new();
    let mut ticked = std::iter::repeat_with(|| {
        driver.tick_with(Vec::new(), |frame| {
            let asks = frame
                .requests
                .iter()
                .filter(|ask| ask.kind == HostMethods::KIND);
            (frame.root.is_some(), asks.count())
        })
    });
    assert_eq!(
        ticked.by_ref().take(3).find(|(drawn, _)| *drawn),
        Some((true, 1))
    );
    assert_eq!(ticked.next(), Some((false, 0)), "asked again");
}

fn opened_at(level: u32) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.host().handle::<HostMethods>(move |()| {
        let kinds = methods::ALL.iter().map(|kind| (*kind).to_owned()).collect();
        Ok(Hosted { level, kinds })
    });
    cx.host().handle::<HostShow>(|_| Ok(()));
    cx.open::<Mine>();
    cx.run_until_parked();
    cx
}

#[test]
fn a_reader_with_no_account_is_offered_one_where_the_app_takes_them_there() {
    let mut cx = opened_at(ACCOUNT_STEP_LEVEL);
    assert!(cx.has_text("Create account"), "{:?}", cx.texts());
    cx.simulate_click("mine-account");
    assert_eq!(cx.host().requests::<HostShow>(), [Place::Account]);
    assert_eq!(cx.host().requests::<HostMethods>().len(), 1);
}

#[test]
fn an_app_that_takes_them_nowhere_is_not_asked_to() {
    let cx = opened_at(ACCOUNT_STEP_LEVEL - 1);
    assert!(cx.find("mine").is_some());
    assert!(cx.find("mine-account").is_none(), "{:?}", cx.texts());
}
