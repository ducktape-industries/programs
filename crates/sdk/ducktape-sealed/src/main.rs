//! `ducktape-sealed`: a person's encrypted rooms, folders, mail and secrets from a terminal. This computer is one
//! more device of their account, on the workspace's wallet key, and reads and writes by the
//! libraries the views use; no app has to be here, and none is looked for.
use clap::Parser as _;

mod cli;
mod folders;
mod hand;
mod key;
mod lent;
mod mail;
mod net;
mod paper;
mod person;
mod rooms;
mod secrets;
mod shelf;
mod stop;
mod talks;
mod things;

#[cfg(test)]
mod tests;

fn main() -> std::process::ExitCode {
    match cli::run(cli::Cli::parse()) {
        Ok(ended) => ended,
        Err(stop) => {
            eprintln!("ducktape-sealed: {stop}");
            std::process::ExitCode::FAILURE
        }
    }
}
