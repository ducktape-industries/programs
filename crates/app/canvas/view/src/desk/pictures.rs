//! The pictures a person gives the desk: files let go over its paper, what a paste brought, and what was
//! chosen in `chooser.rs`. Each is read whole before it is put down, and put down once the hand is done
//! with what it is in the middle of.
use model_wire::picture::{self, FORMAT_BYTES};
use view::methods::{FilePick, FileRead, FileRelease, Pasted, Pick, Picked, ReadFile};
use view::picture::picture_size;

use super::*;
use crate::editor::photos::{Photo, Place};

/// A file the host holds for this view until this is let go of.
pub struct Held {
    host: Host,
    picked: Picked,
}

impl Held {
    pub fn each(host: &Host, files: Vec<Picked>) -> Vec<Source> {
        let held = |picked| Held {
            host: host.clone(),
            picked,
        };
        files.into_iter().map(held).map(Source::Computer).collect()
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.host.notify::<FileRelease>(vec![self.picked.file]);
    }
}

/// Where a picture is read from.
pub enum Source {
    Computer(Held),
    Files { path: String, file: BlobId },
}

impl Source {
    fn name(&self) -> String {
        match self {
            Source::Computer(held) => held.picked.name.clone(),
            Source::Files { path, .. } => file_of(path),
        }
    }

    /// As many of its first bytes as `len`, or all it has.
    async fn begins(&self, host: &Host, len: u64) -> Result<Vec<u8>, Error> {
        match self {
            Source::Computer(Held { picked, .. }) => {
                let asked = ReadFile {
                    file: picked.file,
                    offset: 0,
                    len: len.min(picked.size),
                };
                host.ask::<FileRead>(asked).await
            }
            Source::Files { file, .. } => file_reads::range(host, file, 0, len).await,
        }
    }

    /// The picture it is, none where it is not one a canvas takes.
    async fn photo(&self, host: &Host) -> Result<Option<Photo>, Error> {
        let first = self.begins(host, FORMAT_BYTES).await?;
        let Some(format) = picture::format(&first) else {
            return Ok(None);
        };
        let bytes = self.begins(host, u64::MAX).await?;
        let Some((wide, high)) = picture_size(&bytes) else {
            return Ok(None);
        };
        let name = self.name();
        let stem = name.rsplit_once('.').map(|(stem, _)| stem);
        let stem = stem.filter(|stem| !stem.is_empty()).map(str::to_owned);
        Ok(Some(Photo {
            name: stem.unwrap_or(name),
            extension: format.extension(),
            bytes,
            size: [wide as f32, high as f32],
        }))
    }
}

/// What was read of what a person gave, and what is said of the rest.
#[derive(Default)]
struct Read {
    photos: Vec<Photo>,
    untaken: Option<String>,
}

async fn read(host: Host, sources: Vec<Source>) -> Read {
    let mut read = Read::default();
    let mut others = Vec::new();
    for source in &sources {
        match source.photo(&host).await {
            Ok(Some(photo)) => read.photos.push(photo),
            Ok(None) => others.push(source.name()),
            Err(refusal) => {
                let why = design::sentence(&refusal);
                read.untaken = Some(match source {
                    // The app names the file itself.
                    Source::Computer(_) => why,
                    Source::Files { .. } => {
                        say!(file_couldnt_be_read, file = source.name(), why)
                    }
                });
            }
        }
    }
    if !others.is_empty() {
        let files = others.join(", ");
        read.untaken = Some(say!(files_are_no_pictures, files));
    }
    read
}

/// The pictures on their way to a desk, which go with it.
#[derive(Default)]
pub struct Coming {
    reads: Vec<Task<()>>,
    /// How many of them are not read yet.
    unread: usize,
    picking: Option<Task<()>>,
    /// Read, and waiting for the hand to be done.
    photos: Vec<(Vec<Photo>, Place)>,
    /// What is said of what was not taken.
    untaken: Option<String>,
}

impl Desk {
    /// Puts down the pictures that came, once the hand is done with what it is in the middle of.
    pub fn puts_what_came(&mut self, stage: &Stage) {
        if self.editing.is_busy() {
            return;
        }
        for (photos, place) in std::mem::take(&mut self.coming.photos) {
            self.editing.puts(&photos, place, stage);
        }
    }
}

