//! Whether an optional program runs on this network: the programs role's answer, read as a view
//! attaches and again on each of its changes, so an action another program does is offered only
//! while that program runs.
use crate::methods::NamedChanges;
use crate::{Context, Reread, Task, View};

#[derive(Default)]
pub struct Running {
    runs_as: Reread<Option<String>>,
    changes: Option<Task<()>>,
}

impl Running {
    pub fn runs(&self) -> bool {
        self.runs_as().is_some()
    }

    pub fn runs_as(&self) -> Option<&str> {
        self.runs_as.ready()?.as_deref()
    }
}

type Of<V> = fn(&mut V) -> &mut Running;
type Then<V> = fn(&mut V, &mut Context<V>);

impl<V: View> Context<'_, V> {
    pub fn follow_running(
        &mut self,
        view: &mut V,
        program: &'static str,
        of: Of<V>,
        then: Then<V>,
    ) {
        let programs = programs_contract::PROGRAM.to_owned();
        let changes = self.follow::<NamedChanges>(programs, move |view, change, cx| match change {
            Ok(_) => cx.read_running(view, program, of, then),
            Err(refusal) => cx.log_refused("programs' changes", &refusal),
        });
        of(view).changes = Some(changes);
        self.read_running(view, program, of, then);
    }

    fn read_running(&mut self, view: &mut V, program: &'static str, of: Of<V>, then: Then<V>) {
        self.reread_then(
            view,
            move |view| &mut of(view).runs_as,
            move |_, cx| {
                let asked = programs_contract::ask::Program(program.to_owned());
                let answer = cx.host().query(asked);
                async move {
                    let (_, entry) = answer.await?;
                    Ok(entry.map(|entry| entry.program))
                }
            },
            move |view, cx| cx.read_running(view, program, of, then),
            then,
        );
    }
}

#[cfg(test)]
mod tests;
