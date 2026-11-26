//! The exit's placed code: on its node it keeps a sing-box server for the phones of its owner's
//! group, restarted when they or the owner's settings change, and publishes to each phone, sealed
//! to a key only it derives from its chat device key, where to reach it.
mod cert;
mod config;
mod host;
mod published;
mod settings;

#[cfg(test)]
mod tests;

use abi::BlobId;
use abi::role::halo::{Event, Placement, Port, Proto, Resident, ResidentFile};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};

pub use cert::{Certificate, certificate, pem};
pub use config::{Admitted, Handshake, SMTP, Server, config};
pub use exit::published::{Phone, Public, Reach};
pub use published::public;
pub use settings::Settings;

pub const SING_BOX: BlobId = BlobId::Sha256([
    0x97, 0x41, 0xe8, 0x03, 0x20, 0xe7, 0x31, 0x74, 0xd9, 0xe3, 0xa9, 0x06, 0x8f, 0x1b, 0x9c, 0x29,
    0x4c, 0x8f, 0xad, 0x2d, 0x0f, 0x2c, 0xb0, 0x13, 0x82, 0x9e, 0x7f, 0xae, 0x07, 0xdc, 0x4b, 0xdf,
]);
pub const RESIDENT: &str = "sing-box";
pub const CONFIG: &str = "config.json";
pub const PUBLISHED: &str = "published";
pub const ADDRESS: &str = "address";
const KEY_BYTES: u8 = 32;

pub struct ExitHalo;

impl Program for ExitHalo {
    const NAME: &'static str = "exit";
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub owner: String,
    pub name: String,
}

impl Named {
    pub fn of(placement: &Placement, owner: String) -> Named {
        let name = placement.folder.clone();
        Named {
            owner,
            name: name.unwrap_or_else(|| placement.program.clone()),
        }
    }

    pub fn settings(&self) -> String {
        format!("/home/{}/exit/{}.toml", self.owner, self.name)
    }

    pub fn published(&self) -> String {
        format!("/home/{}/exit/{}.json", self.owner, self.name)
    }
}

pub struct Keys {
    pub reality: [u8; 32],
    pub exit: [u8; 32],
    pub hy2: [u8; 32],
}

pub fn port_of(ports: &[Port], proto: Proto) -> Option<u16> {
    ports
        .iter()
        .find(|port| port.proto == proto)
        .map(|port| port.port)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub account: u64,
    pub agreement: [u8; 32],
}

pub fn chat_device(device: &identity_contract::Device) -> Option<Device> {
    let person = matches!(device.kind, identity_contract::DeviceKind::Person);
    let entry = (device.entries.iter()).find(|entry| entry.program == chat::PROGRAM)?;
    person.then_some(Device {
        account: device.account,
        agreement: entry.agreement_key,
    })
}

pub fn admitted(exit: &[u8; 32], devices: &[Device]) -> Vec<(Device, Admitted)> {
    let mut admitted: Vec<(Device, Admitted)> = devices
        .iter()
        .filter_map(|device| {
            let shared = exit::shared(exit, &device.agreement).ok()?;
            let name = format!("{}-{}", device.account, exit::hex(&device.agreement[..4]));
            let credential = exit::credential(&shared);
            Some((device.clone(), Admitted { name, credential }))
        })
        .collect();
    admitted.sort_by(|left, right| left.1.cmp(&right.1));
    admitted.dedup_by(|left, right| left.1 == right.1);
    admitted
}

fn unwritten(error: serde_json::Error) -> Error {
    program::wrong_state(error.to_string())
}

async fn keys(ctx: &Ctx) -> Result<Keys, Error> {
    Ok(Keys {
        reality: host::made(ctx, "reality", KEY_BYTES).await?,
        exit: host::made(ctx, "exit", KEY_BYTES).await?,
        hy2: host::made(ctx, "hy2", KEY_BYTES).await?,
    })
}

async fn devices_of(ctx: &Ctx, account: u64) -> Result<Vec<Device>, Error> {
    let mut after = None;
    let mut devices = Vec::new();
    loop {
        let page = host::devices(ctx, account, after).await?;
        devices.extend(page.items.iter().filter_map(chat_device));
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(devices),
        }
    }
}

