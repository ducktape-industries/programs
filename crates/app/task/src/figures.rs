//! Which of what task answers is worth following over time: how many tasks stand at each status.
use figures_trait::{Definition, Figures, Kind, Named, Of, Own, Source, Takes, Tongue, Unit};
use sentence::say;

use crate::Task;
use crate::sentences::PACK;

impl Figures for Task {
    fn figures() -> Vec<Own> {
        let said = Tongue::each(&PACK, || {
            (say!(tasks_by_status), say!(tasks_by_status_means))
        });
        let (title, meaning, also) = said;
        let (statuses, others) = Named::each(&PACK, || say!(task_statuses));
        let source = Source {
            query: r#""counts""#.to_owned(),
            at: "/counts/*/1".to_owned(),
            thing: Some("/counts/*/0".to_owned()),
            per: None,
        };
        vec![Own {
            word: "tasks".to_owned(),
            figure: Definition {
                title,
                meaning,
                also,
                unit: Unit::Count,
                of: Of::Things(Kind {
                    name: "status".to_owned(),
                    title: statuses,
                    also: others,
                }),
                takes: Takes::Standing,
                source,
            },
        }]
    }
}
