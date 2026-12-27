//! The network's custom emoji as the view draws them: chat's `Emojis`, each `:name:` drawn as its
//! picture at the height of the text around it, a name with none left as its text; and Add emoji,
//! a picked picture (an animated GIF staying one) shrunk to fit a small square, put, then added.
use std::collections::BTreeMap;
use std::io::Cursor;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageReader};
use view::TextField;
use view::methods::{BlobBody, FilePick, FileRead, FileRelease, NewBlob, Pick, PutBlobs, ReadFile};
use view::prelude::*;

use crate::composer::MentionChoice;
use crate::{Conversation, emoji, words};

const KIND: &str = "emoji";

pub(crate) const SIDE: u32 = 128;

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Custom {
    pictures: Rc<BTreeMap<String, String>>,
}

/// A piece of a line of text as a row of words and pictures draws it.
#[derive(Debug, PartialEq)]
pub(crate) enum Piece {
    /// a word and the space after it
    Text(String),
    /// a line break
    Break,
    /// a custom emoji's `:name:` and its picture's blob
    Emoji { shown: String, picture: String },
}

impl Custom {
    pub(crate) fn new(emojis: Vec<conversations_contract::Emoji>) -> Self {
        let pictures = emojis
            .into_iter()
            .map(|emoji| (emoji.name, view::pictures::blob_get_id(&emoji.image)))
            .collect();
        Self {
            pictures: Rc::new(pictures),
        }
    }

    pub(crate) fn picture(&self, emoji: &str) -> Option<&str> {
        let name = emoji.strip_prefix(':')?.strip_suffix(':')?;
        self.pictures.get(name).map(String::as_str)
    }

    pub(crate) fn offers(&self, emoji: &str) -> bool {
        let named = emoji.len() > 1 && emoji.starts_with(':') && emoji.ends_with(':');
        !named || self.picture(emoji).is_some()
    }

    pub(crate) fn frequent(&self, recent: &[String]) -> Vec<String> {
        let offered: Vec<String> = recent
            .iter()
            .filter(|emoji| self.offers(emoji))
            .cloned()
            .collect();
        emoji::frequent(&offered)
    }

    pub(crate) fn shown(&self) -> Vec<String> {
        self.pictures
            .keys()
            .map(|name| format!(":{name}:"))
            .collect()
    }

    pub(crate) fn choices(&self, typed: &str, tone: usize) -> Vec<MentionChoice> {
        let custom = self.pictures.iter().map(|(name, picture)| MentionChoice {
            token: format!(":{name}:"),
            label: name.clone(),
            hint: None,
            picture: Some(picture.clone()),
            offered: true,
            sigil: ':',
            typed: false,
            group: None,
            network: None,
            logo: None,
        });
        let unicode = emoji::coded(typed, tone)
            .into_iter()
            .map(|(glyph, code)| MentionChoice {
                token: glyph.to_owned(),
                label: code.to_owned(),
                hint: Some(format!(":{code}:")),
                picture: None,
                offered: true,
                sigil: ':',
                typed: true,
                group: None,
                network: None,
                logo: None,
            });
        custom.chain(unicode).collect()
    }

    pub(crate) fn found(&self, query: &str, tone: usize) -> Vec<String> {
        let query = query.trim().trim_matches(':').to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(u8, String)> = self
            .pictures
            .keys()
            .filter_map(|name| {
                emoji::rank([name.as_str()], &query).map(|rank| (rank, format!(":{name}:")))
            })
            .collect();
        found.extend(
            emoji::ranked(&query, tone)
                .into_iter()
                .map(|(rank, emoji)| (rank, emoji.to_owned())),
        );
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().map(|(_, emoji)| emoji).collect()
    }

    pub(crate) fn glyph(&self, emoji: &str, text: design::Type) -> AnyElement {
        match self.picture(emoji) {
            Some(blob) => picture(emoji, blob, height(text)).into_any_element(),
            None => div()
                .text_type(text)
                .child(emoji.to_owned())
                .into_any_element(),
        }
    }

    pub(crate) fn shows(&self, text: &str) -> bool {
        let may = !self.pictures.is_empty() && text.contains(':');
        may && self
            .pieces(text)
            .iter()
            .any(|piece| matches!(piece, Piece::Emoji { .. }))
    }

