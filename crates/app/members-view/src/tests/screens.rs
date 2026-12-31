//! The members view's screens for the design canvas: the roster, one member, the roster loading,
//! empty and refused, and a phone invite to the foot of the page.
use super::*;
use view::testing::{Screen, export_screens};

fn opened(answers: impl FnOnce(&mut TestAppContext)) -> TestAppContext {
    let mut cx = TestAppContext::new();
    answers(&mut cx);
    cx.host().fills(rooms_trait::NAME, None);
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
        "invite" => {
            let mut cx = own::opened("invites", true, |cx| {
                drop(invites::made_by_maya(cx, invites::LINK))
            });
            own::tap(&mut cx, "invites/device/button");
            cx
        }
        "loading" => opened(|cx| cx.host().never::<Query<Identity>>()),
        "empty" => opened(|cx| {
            cx.host().handle::<Query<Identity>>(knows(vec![]));
            cx.host().handle::<Query<Validators>>(seats(None));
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

const SCREENS: [Screen; 8] = [
    screen("desktop-roster", "roster", false),
    screen("desktop-member", "member", false),
    screen("desktop-loading", "loading", false),
    screen("desktop-empty", "empty", false),
    screen("desktop-refused", "refused", false),
    screen("phone-roster", "roster", true),
    screen("phone-member", "member", true),
    Screen {
        height: 2400,
        ..screen("phone-invite", "invite", true)
    },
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
