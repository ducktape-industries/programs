//! Figures a program says of its own answers, in its own code.
use ::program::within::Sealed;
use figures_trait::Figures;

use super::*;

const WAITING: &str = "waiting";

fn own(definition: Definition) -> Vec<Own> {
    vec![Own {
        word: WAITING.into(),
        figure: definition,
    }]
}

macro_rules! says {
    ($shops:ident $as:ident $figures:expr) => {
        struct $shops;

        impl Program for $shops {
            const NAME: &'static str = SHOP;
            type Op = Put;
            type Query = Orders;
            type Reply = <$as as Program>::Reply;
            const TABLES: &'static [::program::schema::Table] = $as::TABLES;
            const IMPLEMENTS: Option<::program::implements::Implements> =
                Some(::program::implements!($shops: figures_trait));

            fn execute(ctx: &ExecCtx, put: Put) -> Result<(), Error> {
                $as::execute(ctx, put)
            }

            fn query(ctx: &QueryCtx, asked: Orders) -> Result<Self::Reply, Error> {
                $as::query(ctx, asked)
            }
        }

        impl Figures for $shops {
            fn figures() -> Vec<Own> {
                $figures
            }
        }
    };
}

says!(SaysWaiting Shops own(waiting(true)));
says!(SaysNotSent Renamed {
    let mut elsewhere = waiting(true);
    elsewhere.title = "Orders not sent".into();
    elsewhere.of = Of::Things(Kind {
        name: "shop".into(),
        title: "Stores".into(),
        also: vec![Named {
            tag: "ko".into(),
            title: "가게".into(),
        }],
    });
    elsewhere.source.at = "/shops/items/*/not_sent".into();
    own(elsewhere)
});
says!(SaysTheWhole Shops own(waiting(false)));
says!(SaysHowMany Shops {
    let mut names = waiting(false);
    names.source.query = r#""names""#.into();
    names.source.at = "/names".into();
    own(names)
});
says!(SaysNothing Shops Vec::new());

impl World {
    fn of_the_shop(&self) -> Vec<Figure> {
        let asked = Query::Figures {
            page: PageRequest::first(1_000),
        };
        let Reply::Figures(page) = self.ask(&asked).unwrap() else {
            panic!("Figures answers figures");
        };
        let figures = page.items.into_iter().map(|one| one.read().unwrap());
        let of_the_shop = figures.filter(|figure| matches!(figure.from, From::Asked { .. }));
        of_the_shop.collect()
    }
}

fn goes_round() -> World {
    let world = network();
    let round = Op::Work { work: Work::Round };
    world.submit(OTHER, &round).unwrap();
    world.settles();
    world
}

#[test]
fn what_a_program_says_of_itself_comes_goes_and_changes_with_its_code() {
    let world = goes_round();
    world.installs::<SaysWaiting>();
    world.opens_three();
    world.rounds(2);
    let said = &world.of_the_shop()[0];
    let From::Asked { maker, .. } = &said.from else {
        panic!("it is read out of an answer");
    };
    let word = WAITING.to_owned();
    assert_eq!(*maker, Maker::Program { word });
    assert_eq!(world.newest(&said.figure)[1], ("Mill".into(), Some(4)));

    world.installs::<SaysNotSent>();
    world.rounds(2);
    let elsewhere = &world.of_the_shop()[0];
    assert_eq!(elsewhere.figure, said.figure, "the word is what it was");
    assert_eq!(elsewhere.title, "Orders not sent");
    let Of::Things(kind) = &elsewhere.of else {
        panic!("it is of each shop");
    };
    assert_eq!(kind.title, "Stores", "new words name the same things");
    assert_eq!(
        (elsewhere.trouble.clone(), elsewhere.changed.unwrap().by),
        (None, None)
    );
    assert_eq!(world.newest(&said.figure)[1], ("Mill".into(), Some(4)));

    let ending = |installs: fn(&World), why: &str| {
        installs(&world);
        world.rounds(2);
        let unsaid = world.of_the_shop();
        assert_eq!(unsaid.len(), 1, "{why}");
        assert_eq!(unsaid[0].figure, said.figure);
        let trouble = unsaid[0].trouble.clone().unwrap();
        assert!(trouble.is_resting, "{why}");
        assert!(trouble.why.contains(why), "{}", trouble.why);
        assert_eq!(world.newest(&said.figure)[1], ("Mill".into(), Some(4)));
    };
    ending(
        World::installs::<SaysTheWhole>,
        "calls something else waiting",
    );
    ending(World::installs::<SaysNothing>, "says no waiting of itself");
    ending(World::installs::<Shops>, "says no waiting of itself");

    world.installs::<SaysWaiting>();
    world.shop("Mill", 7, 100);
    world.rounds(2);
    let again = &world.of_the_shop()[0];
    assert_eq!((&again.figure, &again.trouble), (&said.figure, &None));
    assert_eq!(world.newest(&said.figure)[1], ("Mill".into(), Some(7)));
}

