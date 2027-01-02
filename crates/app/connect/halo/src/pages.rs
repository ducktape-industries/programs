//! The two pages a person passes in their browser: the name the product takes here, asked again as a
//! choice where several of their accounts share it and as it stands while another request is ahead of
//! it, then the number to compare with the request in their app, which goes on by itself once they
//! answered it there.
use design::sentence::{Speech, spoken};
use design::type_scale;
use design::{Color, DARK, LIGHT, Palette, height, spacing};

use crate::oauth::sent_back;
use crate::sentences::PACK;
use crate::wire::{Answer, Asked, encoded, escaped};

/// The language of the pages a browser asks for: the first it reads that they are written in, else English.
pub(crate) fn language(door: &Asked) -> &'static str {
    PACK.speech(&door.languages()).spoken().language()
}

pub(crate) struct Naming<'a> {
    pub(crate) product: &'a str,
    pub(crate) host: &'a str,
    pub(crate) carried: &'a [(&'a str, &'a str)],
}

pub(crate) struct Waiting<'a> {
    pub(crate) request: u64,
    pub(crate) code: &'a str,
    pub(crate) state: &'a str,
    pub(crate) client: &'a str,
    pub(crate) redirect_uri: &'a str,
}

fn colour([red, green, blue, _]: Color) -> String {
    let part = |part: f32| (part * 255.).round() as u8;
    format!("#{:02x}{:02x}{:02x}", part(red), part(green), part(blue))
}

fn colours(palette: &Palette) -> String {
    let named = [
        ("ground", palette.background),
        ("ink", palette.foreground),
        ("muted", palette.muted),
        ("line", palette.border_strong),
        ("primary", palette.primary),
        ("on-primary", palette.primary_foreground),
    ];
    named
        .into_iter()
        .map(|(name, value)| format!("--{name}:{};", colour(value)))
        .collect()
}

fn style() -> String {
    let (light, dark) = (colours(&LIGHT), colours(&DARK));
    let fonts = type_scale::browser_css();
    let (pointer, touch) = (height::CONTROL, height::touch::CONTROL);
    let (pad, gap, near) = (spacing::BLOCK, spacing::MD, spacing::XS);
    format!(
        "{fonts}:root{{color-scheme:light dark;{light}--control:{pointer}px}}\
         @media(prefers-color-scheme:dark){{:root{{{dark}}}}}\
         @media(pointer:coarse){{:root{{--control:{touch}px}}}}\
         body{{margin:0 auto;max-width:600px;padding:{pad}px;background:var(--ground);color:var(--ink);font:var(--type-body) system-ui,sans-serif}}\
         h1{{margin:0 0 {gap}px;font:500 var(--type-heading) system-ui,sans-serif}}\
         h1 small,label,p{{color:var(--muted);font:var(--type-secondary) system-ui,sans-serif}}\
         h1 small{{margin-left:{near}px}}\
         label{{display:block;margin-bottom:{near}px}}\
         input,button{{box-sizing:border-box;height:var(--control);border:1px solid var(--line);border-radius:0;padding:0 {gap}px;font:inherit}}\
         input{{display:block;width:100%;margin-bottom:{gap}px;background:var(--ground);color:var(--ink)}}\
         button{{border:0;background:var(--primary);color:var(--on-primary);font-weight:500}}\
         button.one{{display:block;width:100%;margin-top:{near}px;border:1px solid var(--line);background:var(--ground);color:var(--ink);text-align:left}}\
         output{{display:block;font:500 var(--type-large) system-ui,sans-serif}}\
         p{{margin:{near}px 0 0}}a{{color:var(--ink)}}"
    )
}

const LANDING_FAVICON: &str = include_str!("favicon.svg");

fn page(status: u16, title: &str, body: &str) -> Answer {
    let (language, style) = (spoken().language(), style());
    let icon = encoded(LANDING_FAVICON);
    let html = format!(
        "<!doctype html><html lang=\"{language}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title><link rel=\"icon\" href=\"data:image/svg+xml,{icon}\"><style>{style}</style></head><body>{body}</body></html>"
    );
    Answer::html(status, html).with("cache-control", "no-store")
}

