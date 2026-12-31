//! What on a canvas people talk about: something drawn there, or an area somebody drew round. A
//! conversation names it by its kind and id, and its link gives that kind before the canvas's path and the id after it.

use canvas_files::EXTENSION;

/// The kind of a canvas's conversation, whose id is the canvas's path.
pub const CANVAS: &str = "canvas";
pub const NODE: &str = "node";
pub const AREA: &str = "area";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Node(String),
    /// It counts from its frame's upper left corner and goes where the frame goes.
    Area {
        frame: String,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
}

impl Spot {
    pub fn read(kind: &str, id: &str) -> Option<Spot> {
        match kind {
            NODE if !id.is_empty() => Some(Spot::Node(id.to_owned())),
            AREA => {
                let (frame, at) = id.rsplit_once(':')?;
                let mut at = at.split(',');
                let area = Spot::Area {
                    frame: frame.to_owned(),
                    x: at.next()?.parse().ok()?,
                    y: at.next()?.parse().ok()?,
                    width: at.next()?.parse().ok()?,
                    height: at.next()?.parse().ok()?,
                };
                let complete = !frame.is_empty() && at.next().is_none();
                complete.then_some(area)
            }
            _ => None,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Spot::Node(_) => NODE,
            Spot::Area { .. } => AREA,
        }
    }

    pub fn id(&self) -> String {
        match self {
            Spot::Node(id) => id.clone(),
            Spot::Area {
                frame,
                x,
                y,
                width,
                height,
            } => format!("{frame}:{x},{y},{width},{height}"),
        }
    }
}

fn file_and_frame(route: &str) -> (&str, Option<String>) {
    let file_end = format!(".{EXTENSION}/");
    match route.find(&file_end) {
        Some(at) => {
            let (path, part) = route.split_at(at + file_end.len() - 1);
            let frame = part.trim_start_matches('/');
            (
                path,
                Some(frame.to_owned()).filter(|frame| !frame.is_empty()),
            )
        }
        None => (route, None),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum At {
    Frame(String),
    Talk(Spot),
}

/// The path in a canvas link has no leading slash. A link to a comment names its kind first, so a
/// frame's own link opens just the frame, not the comments at it.
pub fn canvas_at(route: &str) -> Option<(String, Option<At>)> {
    let route = route.trim().trim_start_matches('/');
    let (kind, route) = match route.split_once('/') {
        Some((kind @ (NODE | AREA), rest)) => (Some(kind), rest),
        _ => (None, route),
    };
    let (path, id) = file_and_frame(route);
    let at = match kind {
        Some(kind) => Some(At::Talk(Spot::read(kind, id.as_deref()?)?)),
        None => id.map(At::Frame),
    };
    let is_canvas = path.ends_with(&format!(".{EXTENSION}"));
    is_canvas.then(|| (format!("/{path}"), at))
}

/// A conversation link puts the whole path in one segment, and a part's id cannot hold a slash or
/// the separator of parts. Escape these in the address alone. Canvas links and draw use the real ids.
pub fn talk_id(id: &str) -> String {
    id.replace('%', "%25")
        .replace('/', "%2F")
        .replace('\u{1f}', "%1F")
        .replace('\0', "%00")
}

pub fn from_talk(id: &str) -> Option<String> {
    let plain = id
        .replace("%2F", "/")
        .replace("%1F", "\u{1f}")
        .replace("%00", "\0")
        .replace("%25", "%");
    (talk_id(&plain) == id).then_some(plain)
}

impl Spot {
    pub fn of_part(kind: &str, id: &str) -> Option<Spot> {
        Self::read(kind, &from_talk(id)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spot_is_read_back_from_its_id_whatever_the_node_is_called() {
        let area = |frame: &str| Spot::Area {
            frame: frame.to_owned(),
            x: -4,
            y: 520,
            width: 200,
            height: 80,
        };
        let node = |id: &str| Spot::Node(id.to_owned());
        let all = [
            node("undo-light-en/22"),
            node("0:1"),
            node("a:1,2,3"),
            node("a:1,2,3,4"),
            node("a:1,2,3,4,5"),
            area("hub-dark"),
            area("0:1"),
        ];
        for spot in all {
            assert_eq!(Spot::read(spot.kind(), &spot.id()), Some(spot.clone()));
        }
        assert_eq!(Spot::read(NODE, ""), None);
        assert_eq!(Spot::read(AREA, "a:1,2,3"), None);
        assert_eq!(Spot::read("other", "a"), None);
    }
    #[test]
    fn a_frame_link_names_its_file_and_the_frame_after_it() {
        let frame = |route| {
            let (path, frame) = file_and_frame(route);
            (path.to_owned(), frame)
        };
        let plan = "/shared/grida/plan.grida".to_owned();
        assert_eq!(frame("/shared/grida/plan.grida"), (plan.clone(), None));
        assert_eq!(frame("/shared/grida/plan.grida/"), (plan.clone(), None));
        assert_eq!(
            frame("/shared/grida/plan.grida/f1"),
            (plan, Some("f1".to_owned()))
        );
        assert_eq!(
            frame("/shared/a.grida.d/x.grida/f1"),
            (
                "/shared/a.grida.d/x.grida".to_owned(),
                Some("f1".to_owned())
            )
        );
    }

    #[test]
    fn an_address_is_one_segment_even_where_a_name_looks_like_an_escape() {
        for name in [
            "/shared/a%2Fb.grida",
            "a/b",
            "a%2Fb",
            "frame/1:0,0,1,2",
            "x\u{1f}y",
        ] {
            let written = talk_id(name);
            assert!(!written.contains('/'));
            assert_eq!(from_talk(&written).as_deref(), Some(name));
        }
        assert_eq!(from_talk("a/b"), None);
    }
}