    pub(crate) fn pieces(&self, text: &str) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let mut word = String::new();
        let mut rest = text;
        while let Some(next) = rest.chars().next() {
            let drawn = (next == ':').then(|| self.leading(rest)).flatten();
            if let Some((shown, picture)) = drawn {
                flush(&mut pieces, &mut word);
                let emoji = Piece::Emoji {
                    shown: shown.to_owned(),
                    picture: picture.to_owned(),
                };
                pieces.push(emoji);
                rest = &rest[shown.len()..];
                continue;
            }
            rest = &rest[next.len_utf8()..];
            if next == '\n' {
                flush(&mut pieces, &mut word);
                pieces.push(Piece::Break);
                continue;
            }
            word.push(next);
            if next.is_whitespace() {
                flush(&mut pieces, &mut word);
            }
        }
        flush(&mut pieces, &mut word);
        pieces
    }

    pub(crate) fn drawn_in(
        &self,
        text: &str,
        height: view::Rems,
    ) -> Vec<(Range<usize>, view::Div)> {
        let mut at = 0;
        let mut drawn = Vec::new();
        for piece in self.pieces(text) {
            let from = at;
            match piece {
                Piece::Text(words) => at += words.len(),
                Piece::Break => at += '\n'.len_utf8(),
                Piece::Emoji { shown, picture } => {
                    at += shown.len();
                    let picture = self::picture(&shown, &picture, height);
                    drawn.push((from..at, div().flex().child(picture)));
                }
            }
        }
        drawn
    }

    fn leading<'t>(&self, text: &'t str) -> Option<(&'t str, &str)> {
        let end = text[1..].find(':')? + 2;
        let shown = &text[..end];
        Some((shown, self.picture(shown)?))
    }
}

fn flush(pieces: &mut Vec<Piece>, word: &mut String) {
    if !word.is_empty() {
        pieces.push(Piece::Text(std::mem::take(word)));
    }
}

pub(crate) fn is_name(name: &str) -> bool {
    let spelled = name
        .chars()
        .all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '-'));
    !name.is_empty() && spelled
}

pub(crate) use mention_view::{height, picture};

pub(crate) struct Adding {
    pub(crate) name: TextField,
    pub(crate) picture: Vec<u8>,
    pub(crate) preview: Arc<view::Image>,
    pub(crate) busy: bool,
    pub(crate) problem: Option<String>,
}

impl Adding {
    fn of(file: &str, bytes: &[u8]) -> Option<Self> {
        let picture = squared(bytes)?;
        let format = match image::guess_format(&picture) {
            Ok(image::ImageFormat::Gif) => view::ImageFormat::Gif,
            _ => view::ImageFormat::Png,
        };
        let preview = view::Image::from_bytes(format, picture.clone());
        Some(Self {
            name: TextField::new(named_after(file)),
            preview: Arc::new(preview),
            picture,
            busy: false,
            problem: None,
        })
    }
}

pub(crate) fn squared(bytes: &[u8]) -> Option<Vec<u8>> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let animation = match reader.format() {
        Some(image::ImageFormat::Gif) => animated(bytes),
        _ => None,
    };
    if let Some(gif) = animation {
        return Some(gif);
    }
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(orientation);
    let fits = picture.width().max(picture.height()) <= SIDE;
    let small = match fits {
        true => picture,
        false => picture.thumbnail(SIDE, SIDE),
    };
    let mut png = Vec::new();
    small
        .into_rgba8()
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    Some(png)
}

fn animated(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = GifDecoder::new(Cursor::new(bytes)).ok()?;
    decoder.set_limits(image::Limits::default()).ok()?;
    let (width, height) = decoder.dimensions();
    let frames = decoder.into_frames();
    if width.max(height) <= SIDE {
        let is_animated = frames.take(2).filter(Result::is_ok).count() == 2;
        return is_animated.then(|| bytes.to_vec());
    }
    let frames: Vec<image::Frame> = frames
        .map(|frame| frame.map(shrunk))
        .collect::<Result<_, _>>()
        .ok()?;
    match frames.len() {
        0 | 1 => None,
        _ => encoded_gif(frames),
    }
}

fn shrunk(frame: image::Frame) -> image::Frame {
    let delay = frame.delay();
    let picture = DynamicImage::ImageRgba8(frame.into_buffer())
        .thumbnail(SIDE, SIDE)
        .into_rgba8();
    image::Frame::from_parts(picture, 0, 0, delay)
}

