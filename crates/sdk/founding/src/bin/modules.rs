//! `modules PROGRAM [VIEW]`: the view crate packed into PROGRAM, VIEW if it rides it or else the one a
//! founding packs, or PROGRAM itself where it is a view a founding lists alone, as the make variable
//! `make wasm-program` narrows `wasm-views` to.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (program, named) = match args.as_slice() {
        [program] => (program, None),
        [program, view] => (program, Some(view.as_str())),
        _ => {
            eprintln!("usage: modules PROGRAM [VIEW]");
            return ExitCode::FAILURE;
        }
    };
    match founding::modules(program, named) {
        Ok(view) => {
            println!("VIEWS={}", view.unwrap_or_default().replace('_', "-"));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("modules: {error}");
            ExitCode::FAILURE
        }
    }
}
