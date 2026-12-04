//! The desktop tools: a screenshot sealed to the nodes model answers calls on, bound to the call's
//! program, agent and node, put as a blob in a bundle of its own whose custody the call releases on
//! every end of it, and the mouse and keyboard.
use abi::role::halo::{
    BLOBS_PUT, BlobsAsk, BlobsPut, Button as Pressed, INPUT, InputAsk, Key, LAND, Pixel, QUERY,
    QueryAsk, SCREEN, ScreenAsk, Seen, Shot,
};
use blob::contract::{Op as Blobs, Released};
use contract::{Button, SCREENSHOT, Screenshot, Tool};
use program::{Ctx, Error};

use crate::answer::{Refused, Whole};
use crate::hosted;

const KIND: &str = "screenshot";

pub(crate) struct Shown {
    pub(crate) whole: Whole,
    pub(crate) bundle: u64,
}

pub(crate) async fn screenshot(
    ctx: &Ctx,
    longest: Option<u32>,
    bound: Vec<u8>,
) -> Result<Shown, Refused> {
    let to = answerers(ctx).await?;
    let asked = abi::encode(&ScreenAsk {
        longest,
        to,
        opener: model::PROGRAM.to_owned(),
        bound,
    });
    let shot: Shot = hosted::awaited(ctx, SCREEN, asked, "screen answer").await?;
    let len = shot.sealed.len() as u64;
    let ask = BlobsAsk {
        blobs: vec![(KIND.to_owned(), shot.sealed)],
    };
    let put: BlobsPut = hosted::awaited(ctx, BLOBS_PUT, abi::encode(&ask), "blobs answer").await?;
    let Some(bundle) = put.bundle else {
        return Err(Refused::new(
            500,
            "the node put the screenshot in no bundle",
        ));
    };
    let whole = match <[abi::BlobId; 1]>::try_from(put.blobs) {
        Ok([blob]) => {
            let shown = Screenshot {
                blob,
                len,
                width: shot.width,
                height: shot.height,
                display: shot.display,
            };
            Whole::bytes(SCREENSHOT, abi::encode(&shown))
        }
        Err(_) => Whole::refused(&Refused::new(
            500,
            "the node put the screenshot as other than one blob",
        )),
    };
    Ok(Shown { whole, bundle })
}

pub(crate) async fn input(ctx: &Ctx, tool: Tool) -> Result<Whole, Refused> {
    let ask = asked(tool)?;
    let (): () = hosted::awaited(ctx, INPUT, abi::encode(&ask), "input answer").await?;
    Ok(Whole::text("done".to_owned()))
}

fn pressed(button: Option<Button>) -> Pressed {
    match button {
        None | Some(Button::Left) => Pressed::Left,
        Some(Button::Right) => Pressed::Right,
        Some(Button::Middle) => Pressed::Middle,
    }
}

pub(crate) fn asked(tool: Tool) -> Result<InputAsk, Refused> {
    let seen = |width, height| Seen { width, height };
    let at = |(x, y): (u32, u32)| Pixel { x, y };
    Ok(match tool {
        Tool::Move {
            x,
            y,
            width,
            height,
        } => InputAsk::Move {
            at: at((x, y)),
            seen: seen(width, height),
        },
        Tool::Click {
            x,
            y,
            width,
            height,
            button,
            count,
        } => InputAsk::Click {
            at: at((x, y)),
            seen: seen(width, height),
            button: pressed(button),
            count: count.unwrap_or(1),
        },
        Tool::Drag {
            from,
            to,
            width,
            height,
            button,
        } => InputAsk::Drag {
            from: at(from),
            to: at(to),
            seen: seen(width, height),
            button: pressed(button),
        },
        Tool::Scroll {
            x,
            y,
            width,
            height,
            dx,
            dy,
        } => InputAsk::Scroll {
            at: at((x, y)),
            seen: seen(width, height),
            dx,
            dy,
        },
        Tool::Type { text } => InputAsk::Type { text },
        Tool::Key { keys } => InputAsk::Key {
            keys: keys
                .iter()
                .map(|name| key(name))
                .collect::<Result<_, _>>()?,
        },
        _ => return Err(Refused::new(400, "that tool drives no input")),
    })
}