pub(crate) fn stopped(language: &str, why: &str) -> Answer {
    Speech::brought(language).saying(|| {
        let title = say!(did_not_connect);
        let again = say!(start_again_from_the_product);
        let why = escaped(why);
        page(
            400,
            title,
            &format!("<h1>{title}</h1><p>{again}</p><!-- {why} -->"),
        )
    })
}

fn form(base: &str, shown: &Naming, asks: &str) -> Answer {
    let title = say!(connect_product, product = escaped(shown.product));
    let carried: String = shown
        .carried
        .iter()
        .map(|(name, value)| {
            let value = escaped(value);
            format!("<input type=\"hidden\" name=\"{name}\" value=\"{value}\">")
        })
        .collect();
    let body = format!(
        "<h1>{title}<small>{host}</small></h1>\
         <form method=\"post\" action=\"{action}\">{carried}{asks}</form>",
        host = escaped(shown.host),
        action = escaped(&format!("{base}/authorize")),
    );
    page(200, &title, &body)
}

pub(crate) fn naming(language: &str, base: &str, shown: &Naming) -> Answer {
    Speech::brought(language).saying(|| {
        let asks = format!(
            "<label for=\"name\">{name}</label>\
             <input id=\"name\" name=\"name\" value=\"{product}\" required>\
             <button>{go}</button>",
            name = say!(its_name_here),
            product = escaped(shown.product),
            go = say!(connect),
        );
        form(base, shown, &asks)
    })
}

pub(crate) fn choosing(
    language: &str,
    base: &str,
    shown: &Naming,
    name: &str,
    accounts: &[u64],
) -> Answer {
    let name = escaped(name);
    let ones: String = accounts
        .iter()
        .map(|account| {
            format!(
                "<button class=\"one\" name=\"account\" value=\"{account}\">{name} #{account}</button>"
            )
        })
        .collect();
    Speech::brought(language).saying(|| {
        let several = say!(several_have_this_name);
        form(base, shown, &format!("<p>{several}</p>{ones}"))
    })
}

/// What is ahead of the request a page would make.
pub(crate) enum Ahead {
    /// Another one waits for its person's answer.
    Waits,
    /// Another page is being taken right now, this very one where it was sent twice.
    Lands,
}

pub(crate) fn again(language: &str, base: &str, shown: &Naming, ahead: Ahead) -> Answer {
    Speech::brought(language).saying(|| {
        let asks = format!(
            "<p>{another}</p><button>{go}</button>",
            another = match ahead {
                Ahead::Waits => say!(another_request_waits),
                Ahead::Lands => say!(another_request_is_sent),
            },
            go = say!(connect),
        );
        form(base, shown, &asks)
    })
}

const GOES_ON: &str = "\
const go=document.getElementById('go'),itself=document.getElementById('itself');\
const by=(self)=>{go.hidden=self;itself.hidden=!self};\
const ask=async()=>{const told=await fetch(go.dataset.standing,{cache:'no-store'});\
if(!(await told.json()).waiting)location.replace(go.href)};\
const heard=()=>ask().catch(()=>by(false));\
const blocks=new WebSocket(location.origin.replace(/^http/,'ws')+go.dataset.heads);\
blocks.onopen=()=>{by(true);heard()};blocks.onmessage=heard;blocks.onclose=()=>by(false);";

pub(crate) fn waiting(language: &str, base: &str, asked: &Waiting, confirm: &str) -> Answer {
    let id = asked.request.to_string();
    let next = [
        ("request", id.as_str()),
        ("code", asked.code),
        ("state", asked.state),
        ("client_id", asked.client),
        ("redirect_uri", asked.redirect_uri),
    ];
    let next = sent_back(&format!("{base}/authorize/continue"), &next);
    Speech::brought(language).saying(|| {
        let title = say!(approve_in_your_app);
        let body = format!(
            "<h1>{title}</h1><output>{confirm}</output>\
             <p>{same} <span id=\"itself\" hidden>{itself}</span></p>\
             <p><a id=\"go\" href=\"{next}\" data-standing=\"{base}/authorize/standing?request={id}\" data-heads=\"/v1/heads\">{approved}</a></p>\
             <script>{GOES_ON}</script>",
            same = say!(approve_only_the_same_number),
            itself = say!(goes_on_by_itself),
            next = escaped(&next),
            base = escaped(base),
            approved = say!(approved_go_on),
        );
        page(200, title, &body)
    })
}
