//! What harness learns of each provider's models: the context window a turn learned for an
//! agent's model, kept per provider and model name, and the provider names harness accepts.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::Window;
use crate::state::PROVIDER_WINDOWS;

pub(crate) struct Reach {
    pub provider: String,
    pub name: String,
    pub window: Window,
}

pub(crate) fn lowercase_name(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte)
        })
}

pub(crate) fn window(ctx: &QueryCtx, provider: &str, name: &str) -> Result<Window, Error> {
    let key = (provider.to_owned(), name.to_owned());
    Ok(PROVIDER_WINDOWS.get(ctx, &key)?.unwrap_or(Window::Unasked))
}

pub(crate) fn forget_unreported(ctx: &ExecCtx) -> Result<(), Error> {
    for (key, window) in PROVIDER_WINDOWS.all(ctx)? {
        if window == Window::Unreported {
            PROVIDER_WINDOWS.remove(ctx, &key);
        }
    }
    Ok(())
}

pub(crate) fn learned(ctx: &ExecCtx, reach: &Reach, window: Window) {
    let key = (reach.provider.clone(), reach.name.clone());
    PROVIDER_WINDOWS.put(ctx, &key, &window);
}
