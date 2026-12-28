//! `$bulk` in the native test chain: the ops of one act, kept all or none as the kernel keeps them.
use abi::bulk::{self, Bulk, Step};

use super::*;
use crate::kernel::error_from;

impl MockChain {
    pub(super) fn bulk(&self, env: &Env, payload: &[u8]) -> Result<Vec<u8>, Error> {
        let asked: Bulk = abi::decode(payload).map_err(error_from)?;
        let checkpoint = self.checkpoint();
        let mut outputs = Vec::new();
        for step in asked.steps {
            match self.bulk_step(env, step, &outputs) {
                Ok(output) => outputs.push(output),
                Err(refusal) => {
                    self.restore(checkpoint);
                    let message = format!("step {}: {}", outputs.len(), refusal.message);
                    return Err(Error::new(refusal.code, message));
                }
            }
        }
        Ok(abi::encode(&outputs))
    }

    fn bulk_step(&self, env: &Env, step: Step, outputs: &[Vec<u8>]) -> Result<Vec<u8>, Error> {
        let payload = bulk::payload(&step, outputs).map_err(error_from)?;
        let env = Env {
            origin: env.origin.clone(),
            sender: env.sender.clone(),
            ..self.env(step.target)
        };
        let ran = self.run_frame(env, Call::Execute(&payload), Waiter::Nobody, 0);
        match ran.status {
            Status::Finished => ran.outcome,
            Status::Deferred | Status::Parked => Err(Error::new(
                code::UNSUPPORTED,
                "it waits on another program's answer, which a bulk does not hold",
            )),
        }
    }
}
