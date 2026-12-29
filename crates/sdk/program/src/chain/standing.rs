//! A question that stands on a node: it is asked again once a block changed a row it read, itself or
//! through the programs it asked. So a test of what an act costs those who watch looks at which of
//! those rows the act moved, never at whether the answer did.
use super::*;
use crate::mock::RowsRead;

/// What was read of each program, beside its rows as they were.
pub struct Standing(BTreeMap<ProgramId, (RowsRead, Rows)>);

impl MockChain {
    pub fn stand<R>(&self, ask: impl FnOnce() -> R) -> (R, Standing) {
        for seat in self.seats.values() {
            seat.host.borrow_mut().read = Some(RowsRead::default());
        }
        let answer = ask();
        let stood = self.seats.iter().map(|(program, seat)| {
            let mut host = seat.host.borrow_mut();
            let read = host.read.take().unwrap_or_default();
            (program.clone(), (read, host.state.clone()))
        });
        (answer, Standing(stood.collect()))
    }

    pub fn moved(&self, standing: &Standing) -> Vec<String> {
        let mut moved = Vec::new();
        for (program, (read, before)) in &standing.0 {
            let now = self.host(program).borrow().state.clone();
            let rows = before.changed(&now).filter(|(key, _)| read.holds(key));
            moved
                .extend(rows.map(|(key, _)| format!("{program} {}", String::from_utf8_lossy(key))));
        }
        moved
    }
}
