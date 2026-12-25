//! Commands applied only to the requesting view's mounted widget tree.
use crate::text::{Edit, TakenEdit, TextRange, rebase, rebase_taken};
use serde::{Deserialize, Serialize};

/// Full authored typed ancestry of one mounted element, including the target.
pub type WidgetTarget = Vec<crate::ElementIdWire>;

/// Payload of `host.widget`: a mutation of the mounted tree, answered with
/// an encoded unit. Targets are the tree's qualified keys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WidgetCommand {
    /// Replace `range` of a field's text, as the view read it at the
    /// host's `revision` of its document `generation`, with `text` — one
    /// atomic span when `token` names it — and put the cursor at `cursor`.
    /// Edits the engine made since `revision` are rebased over, never lost,
    /// and the edit is one the writer can undo. The host holds an ask for a
    /// generation it has not adopted yet until it has, and an ask for a
    /// generation the view has since left edits a document that is gone.
    Replace {
        target: WidgetTarget,
        generation: u64,
        revision: u64,
        range: TextRange,
        text: String,
        token: Option<String>,
        cursor: TextRange,
    },
    FocusPrevious,
    FocusNext,
    Focus {
        target: WidgetTarget,
    },
    FocusHandle {
        handle: u64,
    },
    CursorFront {
        target: WidgetTarget,
    },
    CursorEnd {
        target: WidgetTarget,
    },
    Cursor {
        target: WidgetTarget,
        position: u32,
    },
    SelectAll {
        target: WidgetTarget,
    },
    Select {
        target: WidgetTarget,
        start: u32,
        end: u32,
    },
    Snap {
        target: WidgetTarget,
        x: f32,
        y: f32,
    },
    SnapEnd {
        target: WidgetTarget,
    },
    ScrollTo {
        target: WidgetTarget,
        x: f32,
        y: f32,
    },
    ScrollBy {
        target: WidgetTarget,
        x: f32,
        y: f32,
    },
    /// Put in what others wrote, in order and none over another, which is no edit of the writer's.
    TakeIn {
        target: WidgetTarget,
        generation: u64,
        revision: u64,
        edits: Vec<TakenEdit>,
    },
}

fn is_addressable(text: &str) -> bool {
    u32::try_from(text.len()).is_ok()
}

fn validate_taken(edits: &[TakenEdit]) -> Result<(), String> {
    let mut last = 0;
    for edit in edits {
        let is_in_order = (last <= edit.range.start) & (edit.range.start <= edit.range.end);
        if !is_in_order {
            return Err("what others wrote is out of order".into());
        }
        if !is_addressable(&edit.text) {
            return Err("what others wrote is longer than a u32 offset reaches".into());
        }
        if edit.token.as_ref().is_some_and(String::is_empty) {
            return Err("taken in token id is empty".into());
        }
        last = edit.range.end;
    }
    Ok(())
}

impl WidgetCommand {
    /// The document and the revision an ask for an edit of a field's text was read at.
    pub fn read_at(&self) -> Option<(u64, u64)> {
        match self {
            Self::Replace {
                generation,
                revision,
                ..
            }
            | Self::TakeIn {
                generation,
                revision,
                ..
            } => Some((*generation, *revision)),
            _ => None,
        }
    }

    /// What an ask for an edit comes to in a field reading `text`, the edits made `since` it was read.
    pub fn comes_to(&self, text: &str, since: &[Edit]) -> Vec<TakenEdit> {
        match self {
            Self::Replace {
                range,
                text: asked,
                token,
                cursor,
                ..
            } => {
                let rebased = rebase(*range, asked.len(), *cursor, since.iter().copied());
                let words = rebased.replacement(text, asked);
                let is_whole = words == *asked;
                let edit = TakenEdit {
                    range: rebased.range,
                    text: words,
                    token: token.clone().filter(|_| is_whole),
                };
                Some(edit)
                    .filter(|edit| !edit.is_nothing())
                    .into_iter()
                    .collect()
            }
            Self::TakeIn { edits, .. } => rebase_taken(edits.clone(), since),
            _ => Vec::new(),
        }
    }

