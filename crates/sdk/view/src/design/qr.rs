//! A QR code, encoded once and kept as its runs of dark modules, so that a render only draws them.
//! It is dark on a white plate in either theme: some readers know no code turned light on dark.
use gpui::{Pixels, point, size};
use qrcodegen::{QrCode, QrCodeEcc, QrSegment, Version};

use crate::prelude::*;
use crate::wire::{CanvasCommand, CanvasSegment, CanvasShape};
use crate::{Div, Stateful};

const QUIET: i32 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Qr {
    side: i32,
    dark: Vec<Run>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    x: i32,
    y: i32,
    long: i32,
}

impl Qr {
    pub fn of(text: &str) -> Option<Self> {
        let code = encoded(text)?;
        let side = code.size();
        let dark = (0..side).flat_map(|y| runs(&code, y)).collect();
        Some(Self { side, dark })
    }

    pub fn drawn(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        within: Pixels,
    ) -> Stateful<Div> {
        let across = self.side + 2 * QUIET;
        let module = (f32::from(within) / across as f32).floor().max(1.);
        let at = |modules: i32| modules as f32 * module;
        let dark = self.dark.iter().map(|run| CanvasSegment::Rectangle {
            position: [at(run.x + QUIET), at(run.y + QUIET)],
            size: [at(run.long), module],
            radius: [0.; 4],
        });
        let code = CanvasCommand::Draw {
            shape: CanvasShape::Path(dark.collect()),
            fill: Some(gpui::black()),
            even_odd: false,
            stroke: None,
        };
        let plate = px(at(across));
        let bounds = Bounds::new(point(px(0.), px(0.)), size(plate, plate));
        div()
            .id(id)
            .flex_none()
            .role(Role::Image)
            .aria_label(label)
            .child(
                canvas()
                    .size(plate)
                    .rect(bounds, gpui::white())
                    .draw([code]),
            )
    }
}

fn encoded(text: &str) -> Option<QrCode> {
    let (before, after) = text.split_at(text.find('#').map_or(0, |at| at + 1));
    let parts: Vec<QrSegment> = [before, after]
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(|part| match QrSegment::is_alphanumeric(part) {
            true => QrSegment::make_alphanumeric(part),
            false => QrSegment::make_bytes(part.as_bytes()),
        })
        .collect();
    let ecc = QrCodeEcc::Low;
    QrCode::encode_segments_advanced(&parts, ecc, Version::MIN, Version::MAX, None, true).ok()
}

fn runs(code: &QrCode, y: i32) -> Vec<Run> {
    let side = code.size();
    let mut found = Vec::new();
    let mut x = 0;
    while x < side {
        let end = (x..side)
            .find(|at| !code.get_module(*at, y))
            .unwrap_or(side);
        if end > x {
            found.push(Run {
                x,
                y,
                long: end - x,
            });
        }
        x = end + 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::Node;

    fn invite() -> String {
        let letters: String = "DUCK7".chars().cycle().take(365).collect();
        format!("https://ducktape.industries/link/#DUCKTAPE-ACCESS:{letters}")
    }

    fn drawn(qr: &Qr, within: f32) -> (f32, Vec<[f32; 4]>) {
        let (node, ..) = crate::testing::lower(|_: &mut Context<()>| {
            qr.drawn("code", "The invite as a QR code", px(within))
        });
        crate::testing::assert_accessible(&node);
        let Node::Canvas { commands, .. } = &node.children()[0] else {
            panic!("a canvas")
        };
        let [
            CanvasCommand::Draw {
                shape: CanvasShape::Rectangle { size: plate, .. },
                ..
            },
            CanvasCommand::Draw {
                shape: CanvasShape::Path(dark),
                ..
            },
        ] = &commands[..]
        else {
            panic!("a plate and the code on it")
        };
        let dark = dark.iter().map(|segment| match segment {
            CanvasSegment::Rectangle {
                position: [left, top],
                size: [wide, tall],
                ..
            } => [*left, *top, *wide, *tall],
            other => panic!("a run of modules, not {other:?}"),
        });
        (plate[0], dark.collect())
    }

    #[test]
    fn every_module_is_drawn_where_the_code_has_it() {
        let code = encoded(&invite()).expect("an invite fits");
        let (plate, dark) = drawn(&Qr::of(&invite()).expect("an invite fits"), 336.);
        let module = 4.;
        assert_eq!(plate, (code.size() + 2 * QUIET) as f32 * module);
        let mut seen = std::collections::BTreeSet::new();
        for [left, top, wide, tall] in dark {
            assert_eq!(tall, module);
            let y = (top / module) as i32 - QUIET;
            let x = (left / module) as i32 - QUIET;
            seen.extend((x..x + (wide / module) as i32).map(|x| (x, y)));
        }
        for (x, y) in (0..code.size()).flat_map(|y| (0..code.size()).map(move |x| (x, y))) {
            assert_eq!(seen.contains(&(x, y)), code.get_module(x, y), "{x}, {y}");
        }
    }

    #[test]
    fn capitals_after_the_hash_keep_an_invite_to_a_code_a_phone_reads_off_a_screen() {
        let side = |text: &str| Qr::of(text).expect("it fits").side;
        assert_eq!(side(&invite()), 61);
        assert!(side(&invite().to_lowercase()) > 61);
    }

    #[test]
    fn a_text_longer_than_the_largest_code_has_none() {
        assert_eq!(Qr::of(&"duck ".repeat(700)), None);
    }
}
