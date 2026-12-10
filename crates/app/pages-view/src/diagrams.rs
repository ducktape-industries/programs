//! A code block whose language draws as a diagram: the reader's choice of its source or its
//! drawing, the height its frame last told, and why a source drew nothing, kept while the page is open.
use mermaid_view_contract::{self as frame, Told};
use view::prelude::*;
use view::{FrameAsked, FrameStopped};

use crate::Pages;

pub(crate) const MERMAID: &str = "ducktape-industries/mermaid";

pub(crate) fn draws(lang: &str) -> bool {
    lang.trim().eq_ignore_ascii_case("mermaid")
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Diagram {
    pub(crate) source_chosen: bool,
    pub(crate) height: Option<f32>,
    pub(crate) failed: Option<Failed>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Failed {
    pub(crate) source: String,
    pub(crate) why: String,
}

impl Diagram {
    pub(crate) fn failure_of(&self, source: &str) -> Option<&str> {
        let failed = self.failed.as_ref()?;
        (failed.source == source).then_some(failed.why.as_str())
    }
}

impl Pages {
    pub(crate) fn diagram(&self, row: u64) -> Diagram {
        let page = self.doc.as_ref().map(|doc| doc.page.id);
        let kept = page.and_then(|page| self.diagrams.get(&(page, row)));
        kept.cloned().unwrap_or_default()
    }

    pub(crate) fn diagram_link(&self) -> Option<String> {
        ducklink::mint(&self.chain, MERMAID, &[])
    }

    fn diagram_mut(&mut self, row: u64) -> Option<&mut Diagram> {
        let page = self.doc.as_ref()?.page.id;
        Some(self.diagrams.entry((page, row)).or_default())
    }

    fn holds(&self, row: u64, source: &str) -> bool {
        let row = self.doc.as_ref().and_then(|doc| doc.row(row));
        row.is_some_and(|row| row.field.text() == source)
    }

    pub(crate) fn toggle_diagram_source(&mut self, row: u64, cx: &mut Context<Self>) {
        if let Some(diagram) = self.diagram_mut(row) {
            diagram.source_chosen = !diagram.source_chosen;
        }
        cx.notify();
    }

    pub(crate) fn diagram_told(&mut self, row: u64, asked: &FrameAsked, cx: &mut Context<Self>) {
        let Some(told) = frame::decode(&asked.kind, &asked.body) else {
            return;
        };
        if !self.holds(row, told.source()) {
            return;
        }
        let Some(diagram) = self.diagram_mut(row) else {
            return;
        };
        match told {
            Told::Drawn { height, .. } => {
                diagram.height = Some(height);
                diagram.failed = None;
            }
            Told::Failed { source, error } => {
                diagram.failed = Some(Failed { source, why: error });
            }
        }
        cx.notify();
    }

    pub(crate) fn diagram_stopped(
        &mut self,
        row: u64,
        given: String,
        stopped: &FrameStopped,
        cx: &mut Context<Self>,
    ) {
        if let Some(diagram) = self.diagram_mut(row) {
            let why = stopped.fault.clone();
            diagram.failed = Some(Failed { source: given, why });
        }
        cx.notify();
    }
}

#[cfg(test)]
#[path = "diagrams/tests.rs"]
mod tests;
