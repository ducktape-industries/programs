//! What a text file an agent writes comes to, where an agent is run from it or every agent is told
//! it: said in the answer to its write, and first what of it does nothing as it stands, since whoever
//! wrote a rule that reaches nobody hears of it nowhere else.
use ::program::{AccountNumber, Error, QueryCtx, invalid};
use store::sizes::Size;

use crate::config::{FENCE, PromptConfig};
use crate::foreseen::NO_PROVIDER;
use crate::{ServerTool, Thinking};

/// A text file as `by` writes it, at the path it stands at past any link it is written through.
pub(crate) struct Written<'a> {
    pub by: AccountNumber,
    pub path: &'a str,
    pub text: &'a str,
}

impl Written<'_> {
    fn runs_its_writer(&self, ctx: &QueryCtx) -> Result<bool, Error> {
        let Some(writer) = crate::agents::harnessed_agent(ctx, self.by)? else {
            return Ok(false);
        };
        if writer.path == self.path {
            return Ok(true);
        }
        let opens_as = files_trait::stat(ctx, &writer.path, None)?;
        Ok(opens_as.is_some_and(|settings| settings.path == self.path))
    }

    // an agent whose settings file stops reading takes no turn, so it could neither mend it nor say so
    pub(crate) fn keeps_its_writer_running(&self, ctx: &QueryCtx) -> Result<(), Error> {
        if !self.runs_its_writer(ctx)? {
            return Ok(());
        }
        match PromptConfig::parse(self.text.as_bytes()) {
            Ok(_) => Ok(()),
            Err(malformed) => Err(invalid(format!(
                "{} is your own settings file, and written so it would stop you: {malformed}. Nothing was written. Its keys are in harness's guide under ## The settings file; how you are to speak and act is plain words below the closing +++, not a key",
                self.path
            ))),
        }
    }

    /// None for a file that is neither an agent's settings nor of the network's context.
    pub(crate) fn comes_to(&self, ctx: &QueryCtx) -> Result<Option<String>, Error> {
        match PromptConfig::parse(self.text.as_bytes()) {
            Ok(settings) => self.run_from(ctx, settings).map(Some),
            Err(malformed) if self.text.starts_with(FENCE) => Ok(Some(format!(
                "An agent run from this file answers nobody, since its settings do not read: {malformed}"
            ))),
            Err(_) => crate::network_context::written(ctx, self.path, self.text),
        }
    }

    // a wish written as words switches nothing on, and a conversation open already is not moved by it
    fn run_from(&self, ctx: &QueryCtx, settings: PromptConfig) -> Result<String, Error> {
        let PromptConfig {
            config, pin, sizes, ..
        } = settings;
        let its_writer = self.runs_its_writer(ctx)?.then_some(self.by);
        let falls_silent = match &pin.provider {
            Some(provider) => crate::models::unlisted(ctx, provider, &config.model),
            None => Some(format!("This file {NO_PROVIDER}")),
        };
        let mut said: Vec<String> = falls_silent.into_iter().collect();
        said.extend(Size::ALL.iter().filter_map(|size| {
            let of = sizes.0.of(*size)?;
            let provider = of.provider.as_ref().or(pin.provider.as_ref())?;
            let model = of.model.as_ref().unwrap_or(&config.model);
            let why = crate::models::unlisted(ctx, provider, model)?;
            Some(format!("For {} work, {why}", size.word()))
        }));
        said.extend(pin.opens_with.iter().filter_map(|path| {
            let why = opens_no_file(ctx, path)?;
            Some(format!(
                "opens_with names {path}, and nothing of it is told: {why}"
            ))
        }));
        said.extend(crate::listening::of_a_file(ctx, its_writer, &config.listen));
        if its_writer.is_some() {
            said.push("You alone are told this file: what every agent here is to keep to goes in the network's rules, as harness's guide shows under ## Rules every agent is told".to_owned());
        }
        said.push(starts_on(
            config.thinking,
            &config.server_tools,
            !sizes.0.is_empty(),
        ));
        said.extend(
            pin.named_tools()
                .map(|named| has_only(named, pin.light.is_some())),
        );
        Ok(said.join(". "))
    }
}

/// Why nothing is read at `path`, where that is so.
pub(crate) fn opens_no_file(ctx: &QueryCtx, path: &str) -> Option<String> {
    match files_trait::file_at(ctx, path, None) {
        Ok(Some(_)) => None,
        Ok(None) => Some("no file is there".to_owned()),
        Err(refused) => Some(crate::calls::refusal(&refused)),
    }
}

fn starts_on(thinking: Option<Thinking>, used: &[ServerTool], names_sizes: bool) -> String {
    let levels: Vec<_> = Thinking::ALL.iter().map(|level| level.word()).collect();
    let thinking = thinking.map_or("not set", Thinking::word);
    let tools: Vec<_> = ServerTool::ALL.iter().map(|tool| tool.word()).collect();
    let used: Vec<_> = used.iter().map(|tool| tool.word()).collect();
    let used = match used.is_empty() {
        true => "not set".to_owned(),
        false => used.join(" and "),
    };
    let models = match names_sizes {
        true => {
            "An agent run from this file starts each new conversation on it, with what sizes has for the size its work is said to be. One open already moves as that is said to be another size, and stays on a model that harness's ChangeModel chose for it"
        }
        false => {
            "An agent run from this file starts each new conversation on it. One open already normally keeps its model until harness's ChangeModel moves it"
        }
    };
    format!(
        "{models}. Coding agents take edits to their coding provider and model on the next turn unless ChangeModel chose for that conversation. Of the keys above the closing +++, thinking (how hard it thinks before it answers: {}, where its model takes a level) is {thinking}, and server_tools (the web: {}) is {used}; the words below switch neither on",
        levels.join(", "),
        tools.join(", ")
    )
}

fn has_only(named: &[String], light: bool) -> String {
    let tools = match named.is_empty() {
        true => "no tool".to_owned(),
        false => format!("the tools {} alone", named.join(", ")),
    };
    match light {
        true => starts_light(&tools),
        false => format!("Its tools line gives it {tools}"),
    }
}

fn starts_light(tools: &str) -> String {
    format!(
        "With light it is told these words, who it is, where it speaks and {tools}, and what it ends its turn on is posted as its answer; the network's context stays unless that context's untold lets it go"
    )
}
