//! The talk about a canvas, about one thing drawn on it and about an area of it: everyone reads it and
//! posts there, and whoever last had something drawn on the canvas hears what is said, or before that the
//! agent that made it.
use ::program::{AccountNumber, Error, QueryCtx};
use canvas_files::EXTENSION;
use files_trait::{item, recorded, stood, way_up};
use identity_role::{Nature, known};
use ownership_role::{Of, Party};
use resource_trait::{
    Access, Address as Place, Described, Hearing, Label, Level, Part, Posting, Readers, Resource,
    Resources, What,
};

use crate::program::edits;
use crate::{At, CANVAS, Canvas, Spot, canvas_at, from_talk, talk_id};

/// What an agent is told before the first message that reaches it from a canvas.
const RULES: &str = "People talk here about a canvas, whose path is the id of this place, or about one spot on it. In the canvas and anchor ids, read %2F as a slash and then %25 as a percent sign before using look or draw. An anchor of the kind node is the id of what they point at. One of the kind area is the id of a frame, then a colon and x, y, width and height in it: what they mean lies there. When they ask for a change, read that spot with this program's look, change it and nothing else with draw while they watch, and say in a sentence what changed. They have the canvas in front of them, so send neither its link nor a picture. Where you can't tell what they mean, ask that alone.";

fn stands(ctx: &QueryCtx, kind: &str, id: &str) -> Result<bool, Error> {
    let is_canvas = kind == CANVAS && id.ends_with(&format!(".{EXTENSION}"));
    Ok(is_canvas && stood(ctx, id, None)?.entry.is_some())
}

/// The agent that made a canvas. A person or a program that put one there is not who to ask for a change
/// of it.
fn agent_that_made(ctx: &QueryCtx, canvas: &str) -> Result<Option<AccountNumber>, Error> {
    let Some(maker) = recorded(ctx, canvas)?.maker else {
        return Ok(None);
    };
    let is_agent = known(ctx, maker)?.is_some_and(|maker| {
        !maker.revoked() && matches!(maker.nature(), Some(Nature::Agent { .. }))
    });
    Ok(is_agent.then_some(maker))
}

/// Who answers for a canvas: whoever drew on it last, else the agent that made it, else whoever its
/// nearest folder is kept to.
fn answers_for(ctx: &QueryCtx, canvas: &str) -> Result<Option<AccountNumber>, Error> {
    let newest = edits(ctx, canvas, &store::PageRequest::first(1))?;
    if let Some(edit) = newest.items.first() {
        return Ok(Some(edit.by));
    }
    if let Some(agent) = agent_that_made(ctx, canvas)? {
        return Ok(Some(agent));
    }
    let program = files_trait::seated(ctx).unwrap_or_default();
    for path in way_up(canvas) {
        let of = Of::Item {
            program: program.clone(),
            key: item(path),
        };
        if let Some(owned) = ownership_role::rule(ctx, of)? {
            return Ok(match owned.owner {
                Party::Account(owner) => Some(owner),
                _ => None,
            });
        }
    }
    Ok(None)
}

/// The rest of a link of this program's that opens a canvas, or a spot of it.
fn path(canvas: &str, part: &[Part]) -> Option<Vec<String>> {
    let names = canvas.trim_start_matches('/').split('/');
    match part {
        [] => Some(names.map(str::to_owned).collect()),
        [part] => {
            let spot = Spot::of_part(&part.kind, &part.id)?;
            let id = spot.id();
            let path = std::iter::once(spot.kind())
                .chain(names)
                .chain(id.split('/'));
            Some(path.map(str::to_owned).collect())
        }
        _ => None,
    }
}

fn title(canvas: &str) -> String {
    let name = canvas.rsplit('/').next().unwrap_or(canvas);
    let name = name.strip_suffix(&format!(".{EXTENSION}")).unwrap_or(name);
    name.to_owned()
}

/// The canvas and the spot that the rest of a link names.
fn named(tail: &[String]) -> Option<(String, Vec<Part>)> {
    let (canvas, at) = canvas_at(&tail.join("/"))?;
    let part = match at {
        Some(At::Talk(spot)) => Some(Part::new(spot.kind(), &talk_id(&spot.id()))),
        _ => None,
    };
    Some((talk_id(&canvas), part.into_iter().collect()))
}

impl Resources for Canvas {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        let Some(canvas) = from_talk(id) else {
            return Ok(None);
        };
        if !stands(ctx, kind, &canvas)? {
            return Ok(None);
        }
        Ok(Some(Access {
            readers: Readers::Anyone,
            posting: Posting::Anyone,
            hearing: Some(Hearing {
                owner: answers_for(ctx, &canvas)?,
                level: Level::All,
            }),
            apart: false,
            threads: false,
            tells_around: true,
            rules: Some(RULES.to_owned()),
        }))
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        let program = ctx.env().program.clone();
        let of = |id: &str| Resource::new(program.as_str(), CANVAS, id);
        Ok(match what {
            What::Object { kind, id, part } => {
                let Some(canvas) = from_talk(&id) else {
                    return Ok(None);
                };
                let Some(path) = path(&canvas, &part) else {
                    return Ok(None);
                };
                stands(ctx, &kind, &canvas)?.then(|| Described {
                    label: Some(Label {
                        title: title(&canvas),
                        path,
                    }),
                    at: Place::at(of(&id), part),
                    seq: None,
                })
            }
            What::Link { tail } => named(&tail).map(|(canvas, part)| Described {
                at: Place::at(of(&canvas), part),
                seq: None,
                label: None,
            }),
            What::Item { .. } => None,
        })
    }
}
