use super::{
    chats::{listed, message, peer},
    history::opened,
    server::{self, Boxed, Server},
};
use grammers_tl_types as tl;

fn document(id: i64, mime: &str) -> tl::enums::Document {
    tl::enums::Document::Document(tl::types::Document {
        id,
        access_hash: id * 10,
        file_reference: vec![1],
        date: server::UNIX as i32,
        mime_type: mime.into(),
        size: 1000,
        thumbs: Some(vec![tl::enums::PhotoSize::Size(tl::types::PhotoSize {
            r#type: "m".into(),
            w: 128,
            h: 128,
            size: 100,
        })]),
        video_thumbs: None,
        dc_id: 2,
        attributes: vec![
            tl::enums::DocumentAttribute::ImageSize(tl::types::DocumentAttributeImageSize {
                w: 512,
                h: 512,
            }),
            tl::enums::DocumentAttribute::Sticker(tl::types::DocumentAttributeSticker {
                mask: false,
                alt: "😀".into(),
                stickerset: tl::enums::InputStickerSet::Empty,
                mask_coords: None,
            }),
        ],
    })
}

fn document_read(server: &mut Server) -> tl::types::InputDocumentFileLocation {
    while let Some((_, request)) = server.find::<tl::functions::upload::GetFile>() {
        if let tl::enums::InputFileLocation::InputDocumentFileLocation(location) = request.location
        {
            return location;
        }
    }
    panic!("no sticker read");
}

#[test]
fn a_sticker_message_shows_its_emoji_and_reads_its_picture_whole() {
    let (mut cx, mut server) = listed();
    cx.simulate_click("chat-u8");
    server.pump(&mut cx);
    let (id, _) = server.take::<tl::functions::messages::GetHistory>();
    let mut sticker = message(11, peer(8), peer(8), server::UNIX as i32, "");
    if let tl::enums::Message::Message(message) = &mut sticker {
        message.media = Some(tl::enums::MessageMedia::Document(
            tl::types::MessageMediaDocument {
                nopremium: false,
                spoiler: false,
                video: false,
                round: false,
                voice: false,
                alt_documents: None,
                video_cover: None,
                video_timestamp: None,
                ttl_seconds: None,
                document: Some(document(5, "image/webp")),
            },
        ));
    }
    let history = tl::types::messages::Messages {
        messages: vec![sticker],
        topics: vec![],
        chats: vec![],
        users: vec![],
    };
    server.reply(&mut cx, id, history.boxed());
    assert!(cx.has_text("😀"), "{:?}", cx.texts());
    server.pump(&mut cx);
    let location = document_read(&mut server);
    assert_eq!((location.id, location.thumb_size.as_str()), (5, ""));
}

#[test]
fn the_picker_shows_recent_stickers_reads_a_set_on_its_tab_and_sends_the_one_pressed() {
    let (mut cx, mut server) = opened();
    cx.simulate_click("stickers");
    server.pump(&mut cx);
    let (recent, _) = server.take::<tl::functions::messages::GetRecentStickers>();
    let (sets, _) = server.take::<tl::functions::messages::GetAllStickers>();
    assert!(
        cx.has_text(crate::words::READING_STICKERS),
        "{:?}",
        cx.texts()
    );
    let reply = tl::types::messages::RecentStickers {
        hash: 0,
        packs: vec![],
        stickers: vec![document(5, "application/x-tgsticker")],
        dates: vec![0],
    };
    server.reply(&mut cx, recent, reply.boxed());
    let reply = tl::types::messages::AllStickers {
        hash: 0,
        sets: vec![tl::enums::StickerSet::Set(tl::types::StickerSet {
            archived: false,
            official: false,
            masks: false,
            emojis: false,
            text_color: false,
            channel_emoji_status: false,
            creator: false,
            installed_date: None,
            id: 70,
            access_hash: 700,
            title: "Ducks".into(),
            short_name: "ducks".into(),
            thumbs: None,
            thumb_dc_id: None,
            thumb_version: None,
            thumb_document_id: None,
            count: 1,
            hash: 0,
        })],
    };
    server.reply(&mut cx, sets, reply.boxed());
    server.pump(&mut cx);
    let location = document_read(&mut server);
    assert_eq!((location.id, location.thumb_size.as_str()), (5, "m"));
    cx.simulate_click("sticker-tab-70");
    server.pump(&mut cx);
    let (set, request) = server.take::<tl::functions::messages::GetStickerSet>();
    assert_eq!(
        request.stickerset,
        tl::enums::InputStickerSet::Id(tl::types::InputStickerSetId {
            id: 70,
            access_hash: 700
        })
    );
    let reply = tl::types::messages::StickerSet {
        set: tl::enums::StickerSet::Set(tl::types::StickerSet {
            archived: false,
            official: false,
            masks: false,
            emojis: false,
            text_color: false,
            channel_emoji_status: false,
            creator: false,
            installed_date: None,
            id: 70,
            access_hash: 700,
            title: "Ducks".into(),
            short_name: "ducks".into(),
            thumbs: None,
            thumb_dc_id: None,
            thumb_version: None,
            thumb_document_id: None,
            count: 1,
            hash: 0,
        }),
        packs: vec![],
        keywords: vec![],
        documents: vec![document(6, "image/webp")],
    };
    server.reply(&mut cx, set, reply.boxed());
    cx.simulate_click("sticker-70-6");
    server.pump(&mut cx);
    let (_, request) = server.take::<tl::functions::messages::SendMedia>();
    let tl::enums::InputMedia::Document(media) = request.media else {
        panic!("a sticker sends as its document");
    };
    assert_eq!(
        media.id,
        tl::enums::InputDocument::Document(tl::types::InputDocument {
            id: 6,
            access_hash: 60,
            file_reference: vec![1],
        })
    );
    assert!(
        cx.find("sticker-70-6").is_none(),
        "the picker closes on send"
    );
}