fn key(name: &str) -> Result<Key, Refused> {
    let named = match name {
        "enter" => Some(Key::Enter),
        "tab" => Some(Key::Tab),
        "escape" => Some(Key::Escape),
        "backspace" => Some(Key::Backspace),
        "delete" => Some(Key::Delete),
        "space" => Some(Key::Space),
        "up" => Some(Key::Up),
        "down" => Some(Key::Down),
        "left" => Some(Key::Left),
        "right" => Some(Key::Right),
        "home" => Some(Key::Home),
        "end" => Some(Key::End),
        "pageup" => Some(Key::PageUp),
        "pagedown" => Some(Key::PageDown),
        "shift" => Some(Key::Shift),
        "ctrl" => Some(Key::Control),
        "alt" => Some(Key::Alt),
        "meta" => Some(Key::Meta),
        other => function(other).or_else(|| character(other)),
    };
    named.ok_or_else(|| {
        Refused::new(
            400,
            format!(
                "{name:?} is not a key: name one character, f1 to f24, or enter, tab, escape, backspace, delete, space, up, down, left, right, home, end, pageup, pagedown, shift, ctrl, alt or meta"
            ),
        )
    })
}

fn function(name: &str) -> Option<Key> {
    let n: u8 = name.strip_prefix('f')?.parse().ok()?;
    (1..=24).contains(&n).then_some(Key::Function(n))
}

fn character(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    let first = chars.next()?;
    chars.next().is_none().then(|| Key::Char(first.to_string()))
}

async fn answerers(ctx: &Ctx) -> Result<Vec<[u8; 32]>, Refused> {
    let mut nodes = std::collections::BTreeSet::new();
    let mut after = None;
    loop {
        let page = model::PageRequest { after, limit: None };
        let asked = QueryAsk {
            program: model::PROGRAM.to_owned(),
            query: abi::encode(&model::Query::Answerers { page }),
        };
        let answer = hosted::awaited(ctx, QUERY, abi::encode(&asked), "model answer").await?;
        let model::Reply::Answerers(found) = answer else {
            return Err(Refused::new(
                500,
                "model answered Answerers with another reply",
            ));
        };
        nodes.extend((found.items.into_iter()).filter_map(|node| <[u8; 32]>::try_from(node).ok()));
        match found.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    match nodes.is_empty() {
        true => Err(Refused::new(
            503,
            "no node answers model calls now, so a screenshot has no one to be sealed to",
        )),
        false => Ok(nodes.into_iter().collect()),
    }
}

pub(crate) async fn let_go(ctx: &Ctx, bundle: u64) -> Result<(), Error> {
    released(ctx, bundle, bundle + 1).await
}

pub(crate) async fn let_go_every(ctx: &Ctx) -> Result<(), Error> {
    released(ctx, 0, u64::MAX).await
}

async fn released(ctx: &Ctx, from: u64, to: u64) -> Result<(), Error> {
    let blobs = blobs_program(ctx).await?;
    let mut from = Some(from);
    while let Some(at) = from {
        let release = Blobs::Release {
            from: at,
            to,
            kind: KIND.to_owned(),
        };
        let asked = (blobs.clone(), abi::encode(&release));
        let answer = ctx.call_raw(LAND, abi::encode(&asked)).await?;
        let released: Released = abi::decode(&answer).map_err(program::kernel::error_from)?;
        from = released.next;
    }
    Ok(())
}

async fn blobs_program(ctx: &Ctx) -> Result<String, Error> {
    let roles = QueryAsk {
        program: programs_contract::PROGRAM.to_owned(),
        query: abi::encode(&programs_contract::Query::Roles),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&roles)).await?;
    let programs_contract::Reply::Roles(roles) =
        abi::decode(&answer).map_err(program::kernel::error_from)?
    else {
        return Err(program::invalid(
            "programs answered Roles with another reply",
        ));
    };
    let blobs = roles
        .bound(abi::role::BLOBS)
        .map_err(program::kernel::error_from)?;
    Ok(blobs.to_owned())
}
