//! The canvases' files, read as files hold them and written as they are edited: each step of a
//! `store` carried out, and what comes of it told back to it.
use super::*;
use crate::store::{Command, Holding, Input, Unread, Written};

/// A canvas's file as it is here, and the read and the write that are out for it.
#[derive(Default)]
pub struct Held {
    pub store: Store,
    sent: Option<Sent>,
    _read: Option<Task<()>>,
    _write: Option<Task<()>>,
}

/// The document a save put, as the chunks the node took it as: a file of those is that document.
#[derive(Clone)]
struct Sent {
    chunks: Vec<BlobId>,
    document: Document,
}

/// What is known of a file before it is read again.
#[derive(Default)]
struct Known {
    found: Option<Found>,
    sent: Option<Sent>,
}

/// What somebody looking at a canvas is shown of its file.
#[derive(PartialEq)]
struct Told {
    turn: u64,
    holding: Holding,
    kept: Option<String>,
}

impl Told {
    fn of(store: &Store, file: &str) -> Told {
        Told {
            turn: store.turn(),
            holding: store.holding().clone(),
            kept: store.kept().map(|kept| said(kept, file)),
        }
    }
}

impl Held {
    fn known(&self) -> Known {
        Known {
            found: self.store.known().cloned(),
            sent: self.sent.clone(),
        }
    }
}

impl Canvas {
    pub fn on_screen(&self) -> Option<&Store> {
        self.files.get(&self.path).map(|held| &held.store)
    }

    pub fn try_again(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<String> = self.files.keys().cloned().collect();
        for path in paths {
            self.step(&path, Input::Again, cx);
        }
    }

    pub fn step(&mut self, path: &str, input: Input, cx: &mut Context<Self>) {
        let file = file_of(path);
        let store = &mut self.files.entry(path.to_owned()).or_default().store;
        let before = Told::of(store, &file);
        let commands = store.step(input);
        let after = Told::of(store, &file);
        self.run(path, commands, cx);
        if path != self.path {
            return self.forgets(path);
        }
        if before != after {
            let is_drawn_anew = before.turn != after.turn || before.holding != after.holding;
            if is_drawn_anew {
                self.shows_anew(cx);
            }
            cx.notify();
        }
    }

    /// Lets go of a file nobody looks at once all that was edited of it is saved.
    pub fn forgets(&mut self, path: &str) {
        if (self.files.get(path)).is_some_and(|held| held.store.is_saved()) {
            self.files.remove(path);
        }
    }

    fn run(&mut self, path: &str, commands: Vec<Command>, cx: &mut Context<Self>) {
        for command in commands {
            match command {
                Command::Read => self.read(path, cx),
                Command::Write {
                    write,
                    document,
                    over,
                } => self.write(path, write, document, over, cx),
            }
        }
    }

    fn read(&mut self, path: &str, cx: &mut Context<Self>) {
        let named = path.to_owned();
        let asked = named.clone();
        let task = cx.keep(
            move |view: &mut Canvas, reading| {
                let known = view.files.get(&asked).map(Held::known);
                read_file(reading.host(), asked.clone(), known.unwrap_or_default())
            },
            move |view: &mut Canvas, found, cx| {
                let read = match found {
                    Ok(Some(found)) => Ok(found),
                    Ok(None) => Err(Unread::NoDocument),
                    Err(refusal) => Err(Unread::Failed(design::sentence(&refusal))),
                };
                view.step(&named, Input::Read(read), cx);
            },
        );
        if let Some(held) = self.files.get_mut(path) {
            held._read = Some(task);
        }
    }

    fn write(
        &mut self,
        path: &str,
        write: u64,
        document: Document,
        over: Option<BlobId>,
        cx: &mut Context<Self>,
    ) {
        let named = path.to_owned();
        let taking = take(cx.host(), named.clone(), document.clone());
        let task = cx.land(taking, move |view: &mut Canvas, taken, cx| {
            let why = match taken {
                Ok(Some((size, chunks))) => {
                    if let Some(held) = view.files.get_mut(&named) {
                        let chunks = chunks.clone();
                        held.sent = Some(Sent { chunks, document });
                    }
                    return view.save(&named, write, (size, chunks), over, cx);
                }
                Ok(None) => say!(node_took_none_of_it).to_owned(),
                Err(refusal) => design::sentence(&refusal),
            };
            let written = Written::Unsent(why);
            view.step(&named, Input::Written { write, written }, cx);
        });
        self.writes(path, task);
    }