impl Canvas {
    /// `paper`, which takes the files let go over it where they are let go.
    pub fn takes_files(&self, paper: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let edge = cx.global::<Theme>().foreground;
        // The button that brought them comes up first, and only that says where.
        let let_go = cx.listener(|view: &mut Canvas, event: &MouseUpEvent, _, _| {
            let at = view.stage.on_paper(event.position);
            view.let_go_at = Some(view.stage.on_canvas(at));
        });
        let dropped = cx.listener(|view: &mut Canvas, files: &Vec<Picked>, window, cx| {
            view.dropped(files.clone(), window, cx);
        });
        let lit = div()
            .absolute()
            .inset_0()
            .border_2()
            .border_color(edge.opacity(0.))
            .file_drag_over(move |lit| lit.border_color(edge));
        paper
            .capture_any_mouse_up(let_go)
            .on_file_drop(dropped)
            .child(lit)
    }

    fn dropped(&mut self, files: Vec<Picked>, window: &mut Window, cx: &mut Context<Self>) {
        let sources = Held::each(&cx.host(), files);
        if self.desk.is_none() {
            self.opens_the_desk(window, cx);
        }
        let place = self.let_go_at.take().map_or(Place::Seen, Place::At);
        self.gives(sources, place, cx);
    }

    /// Puts down a copied part of a canvas as it was, and else the pictures that were copied.
    pub fn pasted(&mut self, pasted: Result<Pasted, Error>, cx: &mut Context<Self>) {
        let Pasted { files, text } = match pasted {
            Ok(pasted) => pasted,
            Err(refusal) => return self.takes_none(&refusal, cx),
        };
        let sources = Held::each(&cx.host(), files);
        let is_of_a_canvas = self.acts(cx, |desk, stage| desk.editing.paste(&text, stage));
        if is_of_a_canvas == Some(false) {
            self.gives(sources, Place::Seen, cx);
        }
    }

    pub fn picks_on_the_computer(&mut self, place: Place, cx: &mut Context<Self>) {
        let Some(desk) = &mut self.desk else {
            return;
        };
        let multiple = !matches!(place, Place::Instead { .. });
        let picked = cx.host().ask::<FilePick>(Pick { multiple });
        desk.coming.picking = Some(cx.land(
            picked,
            move |view: &mut Canvas, picked, cx| match picked {
                Ok(files) => view.gives(Held::each(&cx.host(), files), place, cx),
                Err(refusal) => view.takes_none(&refusal, cx),
            },
        ));
    }

    /// Reads what a person gave, for the desk to put down at `place`.
    pub fn gives(&mut self, sources: Vec<Source>, place: Place, cx: &mut Context<Self>) {
        let Some(desk) = self.desk.as_mut().filter(|_| !sources.is_empty()) else {
            return;
        };
        let coming = &mut desk.coming;
        if coming.unread == 0 {
            coming.reads.clear();
        }
        coming.unread += 1;
        coming.untaken = None;
        let read = read(cx.host(), sources);
        let read = cx.hear(read, move |view: &mut Canvas, read, cx| {
            view.acts(cx, |desk, _| {
                let coming = &mut desk.coming;
                coming.unread -= 1;
                coming.untaken = read.untaken.or(coming.untaken.take());
                if !read.photos.is_empty() {
                    coming.photos.push((read.photos, place));
                }
            });
        });
        coming.reads.push(read);
        cx.notify();
    }

    fn takes_none(&mut self, refusal: &Error, cx: &mut Context<Self>) {
        if let Some(desk) = &mut self.desk {
            desk.coming.untaken = Some(design::sentence(refusal));
            cx.notify();
        }
    }

    /// What stands over the tools: that a picture is being read, or what was not taken.
    pub fn said_of_pictures(
        &self,
        ladder: &design::Ladder,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let theme = *cx.global::<Theme>();
        let coming = &self.desk.as_ref()?.coming;
        if coming.unread > 0 {
            let reading = design::reading("canvas/picture-coming", say!(reading_picture), &theme);
            return Some(reading.into_any_element());
        }
        let untaken = coming.untaken.clone()?;
        let close = cx.listener(|view: &mut Canvas, _: &ClickEvent, window, cx| {
            view.acts(cx, |desk, _| desk.coming.untaken = None);
            window.focus(PAPER);
        });
        let glyph = design::icon("x", ladder.icon);
        let close = design::icon_button(
            "canvas/untaken-close",
            glyph,
            say!(close),
            ladder,
            &theme,
            close,
        );
        let said = div()
            .id("canvas/untaken")
            .role(Role::Alert)
            .aria_live(view::accesskit::Live::Assertive)
            .occlude()
            .max_w_full()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .pl(design::space::SM)
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .shadow_md()
            .text_type(ladder.secondary)
            .text_color(theme.foreground)
            .child(div().min_w_0().child(untaken))
            .child(close);
        Some(said.into_any_element())
    }
}
