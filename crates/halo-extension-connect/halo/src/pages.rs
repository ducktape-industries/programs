//! The two pages a person passes in their browser: the name the product takes here, asked again as a
//! choice where several of their accounts share it, then the number to compare with the request in
//! their app, which goes on by itself once they answered it there.
use design::{Color, DARK, LIGHT, Palette, height, spacing, type_scale};

use crate::oauth::sent_back;
use crate::wire::{Answer, Asked, escaped};

pub(crate) struct Words {
    language: &'static str,
    connect: (&'static str, &'static str),
    name: &'static str,
    several: &'static str,
    go: &'static str,
    approve: &'static str,
    same: &'static str,
    itself: &'static str,
    approved: &'static str,
    stopped: &'static str,
    again: &'static str,
}

const ENGLISH: Words = Words {
    language: "en",
    connect: ("Connect ", ""),
    name: "Its name here",
    several: "Several of your accounts have this name. Choose the one it goes on with.",
    go: "Connect",
    approve: "Approve it in your ducktape app",
    same: "Approve only if the request there shows this same number.",
    itself: "This page then goes on by itself.",
    approved: "I approved it, go on",
    stopped: "This did not connect",
    again: "Start again from the product you are connecting.",
};

const KOREAN: Words = Words {
    language: "ko",
    connect: ("", " 연결"),
    name: "여기서 쓸 이름",
    several: "이름이 같은 계정이 여럿입니다. 이어서 쓸 계정을 고르세요.",
    go: "연결",
    approve: "ducktape 앱에서 승인하세요",
    same: "앱에 뜬 요청에 같은 숫자가 보일 때만 승인하세요.",
    itself: "승인하면 저절로 넘어갑니다.",
    approved: "승인했으니 계속하기",
    stopped: "연결하지 못했습니다",
    again: "연결하려던 제품에서 다시 시작하세요.",
};

impl Words {
    pub(crate) fn of(door: &Asked) -> &'static Words {
        let offered = [KOREAN.language];
        match abi::locale::pick(&door.languages(), ENGLISH.language, &offered) {
            "ko" => &KOREAN,
            _ => &ENGLISH,
        }
    }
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

fn sizes(title: f64, body: f64, small: f64, control: f64) -> String {
    format!("--title:{title}px;--body:{body}px;--small:{small}px;--control:{control}px;")
}

fn style() -> String {
    let (light, dark) = (colours(&LIGHT), colours(&DARK));
    let pointer = sizes(
        type_scale::TITLE,
        type_scale::BODY,
        type_scale::SECONDARY,
        height::CONTROL,
    );
    let touch = sizes(
        type_scale::touch::TITLE,
        type_scale::touch::BODY,
        type_scale::touch::SECONDARY,
        height::touch::CONTROL,
    );
    let (pad, gap, near) = (spacing::BLOCK, spacing::MD, spacing::XS);
    format!(
        ":root{{color-scheme:light dark;{light}{pointer}}}\
         @media(prefers-color-scheme:dark){{:root{{{dark}}}}}\
         @media(pointer:coarse){{:root{{{touch}}}}}\
         body{{margin:0 auto;max-width:600px;padding:{pad}px;background:var(--ground);color:var(--ink);font:var(--body)/1.4 system-ui,sans-serif}}\
         h1{{margin:0 0 {gap}px;font-size:var(--title);font-weight:500}}\
         h1 small,label,p{{color:var(--muted);font-size:var(--small);font-weight:400}}\
         h1 small{{margin-left:{near}px}}\
         label{{display:block;margin-bottom:{near}px}}\
         input,button{{box-sizing:border-box;height:var(--control);border:1px solid var(--line);border-radius:0;padding:0 {gap}px;font:inherit}}\
         input{{display:block;width:100%;margin-bottom:{gap}px;background:var(--ground);color:var(--ink)}}\
         button{{border:0;background:var(--primary);color:var(--on-primary);font-weight:500}}\
         button.one{{display:block;width:100%;margin-top:{near}px;border:1px solid var(--line);background:var(--ground);color:var(--ink);text-align:left}}\
         output{{display:block;font-size:40px;font-weight:500}}\
         p{{margin:{near}px 0 0}}a{{color:var(--ink)}}"
    )
}

fn page(words: &Words, status: u16, title: &str, body: &str) -> Answer {
    let (language, style) = (words.language, style());
    let html = format!(
        "<!doctype html><html lang=\"{language}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title><style>{style}</style></head><body>{body}</body></html>"
    );
    Answer::html(status, html).with("cache-control", "no-store")
}

pub(crate) fn stopped(words: &Words, why: &str) -> Answer {
    let title = words.stopped;
    let body = format!(
        "<h1>{title}</h1><p>{}</p><!-- {} -->",
        words.again,
        escaped(why)
    );
    page(words, 400, title, &body)
}

fn form(words: &Words, base: &str, shown: &Naming, asks: &str) -> Answer {
    let (before, after) = words.connect;
    let product = escaped(shown.product);
    let title = format!("{before}{product}{after}");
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
    page(words, 200, &title, &body)
}

pub(crate) fn naming(words: &Words, base: &str, shown: &Naming) -> Answer {
    let asks = format!(
        "<label for=\"name\">{name}</label>\
         <input id=\"name\" name=\"name\" value=\"{product}\" required>\
         <button>{go}</button>",
        name = words.name,
        product = escaped(shown.product),
        go = words.go,
    );
    form(words, base, shown, &asks)
}

pub(crate) fn choosing(
    words: &Words,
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
    form(
        words,
        base,
        shown,
        &format!("<p>{}</p>{ones}", words.several),
    )
}

const GOES_ON: &str = "\
const go=document.getElementById('go'),itself=document.getElementById('itself');\
const by=(self)=>{go.hidden=self;itself.hidden=!self};\
const ask=async()=>{const told=await fetch(go.dataset.standing,{cache:'no-store'});\
if(!(await told.json()).waiting)location.replace(go.href)};\
const heard=()=>ask().catch(()=>by(false));\
const blocks=new WebSocket(location.origin.replace(/^http/,'ws')+go.dataset.changes);\
blocks.onopen=()=>{by(true);heard()};blocks.onmessage=heard;blocks.onclose=()=>by(false);";

pub(crate) fn waiting(words: &Words, base: &str, asked: &Waiting, confirm: &str) -> Answer {
    let id = asked.request.to_string();
    let next = [
        ("request", id.as_str()),
        ("code", asked.code),
        ("state", asked.state),
        ("client_id", asked.client),
        ("redirect_uri", asked.redirect_uri),
    ];
    let next = sent_back(&format!("{base}/authorize/continue"), &next);
    let title = words.approve;
    let body = format!(
        "<h1>{title}</h1><output>{confirm}</output>\
         <p>{same} <span id=\"itself\" hidden>{itself}</span></p>\
         <p><a id=\"go\" href=\"{next}\" data-standing=\"{base}/authorize/standing?request={id}\" data-changes=\"/v1/changes/{program}?keys\">{approved}</a></p>\
         <script>{GOES_ON}</script>",
        same = words.same,
        itself = words.itself,
        next = escaped(&next),
        base = escaped(base),
        program = connect::PROGRAM,
        approved = words.approved,
    );
    page(words, 200, title, &body)
}
