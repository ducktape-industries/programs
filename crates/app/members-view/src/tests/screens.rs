//! The members view's screens for the design canvas: the roster, one member, and the roster
//! loading, empty and refused, on a desktop and a phone.
use super::*;
use view::testing::{Screen, export_screens};

fn opened(answers: impl FnOnce(&mut TestAppContext)) -> TestAppContext {
    let mut cx = TestAppContext::new();
    answers(&mut cx);
    cx.host().runs(&[]);
    cx.open::<Members>();
    cx.run_until_parked();
    cx
}

fn described() -> TestAppContext {
    let (cx, _) = ready();
    cx.host().handle::<ProgramDescribe>(|_| {
        Ok(Some(view::methods::Description {
            title: "Post in #general".into(),
            fields: Vec::new(),
        }))
    });
    cx
}

fn open(state: &str) -> TestAppContext {
    match state {
        "roster" => described(),
        "member" => {
            let mut cx = described();
            cx.host()
                .stream::<view::methods::HostRoute>()
                .send("7".into());
            cx.run_until_parked();
            cx
        }
        "loading" => opened(|cx| cx.host().never::<Query<Identity>>()),
        "empty" => opened(|cx| {
            cx.host()
                .handle::<Query<Identity>>(|_| Ok(identity::Reply::Accounts(page(vec![]))));
            cx.host()
                .handle::<Query<Valset>>(|_| Ok(valset::Reply::Memberships(page(vec![]))));
        }),
        "refused" => opened(|cx| {
            cx.host()
                .refuse::<Query<Identity>>("unavailable", "identity is not running here")
        }),
        other => panic!("no screen {other}"),
    }
}

const fn screen(name: &'static str, state: &'static str, touch: bool) -> Screen {
    let (width, height) = if touch { (390, 844) } else { (1100, 680) };
    Screen {
        name,
        state,
        width,
        height,
        touch,
    }
}

const SCREENS: [Screen; 7] = [
    screen("desktop-roster", "roster", false),
    screen("desktop-member", "member", false),
    screen("desktop-loading", "loading", false),
    screen("desktop-empty", "empty", false),
    screen("desktop-refused", "refused", false),
    screen("phone-roster", "roster", true),
    screen("phone-member", "member", true),
];

#[test]
fn export_members_screens() {
    export_screens(
        "MEMBERS_SCREEN_EXPORT",
        "members-screens",
        &SCREENS,
        open,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}