fn encoded_gif(frames: Vec<image::Frame>) -> Option<Vec<u8>> {
    let (width, height) = frames.first()?.buffer().dimensions();
    let (width, height) = (u16::try_from(width).ok()?, u16::try_from(height).ok()?);
    let mut encoder = gif::Encoder::new(Vec::new(), width, height, &[]).ok()?;
    encoder.set_repeat(gif::Repeat::Infinite).ok()?;
    for frame in frames {
        let (numerator, denominator) = frame.delay().numer_denom_ms();
        let centiseconds = (f64::from(numerator) / f64::from(denominator) / 10.).round();
        let mut pixels = frame.into_buffer().into_raw();
        let mut written = gif::Frame::from_rgba_speed(width, height, &mut pixels, 10);
        written.delay = centiseconds as u16;
        written.dispose = gif::DisposalMethod::Background;
        encoder.write_frame(&written).ok()?;
    }
    encoder.into_inner().ok()
}

fn named_after(file: &str) -> String {
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    stem.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'a'..='z' | '0'..='9' | '_' | '-' => Some(c),
            ' ' | '.' => Some('_'),
            _ => None,
        })
        .collect()
}

impl Conversation {
    pub(crate) fn reactable(&self) -> Option<Custom> {
        let sealed = self.room.as_ref().is_some_and(|room| self.sealed(&room.id));
        (!sealed).then(|| self.custom.clone())
    }

    pub(crate) fn frequent_reactions(&self) -> Vec<String> {
        self.reactable()
            .unwrap_or_default()
            .frequent(&self.recent_emoji)
    }

    pub(crate) fn follow_emojis(&mut self, cx: &mut Context<Self>) {
        let read = cx.keep(
            |_, reading| crate::queries::emojis(reading.host()),
            |chat, read, cx| match read.map(Custom::new) {
                Ok(custom) if chat.custom != custom => {
                    chat.custom = custom;
                    cx.notify();
                }
                Ok(_) => {}
                Err(refusal) => cx.log_refused("the custom emoji", &refusal),
            },
        );
        self.custom_followed = Some(read);
    }

    pub(crate) fn pick_reaction(
        &mut self,
        seq: u64,
        emoji: String,
        touch: bool,
        cx: &mut Context<Self>,
    ) {
        let reacted = self.menu.as_ref().is_some_and(|menu| {
            self.messages(menu.pane)
                .iter()
                .any(|message| message.seq == seq && message.reacted(&emoji))
        });
        let again = touch && reacted;
        match again {
            true => self.close_menu(),
            false => self.react(seq, emoji, true, cx),
        }
    }

    pub(crate) fn pick_tone(&mut self, tone: usize, cx: &mut Context<Self>) {
        self.skin_tone = tone;
        self.save_tone(cx);
        cx.notify();
    }