    /// Bound a decoded request without changing its target identity.
    pub fn validate(&mut self) -> Result<(), String> {
        let target = match self {
            Self::FocusPrevious | Self::FocusNext | Self::FocusHandle { .. } => return Ok(()),
            Self::Replace { target, .. }
            | Self::Focus { target }
            | Self::CursorFront { target }
            | Self::CursorEnd { target }
            | Self::Cursor { target, .. }
            | Self::SelectAll { target }
            | Self::Select { target, .. }
            | Self::Snap { target, .. }
            | Self::SnapEnd { target }
            | Self::ScrollTo { target, .. }
            | Self::ScrollBy { target, .. }
            | Self::TakeIn { target, .. } => target,
        };
        if target.is_empty() {
            return Err("widget target path is empty".into());
        }
        for id in target {
            id.validate_host()?;
        }
        if let Self::Replace {
            range,
            text,
            token,
            cursor,
            ..
        } = self
        {
            let off = |range: &TextRange| range.start > range.end;
            if off(range) || off(cursor) || !is_addressable(text) {
                return Err(
                    "replace range is reversed or text is longer than a u32 offset reaches".into(),
                );
            }
            if token.as_ref().is_some_and(String::is_empty) {
                return Err("replace token id is empty".into());
            }
        }
        if let Self::TakeIn { edits, .. } = self {
            validate_taken(edits)?;
        }
        match self {
            Self::Snap { x, y, .. } | Self::ScrollTo { x, y, .. } | Self::ScrollBy { x, y, .. }
                if !x.is_finite() || !y.is_finite() =>
            {
                return Err("widget offsets must be finite".into());
            }
            _ => {}
        }
        if let Self::Snap { x, y, .. } = self {
            *x = x.clamp(0.0, 1.0);
            *y = y.clamp(0.0, 1.0);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(id: crate::ElementIdWire) -> WidgetTarget {
        vec![id]
    }

    #[test]
    fn a_replace_keeps_its_target_and_rejects_a_reversed_range() {
        let mut command = WidgetCommand::Replace {
            target: target(crate::ElementIdWire::Name("Other/body".into())),
            generation: 1,
            revision: 3,
            range: TextRange { start: 0, end: 2 },
            text: "@alice".into(),
            token: Some("<@1>".into()),
            cursor: TextRange::caret(6),
        };
        assert!(command.validate().is_ok());
        assert_eq!(
            crate::decode::<WidgetCommand>(&crate::encode(&command)).unwrap(),
            command
        );
        let WidgetCommand::Replace { text, range, .. } = &mut command else {
            unreachable!()
        };
        *text = String::new();
        *range = TextRange { start: 2, end: 0 };
        assert!(command.validate().is_err());
    }

    #[test]
    fn what_others_wrote_crosses_in_order_and_is_refused_out_of_it() {
        let taken = |range: std::ops::Range<usize>, text: &str| TakenEdit {
            range: range.into(),
            text: text.into(),
            token: None,
        };
        let command = |edits| WidgetCommand::TakeIn {
            target: target(crate::ElementIdWire::Name("body".into())),
            generation: 1,
            revision: 3,
            edits,
        };
        let mut in_order = command(vec![
            taken(0..2, "one"),
            taken(2..2, "two"),
            taken(5..6, ""),
        ]);
        assert_eq!(in_order.validate(), Ok(()));
        assert_eq!(in_order.read_at(), Some((1, 3)));
        assert_eq!(
            crate::decode::<WidgetCommand>(&crate::encode(&in_order)).unwrap(),
            in_order
        );
        let reversed = TextRange { start: 2, end: 0 };
        let unnamed = TakenEdit {
            token: Some(String::new()),
            ..taken(0..0, "@ada")
        };
        let refused = [
            vec![taken(2..4, "one"), taken(3..5, "two")],
            vec![taken(4..4, "one"), taken(0..1, "two")],
            vec![TakenEdit {
                range: reversed,
                ..taken(0..0, "one")
            }],
            vec![unnamed],
        ];
        for edits in refused {
            let mut command = command(edits);
            assert!(command.validate().is_err(), "{command:?}");
        }
    }

    #[test]
    fn a_replace_in_a_place_typed_in_since_comes_to_its_words_and_what_was_typed() {
        let ask = WidgetCommand::Replace {
            target: target(crate::ElementIdWire::Name("body".into())),
            generation: 1,
            revision: 3,
            range: TextRange { start: 0, end: 4 },
            text: "warm".into(),
            token: Some("mood".into()),
            cursor: TextRange::caret(4),
        };
        let whole = TakenEdit {
            range: TextRange { start: 0, end: 4 },
            text: "warm".into(),
            token: Some("mood".into()),
        };
        assert_eq!(ask.comes_to("cold day", &[]), [whole]);
        let typed = Edit {
            range: TextRange::caret(2),
            len: 1,
        };
        let split = TakenEdit {
            range: TextRange { start: 0, end: 5 },
            text: "warmo".into(),
            token: None,
        };
        assert_eq!(ask.comes_to("coold day", &[typed]), [split]);
    }

    #[test]
    fn widget_targets_are_rejected_whole_instead_of_redirected() {
        let key = crate::ElementIdWire::FocusHandle(1);
        let mut command = WidgetCommand::Focus {
            target: target(key.clone()),
        };
        assert!(
            command.validate().is_err(),
            "a host-local target must be refused"
        );
        assert_eq!(
            command,
            WidgetCommand::Focus {
                target: target(key)
            }
        );
        let expected = WidgetCommand::Focus {
            target: vec![
                crate::ElementIdWire::Integer(1),
                crate::ElementIdWire::Name("draft".into()),
            ],
        };
        let mut decoded: WidgetCommand = crate::decode(&crate::encode(&expected)).unwrap();
        decoded.validate().unwrap();
        assert_eq!(decoded, expected);
    }

    #[test]
    fn widget_offsets_reject_nonfinite_values_and_preserve_scroll_direction() {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for mut command in [
                WidgetCommand::Snap {
                    target: target(crate::ElementIdWire::Name("list".into())),
                    x: value,
                    y: 0.0,
                },
                WidgetCommand::ScrollTo {
                    target: target(crate::ElementIdWire::Name("list".into())),
                    x: 0.0,
                    y: value,
                },
                WidgetCommand::ScrollBy {
                    target: target(crate::ElementIdWire::Name("list".into())),
                    x: value,
                    y: 0.0,
                },
            ] {
                assert!(
                    command.validate().is_err(),
                    "nonfinite offset must be refused"
                );
            }
        }
        let mut snap = WidgetCommand::Snap {
            target: target(crate::ElementIdWire::Name("list".into())),
            x: -1.0,
            y: 2.0,
        };
        snap.validate().unwrap();
        assert_eq!(
            snap,
            WidgetCommand::Snap {
                target: target(crate::ElementIdWire::Name("list".into())),
                x: 0.0,
                y: 1.0
            }
        );
        let expected = WidgetCommand::ScrollBy {
            target: target(crate::ElementIdWire::Name("list".into())),
            x: -24.0,
            y: 10.0,
        };
        let mut command = expected.clone();
        command.validate().unwrap();
        assert_eq!(command, expected);
    }
}
