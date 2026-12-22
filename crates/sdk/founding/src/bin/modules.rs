//! `modules PROGRAM`: the view crate a founding packs into PROGRAM, or PROGRAM itself where it is a
//! view a founding lists alone, as the make variable `make wasm-program` narrows `wasm-views` to.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [program] = args.as_slice() else {
        eprintln!("usage: modules PROGRAM");
        return ExitCode::FAILURE;
    };
    let Some(view) = founding::modules(program) else {
        eprintln!("modules: {program} is not a program or view a founding packs");
        return ExitCode::FAILURE;
    };
    println!("VIEWS={}", view.unwrap_or_default().replace('_', "-"));
    ExitCode::SUCCESS
}
