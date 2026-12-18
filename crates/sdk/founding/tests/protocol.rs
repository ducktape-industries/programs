use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;
use founding::Change;

#[allow(dead_code)]
mod first {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Op {
        Ping(u8),
    }

    #[derive(BorshSchema)]
    pub enum Answer {
        Done(u8),
    }
}

#[allow(dead_code)]
mod grown {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Op {
        Ping(u8),
        Shout(String),
    }

    #[derive(BorshSchema)]
    pub enum Answer {
        Done(u8),
        Said(String),
    }
}

#[allow(dead_code)]
mod changed {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Op {
        Ping(u16),
    }

    #[derive(BorshSchema)]
    pub enum Answer {
        Done(u8),
    }
}

fn record<O: BorshSchema, A: BorshSchema>() -> BorshSchemaContainer {
    BorshSchemaContainer::for_type::<(O, A)>()
}

fn changes(old: &BorshSchemaContainer, new: &BorshSchemaContainer) -> Vec<Change> {
    let mut changes: Vec<Change> = founding::protocol(old, new)
        .into_iter()
        .map(|difference| difference.change)
        .collect();
    changes.dedup();
    changes
}

#[test]
fn a_record_that_grows_at_its_ends_reads_every_older_version() {
    let first = record::<first::Op, first::Answer>();
    let grown = record::<grown::Op, grown::Answer>();
    assert_eq!(changes(&first, &first), Vec::<Change>::new());
    assert_eq!(changes(&first, &grown), vec![Change::Appended]);
}

#[test]
fn a_record_that_drops_or_changes_a_variant_breaks_older_peers() {
    let first = record::<first::Op, first::Answer>();
    let grown = record::<grown::Op, grown::Answer>();
    let changed = record::<changed::Op, changed::Answer>();
    assert!(
        !changes(&grown, &first)
            .iter()
            .all(|c| *c == Change::Appended)
    );
    assert!(changes(&first, &changed).contains(&Change::Breaking));
}

#[test]
fn a_record_reads_back_from_the_baseline_an_interface_is_written_in() {
    let grown = record::<grown::Op, grown::Answer>();
    let written = founding::baseline(&grown).unwrap();
    assert_eq!(protocol::baseline(&grown).unwrap(), written);
}
