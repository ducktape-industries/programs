//! Which of what forge-ci answers is worth following over time: the workflow files that listen and are
//! red, and since when an announcement has had no run that ended.
use figures_trait::{Definition, Kind, Named, Of, Own, Source, Takes, Tongue, Unit, Worded};
use sentence::say;

use crate::sentences::PACK;

fn of_a_file(word: &str, at: &str, takes: Takes, (title, meaning, also): Worded) -> Own {
    let (files, files_also) = Named::each(&PACK, || say!(workflow_files));
    Own {
        word: word.to_owned(),
        figure: Definition {
            title,
            meaning,
            also,
            unit: match takes {
                Takes::Since => Unit::Microseconds,
                _ => Unit::Count,
            },
            of: Of::Things(Kind {
                name: "workflow".to_owned(),
                title: files,
                also: files_also,
            }),
            takes,
            source: Source {
                query: r#"{"listeners":{"amiss":true,"page":{"limit":500}}}"#.to_owned(),
                at: format!("/listeners/items/*/{at}"),
                thing: Some("/listeners/items/*/file".to_owned()),
                per: None,
            },
        },
    }
}

pub(crate) fn own() -> Vec<Own> {
    let red = Tongue::each(&PACK, || (say!(red), say!(red_means)));
    let unanswered = Tongue::each(&PACK, || (say!(unanswered), say!(unanswered_means)));
    vec![
        of_a_file("red", "red", Takes::Standing, red),
        of_a_file("unanswered-for", "unanswered", Takes::Since, unanswered),
    ]
}
