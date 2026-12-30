//! What other programs' screens ask by the `metrics` trait: how figures that programs tell of themselves went.
use ::program::{Error, QueryCtx};
use metrics_trait::SHORTEST_STEP;

use crate::shelf::Shelves;
use crate::{EVERY, Metrics, Series, own_figure};

const _: () = assert!(EVERY <= SHORTEST_STEP);

impl metrics_trait::Metrics for Metrics {
    fn lines(
        ctx: &QueryCtx,
        series: Vec<metrics_trait::Series>,
        from: u64,
        to: u64,
        step: u64,
    ) -> Result<Vec<Vec<Option<u64>>>, Error> {
        let series = series.into_iter().map(|one| Series {
            figure: own_figure(&one.program, &one.figure),
            thing: one.thing,
        });
        let shelves = Shelves::new(ctx);
        let lines = crate::queries::lines(ctx, &shelves, series.collect(), from, to, step)?;
        Ok(lines.into_iter().map(|line| line.values).collect())
    }
}
