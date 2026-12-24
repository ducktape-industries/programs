//! A custom emoji being added: what became of one sent is told, and lands on no other form.
use super::*;
use view::methods::{FilePick, FileRead, OpPut, Picked, Putting, Submitted};

fn a_picture() -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(4, 4)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

fn pick(cx: &mut TestAppContext, chat: &Entity<Conversation>, file: &'static str) {
    cx.host().handle::<FilePick>(move |_| {
        Ok(vec![Picked {
            file: 1,
            name: file.into(),
            size: 4,
        }])
    });
    cx.update(chat, |chat, _, cx| chat.add_emoji(None, cx));
    cx.run_until_parked();
}

#[test]
fn a_refusal_after_the_form_is_left_is_told_and_the_next_form_is_untouched() {
    let (mut cx, chat, _) = opened();
    let puts = cx.host().stream::<OpPut>();
    cx.host().handle::<FileRead>(|_| Ok(a_picture()));
    cx.host()
        .handle::<Submit<::conversations::Conversations>>(|_| {
            Ok(Submitted::Refused {
                frame: [3; 32],
                until: 9,
                refusal: Error::new("already_exists", "that name is taken"),
            })
        });
    pick(&mut cx, &chat, "party.png");
    cx.simulate_click("chat-emoji-save");
    cx.update(&chat, |chat, _, cx| {
        chat.back(cx);
        cx.notify();
    });
    pick(&mut cx, &chat, "wave.png");
    puts.send(Putting::Held(vec![[7; 32]]));
    cx.run_until_parked();
    chat.read(|chat| {
        let next = chat.adding.as_ref().expect("the next form stays open");
        assert_eq!(next.name.text(), "wave");
        assert!(!next.busy & next.problem.is_none());
        let told = chat.notice.to_lowercase();
        assert!(told.contains("that name is taken"), "{told}");
    });
}
