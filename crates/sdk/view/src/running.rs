//! Whether an optional program runs on this network: the programs role's answer, standing from
//! a view's attach on, so an action another program does is offered only while that program runs.
use crate::{Context, Reread, View};

#[derive(Default)]
pub struct Running {
    runs_as: Reread<Option<String>>,
}

impl Running {
    pub fn runs(&self) -> bool {
        self.runs_as().is_some()
    }

    pub fn runs_as(&self) -> Option<&str> {
        self.runs_as.ready()?.as_deref()
    }
}

impl<V: View> Context<'_, V> {
    pub fn follow_running(
        &mut self,
        view: &mut V,
        program: &'static str,
        of: fn(&mut V) -> &mut Running,
        then: fn(&mut V, &mut Context<V>),
    ) {
        self.stand(
            view,
            move |view| &mut of(view).runs_as,
            programs_contract::ask::Program(program.to_owned()),
            |(_, entry)| entry.map(|entry| entry.program),
            then,
        );
    }
}

#[cfg(test)]
mod tests;
