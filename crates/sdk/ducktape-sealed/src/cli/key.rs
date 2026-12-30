//! The commands of an account's encryption key, and what each prints.
use clap::Subcommand;
use mls_client::{HasKey, Listed, Stands};

use super::{print, shown};
use crate::net::Net;
use crate::person::Person;
use crate::stop::Stop;

#[derive(Subcommand)]
pub enum Verb {
    #[command(
        about = "list your devices, each with whether it has the key; lets your other devices in, too"
    )]
    List,
    #[command(
        about = "make a new key on this computer, where no other device of yours that has the key can \
                 be on. What is encrypted for you from now on opens here. What came before opens here \
                 once a device that has the old key is on, and your other devices get the new key then"
    )]
    StartAgain,
}

/// What else this computer's person can do, by how it stands.
pub fn advice(stands: Stands) -> Option<&'static str> {
    match stands {
        Stands::Within | Stands::AnotherApp => None,
        Stands::Opens => Some(
            "what is encrypted for you opens here. One of your other devices still has to let this \
             computer in before your key changes: open the app on it, or run `ducktape-sealed key \
             list` there",
        ),
        Stands::Waits => Some(
            "this computer waits for your encryption key: open the app on another device of yours \
             that has it, or run `ducktape-sealed key list` there. Where none is left, \
             `ducktape-sealed key start-again` makes a new key here",
        ),
        Stands::SameAppElsewhere => Some(
            "what this computer keeps was copied to another one or put back from a backup, so it \
             won't get your next encryption key. `ducktape-sealed key start-again` makes a new key \
             here",
        ),
    }
}

fn state(key: HasKey, here: Option<Stands>) -> &'static str {
    match (here, key) {
        (Some(Stands::SameAppElsewhere), _) => "has fallen behind",
        (Some(Stands::Within | Stands::Opens), _) | (None, HasKey::Has) => "has the key",
        (Some(Stands::Waits), _) | (None, HasKey::Waits) => "waits for a device that has the key",
        (Some(Stands::AnotherApp), _) => "another app has the key",
        (None, HasKey::Unopened) => {
            "gets the key once the app was opened on it, or `ducktape-sealed key list` run"
        }
    }
}

/// A line for each device: its name, how it stands, and which one this computer is.
pub fn listed(devices: &[Listed], (here, stands): (&[u8], Stands)) -> String {
    let row = |device: &Listed| {
        let nameless = || format!("Device {}", device.index + 1);
        let name = device.label.clone().unwrap_or_else(nameless);
        let name = shown(&name, &[]);
        let is_here = device.signer == here;
        let state = state(device.key, is_here.then_some(stands));
        let mark = match is_here {
            true => "\tthis computer",
            false => "",
        };
        format!("{name}\t{state}{mark}\n")
    };
    devices.iter().map(row).collect()
}

impl Verb {
    pub async fn done<N: Net>(self, person: &Person<N>) -> Result<(), Stop> {
        let stands = match self {
            Verb::List => person.enters_for_its_key().await?,
            Verb::StartAgain => person.starts_its_key_again().await?,
        };
        let devices = person.lists_devices().await?;
        print(listed(&devices, (&person.for_key.key, stands)).as_bytes())?;
        if let Some(advice) = advice(stands) {
            eprintln!("ducktape-sealed: {advice}");
        }
        Ok(())
    }
}