#[test]
fn back_closes_the_picker_before_the_chat() {
    let (mut cx, mut server) = opened();
    cx.simulate_click("stickers");
    server.pump(&mut cx);
    assert!(cx.find("sticker-tabs").is_some());
    cx.simulate_back();
    assert!(cx.find("sticker-tabs").is_none());
    assert!(cx.has_text("Hello from Bob"), "{:?}", cx.texts());
}

#[test]
fn every_open_reads_the_lists_again_and_a_refused_read_keeps_what_is_held() {
    let (mut cx, mut server) = opened();
    cx.simulate_click("stickers");
    server.pump(&mut cx);
    let (recent, _) = server.take::<tl::functions::messages::GetRecentStickers>();
    let (sets, _) = server.take::<tl::functions::messages::GetAllStickers>();
    let reply = tl::types::messages::RecentStickers {
        hash: 0,
        packs: vec![],
        stickers: vec![document(5, "image/webp")],
        dates: vec![0],
    };
    server.reply(&mut cx, recent, reply.boxed());
    let reply = tl::types::messages::AllStickers {
        hash: 0,
        sets: vec![],
    };
    server.reply(&mut cx, sets, reply.boxed());
    assert!(cx.find("sticker-recent-5").is_some(), "{:?}", cx.texts());
    cx.simulate_dismiss("sticker-sheet");
    assert!(cx.find("sticker-recent-5").is_none());
    cx.simulate_click("stickers");
    server.pump(&mut cx);
    let (recent, _) = server.take::<tl::functions::messages::GetRecentStickers>();
    server.take::<tl::functions::messages::GetAllStickers>();
    assert!(
        cx.find("sticker-recent-5").is_some(),
        "the held list shows while it is read again"
    );
    let refused = tl::types::RpcError {
        error_code: 420,
        error_message: "FLOOD_WAIT_3".into(),
    };
    server.reply(&mut cx, recent, refused.boxed());
    assert!(cx.find("sticker-recent-5").is_some(), "{:?}", cx.texts());
}

fn sticker_set(id: i64) -> tl::types::StickerSet {
    tl::types::StickerSet {
        archived: false,
        official: false,
        masks: false,
        emojis: false,
        text_color: false,
        channel_emoji_status: false,
        creator: false,
        installed_date: None,
        id,
        access_hash: id * 10,
        title: "Ducks".into(),
        short_name: "ducks".into(),
        thumbs: None,
        thumb_dc_id: None,
        thumb_version: None,
        thumb_document_id: None,
        count: 1,
        hash: 0,
    }
}

#[test]
fn the_grid_fills_the_sheets_width_and_a_set_is_read_as_its_rows_come_into_the_list() {
    let (mut cx, mut server) = opened();
    cx.simulate_click("stickers");
    server.pump(&mut cx);
    let (recent, _) = server.take::<tl::functions::messages::GetRecentStickers>();
    let (sets, _) = server.take::<tl::functions::messages::GetAllStickers>();
    let reply = tl::types::messages::RecentStickers {
        hash: 0,
        packs: vec![],
        stickers: (1..=7).map(|id| document(id, "image/webp")).collect(),
        dates: vec![0; 7],
    };
    server.reply(&mut cx, recent, reply.boxed());
    let reply = tl::types::messages::AllStickers {
        hash: 0,
        sets: vec![tl::enums::StickerSet::Set(sticker_set(70))],
    };
    server.reply(&mut cx, sets, reply.boxed());
    cx.simulate_bounds("sticker-body", (0., 0.), (360., 320.));
    assert!(
        cx.find("sticker-row-recent-1").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.find("sticker-row-recent-2").is_none(),
        "five a row at 360 points"
    );
    cx.simulate_bounds("sticker-body", (0., 0.), (216., 320.));
    assert!(
        cx.find("sticker-row-recent-2").is_some(),
        "three a row at 216 points"
    );
    assert!(cx.find("sticker-heading-70").is_some());
    server.pump(&mut cx);
    let (_, request) = server.take::<tl::functions::messages::GetStickerSet>();
    assert_eq!(
        request.stickerset,
        tl::enums::InputStickerSet::Id(tl::types::InputStickerSetId {
            id: 70,
            access_hash: 700
        }),
        "the set's rows came into the list with no tab pressed"
    );
}
