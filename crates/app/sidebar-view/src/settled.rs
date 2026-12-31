//! What each step that settles the sidebar read as it last ran: a step runs again once one of those
//! moved, so a change costs the steps that read it and no other, however many rows stand. What a
//! step reads is noted once it ran, so what it writes there itself doesn't run it again.
use std::collections::BTreeMap;
use view::sentence;

use view::prelude::*;

use crate::{Mode, Sidebar, fits};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Step {
    Judging,
    Lists,
    Workspace,
    Made,
    Trails,
    ReadPlaces,
    Things,
    LocalTitles,
    Labels,
    Known,
    Stood,
    Findable,
    Strips,
    Acts,
}

#[derive(Default)]
pub(crate) struct Settled(BTreeMap<Step, Reads>);

#[derive(Default, PartialEq, Eq)]
struct Reads {
    spoken: sentence::Spoken,
    stamps: Vec<u64>,
    desk_ready: bool,
    desk_is_all_there: bool,
    levels_from: Option<LevelsFrom>,
}

/// What says which levels and lists stand, beside the rows read of them.
#[derive(PartialEq, Eq)]
struct LevelsFrom {
    mode: Mode,
    account: Option<u64>,
    held: bool,
    app: Option<String>,
    fits: u32,
}

impl Sidebar {
    pub(crate) fn once_moved(
        &mut self,
        step: Step,
        run: fn(&mut Sidebar, &mut Context<Sidebar>),
        cx: &mut Context<Sidebar>,
    ) {
        let reads = self.read_by(step, cx);
        if self.settled.0.get(&step) == Some(&reads) {
            return;
        }
        run(self, cx);
        let reads = self.read_by(step, cx);
        self.settled.0.insert(step, reads);
    }

    fn read_by(&self, step: Step, cx: &App) -> Reads {
        let open = self.desk.rows.open.stamp();
        let windows = self.slot.windows.stamp();
        let [levels, moved] = self.workspace.stamps();
        let trails = self.trails.stamp();
        let said = self.desk.rows.said.stamp();
        let written = self.written.stamp();
        let known = self.known.stamp();
        let asked = [self.things.moved(), self.labels.moved()];
        let local_titles = self.local_titles.stamp();
        let names = [&asked[..], &[said, written, known, local_titles]].concat();
        let unread = self.desk.rows.unread.stamp();
        let list = self.list.stamp();
        let stamps = match step {
            Step::Judging => vec![open, unread, said, local_titles],
            Step::Lists | Step::Workspace => {
                let folds = [
                    self.opened.stamp(),
                    self.closed.stamp(),
                    self.unfolded.stamp(),
                ];
                let own = match step {
                    Step::Lists => vec![list, self.listers.stamp()],
                    _ => vec![levels, moved, said, known],
                };
                (folds.into_iter().chain(self.slot.offers()).chain(own)).collect()
            }
            Step::Made => {
                let is_to_be_seen = [self.paints_workspace(), self.is_uncovered()].map(u64::from);
                [&[self.made.stamp(), levels, moved], &is_to_be_seen[..]].concat()
            }
            Step::Trails => vec![open, windows],
            Step::ReadPlaces => vec![self.slot.rail.stamp()],
            Step::Things => vec![open, unread, said, levels, trails],
            Step::LocalTitles => {
                let [paths, resting] = self.local_titles.reading();
                vec![said, list, paths, resting]
            }
            Step::Labels => [&names[..], &[levels, trails]].concat(),
            Step::Known => [&names[..], &[open, levels]].concat(),
            Step::Stood => vec![open, trails, self.desk.rows.folded_groups.len() as u64],
            Step::Findable => {
                let asked = [self.finder.stamp(), u64::from(self.slot.asks_finders)];
                let listed = [open, list, levels];
                [&names[..], &listed, &asked].concat()
            }
            Step::Strips => {
                let rail = self.slot.rail.stamp();
                [&names[..], &[open, windows, trails, rail]].concat()
            }
            Step::Acts => vec![open, said, written, local_titles],
        };
        let desk_ready = matches!(step, Step::Judging | Step::Acts) & self.desk_ready();
        let desk_is_all_there = matches!(step, Step::Stood) & self.desk_is_all_there();
        let levels_from = matches!(step, Step::Lists | Step::Workspace).then(|| LevelsFrom {
            mode: self.mode,
            account: self.reader.account,
            held: self.phone.held,
            app: self.phone.app().map(str::to_owned),
            fits: fits(cx),
        });
        Reads {
            spoken: sentence::spoken(),
            stamps,
            desk_ready,
            desk_is_all_there,
            levels_from,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use view::testing::TestAppContext;

    use super::*;
    use crate::tests::{Tree, shared};

    static RAN: AtomicUsize = AtomicUsize::new(0);

    fn writes_what_it_reads(sidebar: &mut Sidebar, _: &mut Context<Sidebar>) {
        RAN.fetch_add(1, Ordering::Relaxed);
        sidebar.desk.rows.open.clear();
    }

    #[test]
    fn a_step_runs_again_once_what_it_reads_moved_and_not_for_what_it_wrote_there() {
        let mut cx = TestAppContext::new();
        shared(&cx, &Rc::new(Tree::default()));
        let view = cx.open::<Sidebar>();
        cx.run_until_parked();
        let settles = |sidebar: &mut Sidebar, cx: &mut Context<Sidebar>| {
            sidebar.once_moved(Step::Acts, writes_what_it_reads, cx);
            RAN.load(Ordering::Relaxed)
        };
        cx.update(&view, |sidebar, _, cx| {
            sidebar.desk.rows.open.clear();
            assert_eq!(settles(sidebar, cx), 1);
            assert_eq!(settles(sidebar, cx), 1, "what it wrote itself is read");
            sidebar.desk.rows.unread.clear();
            assert_eq!(settles(sidebar, cx), 1, "it doesn't read what is unread");
            sidebar.desk.rows.open.clear();
            assert_eq!(settles(sidebar, cx), 2);
        });
    }
}