#[test]
fn a_figure_a_program_reads_by_another_query_now_is_asked_that_one() {
    let world = goes_round();
    world.installs::<SaysTheWhole>();
    world.opens_three();
    world.rounds(2);
    let figure = own_figure(SHOP, WAITING);
    assert_eq!(world.newest(&figure), all(&[("", Some(6))]));
    world.installs::<SaysHowMany>();
    world.rounds(2);
    assert_eq!(world.figure(&figure).unwrap().trouble, None);
    assert_eq!(world.newest(&figure), all(&[("", Some(3))]));
}

#[test]
fn a_screen_asks_how_a_programs_own_figure_went_by_the_trait() {
    use metrics_trait::{Op as Asked, Query as Question, Reply as Answer};
    let world = goes_round();
    world.installs::<SaysWaiting>();
    world.opens_three();
    world.rounds(3);
    let (to, step) = (world.now(), EVERY);
    let from = to - 2 * step;
    let went = |word: &str| {
        let of = |thing: &str| metrics_trait::Series {
            program: SHOP.into(),
            figure: word.into(),
            thing: thing.into(),
        };
        let question = Question::Lines {
            series: vec![of("Mill"), of("Quay")],
            from,
            to,
            step,
        };
        let sealed = Sealed::of::<Asked>(&question);
        world.chain.borrow().query::<_, Answer>(PROGRAM, &sealed)
    };
    let Answer::Lines(lines) = went(WAITING).unwrap();
    let own = |thing: &str| world.line(&own_figure(SHOP, WAITING), thing, from, to, step);
    assert_eq!(lines, [own("Mill"), own("Quay")]);
    assert!(
        lines[0].contains(&Some(4)),
        "Mill has four waiting: {lines:?}"
    );
    let unknown = went("sold").unwrap_err();
    assert_eq!(unknown.code, code::NOT_FOUND);
}

#[test]
fn what_an_earlier_metrics_left_out_comes_once_a_newer_one_runs() {
    let world = goes_round();
    world.installs::<Shops>();
    world.opens_three();
    world.rounds(2);
    world.seats::<SaysWaiting>();
    world.rounds(2);
    assert!(
        world.of_the_shop().is_empty(),
        "the shop's code said it all along, and nothing of the shop landed since"
    );
    world.lands(PROGRAM);
    world.rounds(2);
    let figure = own_figure(SHOP, WAITING);
    assert_eq!(world.newest(&figure)[1], ("Mill".into(), Some(4)));
}

#[test]
fn a_figure_of_a_program_is_called_by_its_word_and_goes_on_under_the_programs_new_name() {
    let world = goes_round();
    world.installs::<SaysWaiting>();
    world.opens_three();
    world.rounds(2);
    let figure = own_figure(SHOP, WAITING);
    assert_eq!(figure, "acme.orders:waiting");
    let stood = world.newest(&figure);
    assert_eq!(stood[1], ("Mill".into(), Some(4)));
    world.chain.borrow().rename(SHOP, "acme/shop").unwrap();
    assert_eq!(world.figure(&figure), None);
    assert_eq!(world.newest(&own_figure("acme/shop", WAITING)), stood);
}

#[test]
fn only_an_owner_ends_what_a_program_says_of_itself_and_it_begins_anew_while_that_is_said() {
    let world = goes_round();
    world.installs::<SaysWaiting>();
    world.opens_three();
    world.rounds(2);
    let figure = own_figure(SHOP, WAITING);
    let end = Op::End {
        figure: figure.clone(),
    };
    let refused = world.submit(MAKER, &end).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(
        refused.message.contains("in its own code"),
        "{}",
        refused.message
    );
    world.submit(OWNER, &end).unwrap();
    assert_eq!(world.figure(&figure), None);
    world.rounds(1);
    assert_eq!(world.newest(&figure)[1], ("Mill".into(), Some(4)));

    world.installs::<SaysNothing>();
    world.rounds(2);
    world.submit(OWNER, &end).unwrap();
    world.rounds(2);
    assert_eq!(world.figure(&figure), None);
}

#[test]
fn a_program_that_says_nothing_of_figures_is_looked_at_and_left() {
    let world = goes_round();
    world.installs::<Shops>();
    world.opens_three();
    let figure = &world.defines(waiting(true));
    world.rounds(3);
    assert_eq!(world.of_the_shop().len(), 1);
    assert_eq!(world.standings(figure)[0].read, world.now());
}