    fn save(
        &mut self,
        path: &str,
        write: u64,
        content: (u64, Vec<BlobId>),
        over: Option<BlobId>,
        cx: &mut Context<Self>,
    ) {
        let named = path.to_owned();
        let saving = save_file(cx.host(), named.clone(), content, over);
        let task = cx.land(saving, move |view: &mut Canvas, written, cx| {
            let unsent = |refusal| Written::Unsent(design::sentence(&refusal));
            let written = written.unwrap_or_else(unsent);
            view.step(&named, Input::Written { write, written }, cx);
        });
        self.writes(path, task);
    }

    fn writes(&mut self, path: &str, task: Task<()>) {
        if let Some(held) = self.files.get_mut(path) {
            held._write = Some(task);
        }
    }
}

/// What files hold at `path`, or none where that is no canvas document.
async fn read_file(host: Host, path: String, known: Known) -> Result<Option<Found>, Error> {
    let stands = file_reads::stands(&host, &path).await?;
    let object = match stands.map(|entry| entry.node) {
        None => return Ok(Some(Found::default())),
        Some(Node::File { file, .. }) => file,
        Some(_) => return Ok(None),
    };
    let found = known.found.unwrap_or_default();
    if found.object == Some(object) {
        return Ok(Some(found));
    }
    let held = file_reads::whole(&host, &object).await?;
    let chunks = held.blobs();
    let sent = known.sent.filter(|sent| sent.chunks == chunks);
    let document = match sent {
        Some(sent) => sent.document,
        None => {
            let file = file_reads::within(&host, &held, 0, held.size).await?;
            let Ok(document) = Document::read(&file, &found.document) else {
                return Ok(None);
            };
            document
        }
    };
    Ok(Some(Found {
        object: Some(object),
        document,
    }))
}

async fn take(
    host: Host,
    path: String,
    document: Document,
) -> Result<Option<(u64, Vec<BlobId>)>, Error> {
    let bytes = (document.write())
        .map_err(|_| view::host::malformed(say!(path_document_did_not_encode, path)))?;
    let blobs = (bytes.chunks(BLOB_SIZE as usize))
        .map(|chunk| NewBlob {
            kind: BLOB_KIND.into(),
            body: BlobBody::Bytes(chunk.to_vec()),
        })
        .collect();
    let mut putting = host.subscribe::<OpPut>(PutBlobs { blobs });
    let chunks = loop {
        match putting.next().await {
            Some(Ok(Putting::Held(chunks))) => break chunks,
            Some(Ok(Putting::Sent(_))) => {}
            Some(Err(refusal)) => return Err(refusal),
            None => return Ok(None),
        }
    };
    let chunks = chunks.into_iter().map(BlobId::Sha256).collect();
    Ok(Some((bytes.len() as u64, chunks)))
}

async fn commit(
    host: &Host,
    base: Option<Snapshot>,
    message: String,
    changes: Vec<Change>,
) -> Written {
    let commit = files_trait::act::Commit(Commit {
        base,
        message,
        changes,
    });
    match host.act(commit).await {
        Ended::Applied(_) => Written::Landed,
        Ended::Refused(refusal) if refusal.code == "stale" => Written::Overtaken,
        Ended::Refused(refusal) => Written::Refused(design::sentence(&refusal)),
        Ended::Lost => Written::Lost,
        Ended::Unsent(refusal) => Written::Unsent(design::sentence(&refusal)),
        Ended::Unknown => Written::Unknown,
    }
}

async fn save_file(
    host: Host,
    path: String,
    (size, blobs): (u64, Vec<BlobId>),
    over: Option<BlobId>,
) -> Result<Written, Error> {
    let stat = files_trait::ask::Stat {
        path: path.clone(),
        at: None,
    };
    let stood = host.query(stat).await?;
    let (stands, exec, meta) = match stood.entry {
        Some(entry) => match entry.node {
            Node::File { file, exec, .. } => (Some(file), exec, entry.meta),
            _ => return Ok(Written::Overtaken),
        },
        None => (None, false, BTreeMap::new()),
    };
    if stands != over {
        return Ok(Written::Overtaken);
    }
    let message = say!(canvas_path, path);
    let put = Change::Put {
        path,
        exec,
        meta,
        size,
        blobs,
    };
    Ok(commit(&host, stood.snapshot, message, vec![put]).await)
}
