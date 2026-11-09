use super::{history::opened, server::Server};
use grammers_tl_types as tl;
use view::methods::{ClockTicks, HostVisible, SocketConnect, SocketItem};

fn drop_socket(cx: &mut view::testing::TestAppContext) {
    cx.host()
        .stream::<SocketConnect>()
        .send(SocketItem::Closed {
            code: 1006,
            reason: "connection lost".into(),
        });
    cx.run_until_parked();
}

fn sight(cx: &mut view::testing::TestAppContext, visible: bool) {
    cx.host().stream::<HostVisible>().send(visible);
    cx.run_until_parked();
}

fn connects(cx: &view::testing::TestAppContext) -> usize {
    cx.host().requests::<SocketConnect>().len()
}

fn reads_bob(server: &mut Server) {
    let (_, request) = server.take::<tl::functions::messages::GetHistory>();
    assert_eq!(
        request.peer,
        tl::enums::InputPeer::User(tl::types::InputPeerUser {
            user_id: 8,
            access_hash: 88
        })
    );
}

#[test]
fn a_reconnect_reads_the_open_chat_without_waiting_for_the_difference() {
    let (mut cx, mut server) = opened();
    drop_socket(&mut cx);
    for _ in 0..5 {
        cx.host().stream::<ClockTicks>().send(());
        cx.run_until_parked();
    }
    server.opened(&mut cx);
    reads_bob(&mut server);
    assert!(cx.has_text("Hello from Bob"));
}

#[test]
fn coming_back_into_sight_reconnects_without_waiting_out_the_backoff() {
    let (mut cx, mut server) = opened();
    sight(&mut cx, false);
    drop_socket(&mut cx);
    let before = connects(&cx);
    sight(&mut cx, true);
    assert_eq!(connects(&cx), before + 1);
    server.opened(&mut cx);
    reads_bob(&mut server);
}

#[test]
fn only_a_return_from_out_of_sight_renews_a_live_socket() {
    let (mut cx, _server) = opened();
    let before = connects(&cx);
    sight(&mut cx, true);
    assert_eq!(connects(&cx), before);
    sight(&mut cx, false);
    sight(&mut cx, true);
    assert_eq!(connects(&cx), before + 1);
}
