//! `embed-notify VIEW NOTIFIER OUT`: a view deployed on its own (SetView) with its notifier
//! embedded as its `ducktape.notify` section, as a founding embeds a program's.
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [view, notifier, out] = args.as_slice() else {
        eprintln!("usage: embed-notify VIEW NOTIFIER OUT");
        return ExitCode::FAILURE;
    };
    match embed(view, notifier, out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("embed-notify: {error}");
            ExitCode::FAILURE
        }
    }
}

fn embed(view: &str, notifier: &str, out: &str) -> founding::Result<()> {
    let read = |path: &str| std::fs::read(path).map_err(|error| format!("{path}: {error}"));
    let embedded = founding::embed_notify(&read(view)?, &read(notifier)?)?;
    std::fs::write(out, embedded).map_err(|error| format!("{out}: {error}"))?;
    Ok(())
}