    pub(crate) fn add_emoji(&mut self, named: Option<String>, cx: &mut Context<Self>) {
        let host = cx.host();
        let picked = host.ask::<FilePick>(Pick { multiple: false });
        let read = async move {
            let Some(file) = picked.await?.into_iter().next() else {
                return Ok(None);
            };
            let ask = ReadFile {
                file: file.file,
                offset: 0,
                len: file.size,
            };
            let bytes = host.ask::<FileRead>(ask).await;
            host.notify::<FileRelease>(vec![file.file]);
            bytes.map(|bytes| Some((file.name, bytes)))
        };
        cx.land(read, move |chat, read, cx| {
            match read {
                Ok(None) => {}
                Ok(Some((file, bytes))) => match Adding::of(&file, &bytes) {
                    Some(mut adding) => {
                        if let Some(name) = &named {
                            adding.name = TextField::new(name.clone());
                        }
                        chat.close_menu();
                        chat.adding = Some(adding);
                    }
                    None => chat.notice = words::NOT_A_PICTURE.to_owned(),
                },
                Err(refusal) => chat.notice = design::sentence(&refusal),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn submit_emoji(&mut self, cx: &mut Context<Self>) {
        let Some(adding) = self.adding.as_mut().filter(|adding| !adding.busy) else {
            return;
        };
        adding.busy = true;
        adding.problem = None;
        let name = adding.name.text().trim().to_owned();
        let sent = adding.preview.clone();
        let host = cx.host();
        let put = host.put(PutBlobs {
            blobs: vec![NewBlob {
                kind: KIND.into(),
                body: BlobBody::Bytes(adding.picture.clone()),
            }],
        });
        let add = async move {
            let held = put.await?;
            let Some(digest) = held.first().copied() else {
                return Err(view::host::malformed(
                    says!(
                        "the host held no blob for the picture",
                        "이 기기에 이미지 데이터가 없습니다"
                    )
                    .into(),
                ));
            };
            let op = conversations_contract::Op::AddEmoji {
                name,
                image: chat_contract::BlobId::Sha256(digest),
            };
            host.ask::<Submit<::conversations_contract::Contract>>(op)
                .await
        };
        cx.land(add, move |chat, result, cx| {
            let is_this = |adding: &Adding| Arc::ptr_eq(&adding.preview, &sent);
            let is_open = chat.adding.as_ref().is_some_and(is_this);
            match design::failure(&result) {
                None if is_open => chat.adding = None,
                None => {}
                Some(said) => match chat.adding.as_mut().filter(|_| is_open) {
                    Some(adding) => {
                        adding.busy = false;
                        adding.problem = Some(said);
                    }
                    None => chat.notice = said,
                },
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn cancel_emoji(&mut self) {
        let busy = self.adding.as_ref().is_some_and(|adding| adding.busy);
        if !busy {
            self.adding = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GenericImageView;

    fn party() -> Custom {
        Custom::new(vec![conversations::Emoji {
            name: "partyduck".into(),
            image: chat::BlobId::Sha256([1; 32]),
            added_by: chat::Principal::Account(1),
            added_at: 0,
        }])
    }

    #[test]
    fn a_known_name_is_its_picture_and_every_other_colon_stays_text() {
        let custom = party();
        let shown: Vec<String> = custom
            .pieces("hi :partyduck: at 12:30 :nope:\nbye")
            .into_iter()
            .map(|piece| match piece {
                Piece::Text(text) => text,
                Piece::Break => "⏎".into(),
                Piece::Emoji { shown, .. } => format!("[{shown}]"),
            })
            .collect();
        assert_eq!(
            shown,
            [
                "hi ",
                "[:partyduck:]",
                " ",
                "at ",
                "12:30 ",
                ":nope:",
                "⏎",
                "bye"
            ]
        );
        let said = "hi :partyduck: at 12:30\n:partyduck:";
        let drawn = custom.drawn_in(said, view::Rems(1.));
        let over: Vec<_> = (drawn.into_iter())
            .map(|(range, _)| (range.start, &said[range]))
            .collect();
        assert_eq!(over, [(3, ":partyduck:"), (24, ":partyduck:")]);
        assert!(custom.shows("x:partyduck:y"));
        assert!(!custom.shows("a :nope: b"));
        assert!(!Custom::default().shows(":partyduck:"));
        let blob = format!("sha256:{}", "01".repeat(32));
        assert_eq!(custom.picture(":partyduck:"), Some(blob.as_str()));
        assert_eq!(custom.picture("partyduck"), None);
    }

    #[test]
    fn search_offers_custom_names_first_then_unicode() {
        let custom = party();
        assert_eq!(custom.found(":partyd", 0), [":partyduck:"]);
        assert_eq!(custom.found("party", 0)[0], ":partyduck:", "custom first");
        assert!(custom.found("party", 0).contains(&"🎉".to_owned()));
        assert!(custom.found(":", 0).is_empty());
        assert!(
            custom
                .found("thumb", 0)
                .starts_with(&["👍".to_owned(), "👎".to_owned()])
        );
        assert_eq!(custom.found("thumbs up", 3), ["👍🏽"], "in the reader's tone");
        let choices = custom.choices("", 0);
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].token, ":partyduck:");
        assert_eq!(choices[0].shown(), ":partyduck:");
        assert_eq!(choices[0].sigil, ':');
    }

    fn named(names: &[&str]) -> Custom {
        Custom::new(
            names
                .iter()
                .map(|name| conversations::Emoji {
                    name: (*name).into(),
                    image: chat::BlobId::Sha256([1; 32]),
                    added_by: chat::Principal::Account(1),
                    added_at: 0,
                })
                .collect(),
        )
    }

    #[test]
    fn a_name_held_anywhere_is_found_after_the_ones_it_starts() {
        let custom = named(&["asdfasdparrot", "parrot", "spare"]);
        let found = custom.found("par", 0);
        assert_eq!(found[0], ":parrot:");
        let at = |emoji: &str| found.iter().position(|found| found == emoji).expect(emoji);
        assert!(
            at("🦜") < at(":asdfasdparrot:"),
            "a starting name ranks first"
        );
        assert!(at(":asdfasdparrot:") < at(":spare:"));
        let choices = custom.choices("par", 0);
        let offered: Vec<String> = crate::composer::matching_choices(&choices, ':', "par")
            .iter()
            .map(|choice| choice.shown())
            .collect();
        assert_eq!(offered[0], ":parrot:");
        assert!(offered.contains(&":asdfasdparrot:".to_owned()));
        assert!(offered.contains(&"🦜".to_owned()));
        let plus = custom.choices("+1", 0);
        let thumbs = crate::composer::matching_choices(&plus, ':', "+1");
        assert_eq!(thumbs[0].shown(), "👍");
        assert_eq!(thumbs[0].hint.as_deref(), Some(":+1:"));
    }

    #[test]
    fn a_set_offers_only_the_custom_names_it_holds() {
        let recent = [
            ":partyduck:".to_owned(),
            "🦆".to_owned(),
            ":gone:".to_owned(),
        ];
        let offered = party().frequent(&recent);
        assert_eq!(offered[..2], [":partyduck:", "🦆"]);
        assert!(!offered.contains(&":gone:".to_owned()));
        let none = Custom::default();
        assert_eq!(none.frequent(&recent)[0], "🦆");
        assert!(!none.frequent(&recent).contains(&":partyduck:".to_owned()));
        assert!(none.offers(":"));
        assert!(
            none.found("party", 0)
                .iter()
                .all(|emoji| !emoji.starts_with(':'))
        );
    }

    #[test]
    fn a_picture_shrinks_to_fit_the_square_and_a_small_one_keeps_its_size() {
        let encode = |width, height| {
            let mut bytes = Vec::new();
            DynamicImage::new_rgba8(width, height)
                .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
                .unwrap();
            bytes
        };
        let size = |png: Vec<u8>| image::load_from_memory(&png).unwrap().dimensions();
        assert_eq!(size(squared(&encode(512, 256)).unwrap()), (128, 64));
        assert_eq!(size(squared(&encode(40, 30)).unwrap()), (40, 30));
        assert!(squared(b"not a picture").is_none());
    }

    fn gif(width: u16, height: u16, colours: &[[u8; 4]]) -> Vec<u8> {
        let mut encoder = gif::Encoder::new(Vec::new(), width, height, &[]).unwrap();
        for colour in colours {
            let mut pixels =
                image::RgbaImage::from_pixel(width.into(), height.into(), image::Rgba(*colour))
                    .into_raw();
            let mut frame = gif::Frame::from_rgba_speed(width, height, &mut pixels, 10);
            frame.delay = 7;
            frame.dispose = gif::DisposalMethod::Background;
            encoder.write_frame(&frame).unwrap();
        }
        encoder.into_inner().unwrap()
    }

    #[test]
    fn an_animated_gif_stays_animated_and_a_large_one_shrinks_every_frame() {
        let (red, clear, green) = ([200, 0, 0, 255], [0, 0, 0, 0], [0, 200, 0, 255]);
        let small = gif(40, 30, &[red, green]);
        assert_eq!(squared(&small).unwrap(), small);
        let shrunk = squared(&gif(512, 256, &[red, clear, green])).unwrap();
        let decoder = GifDecoder::new(Cursor::new(&shrunk)).unwrap();
        assert_eq!(decoder.dimensions(), (128, 64));
        let frames = decoder.into_frames().collect_frames().unwrap();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].buffer().get_pixel(0, 0)[3], 255);
        assert_eq!(frames[1].buffer().get_pixel(0, 0)[3], 0);
        assert_eq!(frames[2].delay(), image::Delay::from_numer_denom_ms(70, 1));
        let mut huge = gif::Encoder::new(Vec::new(), u16::MAX, u16::MAX, &[]).unwrap();
        for colour in [red, green] {
            let mut pixel = colour.to_vec();
            huge.write_frame(&gif::Frame::from_rgba_speed(1, 1, &mut pixel, 10))
                .unwrap();
        }
        assert!(animated(&huge.into_inner().unwrap()).is_none());
        let still = squared(&gif(40, 30, &[red])).unwrap();
        assert_eq!(
            image::guess_format(&still).unwrap(),
            image::ImageFormat::Png
        );
    }

    #[test]
    fn a_file_offers_its_stem_as_the_name() {
        assert_eq!(named_after("Party Duck.final.PNG"), "party_duck_final");
        assert_eq!(named_after("ünï.gif"), "n");
        assert_eq!(named_after("duck"), "duck");
    }
}