async fn devices(ctx: &Ctx, group: u64) -> Result<Vec<Device>, Error> {
    let mut after = None;
    let mut devices = Vec::new();
    loop {
        let page = host::members(ctx, group, after).await?;
        for account in page.items {
            devices.extend(devices_of(ctx, account).await?);
        }
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(devices),
        }
    }
}

pub fn sing_box(config: Vec<u8>) -> Resident {
    Resident {
        name: RESIDENT.to_owned(),
        program: SING_BOX,
        args: ["run", "-c", CONFIG].map(String::from).to_vec(),
        files: vec![ResidentFile {
            name: CONFIG.to_owned(),
            bytes: config,
        }],
    }
}

async fn publish(ctx: &Ctx, named: &Named, public: Public, reach: Reach) -> Result<(), Error> {
    let inputs = ctx.sha256(published::inputs(&public, &reach).map_err(unwritten)?);
    let on_chain = host::file(ctx, &named.published()).await?;
    let on_chain = on_chain.map(|bytes| ctx.sha256(bytes));
    let record = host::workdir_read(ctx, PUBLISHED).await?;
    if published::is_current(record.as_deref(), &inputs, on_chain.as_ref()) {
        return Ok(());
    }
    let mut public = public;
    let plain = serde_json::to_vec(&reach).map_err(unwritten)?;
    for phone in &mut public.phones {
        let sealed = host::sealed(ctx, phone.sealed_to.to_vec(), plain.clone()).await?;
        phone.sealed = published::base64(&sealed);
    }
    let bytes = serde_json::to_vec_pretty(&public).map_err(unwritten)?;
    let written = ctx.sha256(bytes.as_slice());
    host::put_file(ctx, &named.published(), bytes).await?;
    let record = published::record(&inputs, &written);
    host::workdir_write(ctx, PUBLISHED, record).await
}

async fn kept(ctx: &Ctx) -> Result<(), Error> {
    let placement = host::placement(ctx).await?;
    let named = Named::of(&placement, host::name_of(ctx, placement.by).await?);
    let read = host::file(ctx, &named.settings()).await?;
    let settings = match read.map(settings::read) {
        Some(Ok(settings)) => settings,
        None => return host::retire(ctx, RESIDENT).await,
        Some(Err(why)) => {
            host::retire(ctx, RESIDENT).await?;
            let why = format!("{}: {why}", named.settings());
            return Err(program::invalid(why));
        }
    };
    let keys = keys(ctx).await?;
    let ports = host::listening(ctx, placement.id).await?;
    let devices = devices(ctx, settings.group).await?;
    let admitted = admitted(&keys.exit, &devices);
    let certificate = certificate(&keys.hy2);
    let reality_private = published::base64_url(&keys.reality);
    let certificate_pem = pem("CERTIFICATE", &certificate.der);
    let key_pem = pem("PRIVATE KEY", &certificate.key_pkcs8);
    let users: Vec<Admitted> = admitted.iter().map(|(_, user)| user.clone()).collect();
    let server = Server {
        reality_private: &reality_private,
        handshake: &settings.handshake,
        tcp: port_of(&ports, Proto::Tcp),
        udp: port_of(&ports, Proto::Udp),
        certificate: &certificate_pem,
        key: &key_pem,
        admitted: &users,
    };
    let config = serde_json::to_vec_pretty(&config(&server)).map_err(unwritten)?;
    host::resident(ctx, sing_box(config)).await?;
    let Some(address) = host::secret(ctx, ADDRESS).await? else {
        return Ok(());
    };
    let reach = Reach {
        address: String::from_utf8_lossy(&address).trim().to_owned(),
        tcp: server.tcp,
        udp: server.udp,
    };
    let devices: Vec<Device> = admitted.into_iter().map(|(device, _)| device).collect();
    let public = public(&named, &settings, &keys, certificate_pem, &devices);
    publish(ctx, &named, public, reach).await
}

impl Awaiting for ExitHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } | Event::Head { .. } => {
                host::hold(&ctx).await?;
                kept(&ctx).await
            }
            Event::Lane { .. }
            | Event::Unfinished { .. }
            | Event::Seeded { .. }
            | Event::Changed { .. }
            | Event::Cut { .. }
            | Event::Unanswered { .. } => Ok(()),
        }
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(ExitHalo);
