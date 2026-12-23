//! The steps of one `$bulk`, each added with the earlier steps whose answered account or policy
//! number it carries: the kernel writes those numbers in as the bulk runs.

use abi::bulk::{Fill, Step};
use borsh::BorshSerialize;

const NUMBER: u32 = u64::BITS / 8;

#[derive(Default)]
pub struct Steps(pub Vec<Step>);

impl Steps {
    pub fn add<O: BorshSerialize>(
        &mut self,
        program: &str,
        answered: &[u32],
        op: impl Fn(&[u64]) -> O,
    ) -> Result<u32, String> {
        let mut numbers = vec![0; answered.len()];
        let payload = abi::encode(&op(&numbers));
        let mut fills = Vec::new();
        for (nth, step) in answered.iter().enumerate() {
            numbers[nth] = u64::MAX;
            let marked = abi::encode(&op(&numbers));
            numbers[nth] = 0;
            let at = payload
                .iter()
                .zip(&marked)
                .position(|(low, high)| low != high);
            let at = at.and_then(|at| u32::try_from(at).ok());
            let at =
                at.ok_or_else(|| format!("an op to {program} carries no number of its own"))?;
            fills.push(Fill {
                step: *step,
                len: NUMBER,
                at,
            });
        }
        let index = u32::try_from(self.0.len()).map_err(|_| "a bulk past its steps".to_owned())?;
        self.0.push(Step {
            target: program.to_owned(),
            payload,
            fills,
        });
        Ok(index)
    }
}
