//! What a text file an agent writes comes to, where an agent is run from it or every agent is told
//! it: said in the answer to its write, and first what of it does nothing as it stands, since whoever
//! wrote a rule that reaches nobody hears of it nowhere else.
use ::program::{AccountNumber, Error, QueryCtx, invalid};

use crate::config::{FENCE, PromptConfig};
use crate::foreseen::NO_PROVIDER;
use crate::tools::Tool;
use crate::tools::files::{Edit, Write};
use crate::{ServerTool, Thinking};

/// A text file as `by` writes it: the path it names, and the one the file stands at past any link.
pub(crate) struct Written<'a> {
    pub by: AccountNumber,
    pub named: &'a str,
    pub path: &'a str,
    pub text: &'a str,
}

impl Written<'_> {
    fn runs_its_writer(&self, ctx: &QueryCtx) -> Result<bool, Error> {
        let writer = crate::agents::harnessed_agent(ctx, self.by)?;
        Ok(writer.is_some_and(|agent| agent.path == self.named || agent.path == self.path))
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
                self.named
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
        let PromptConfig { config, pin, .. } = settings;
        let its_writer = self.runs_its_writer(ctx)?.then_some(self.by);
        let falls_silent = match &pin.provider {
            Some(provider) => crate::models::unlisted(ctx, provider, &config.model),
            None => Some(format!("This file {NO_PROVIDER}")),
        };
        let mut said: Vec<String> = falls_silent.into_iter().collect();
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
        said.push(starts_on(config.thinking, &config.server_tools));
        said.extend(
            pin.named_tools()
                .map(|named| has_only(named, pin.light.is_some())),
        );
        Ok(said.join(". "))
    }
}

/// The file that says what a text the tool `name` writes comes to, beside the text itself: a frame
/// takes it before it runs the call, since the copy harness has is what agents were last told from.
pub(crate) fn judged_by(ctx: &QueryCtx, name: &str) -> Result<Option<String>, Error> {
    match [Write::NAME, Edit::NAME].contains(&name) {
        true => crate::network_context::manifest(ctx),
        false => Ok(None),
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

fn starts_on(thinking: Option<Thinking>, used: &[ServerTool]) -> String {
    let levels: Vec<_> = Thinking::ALL.iter().map(|level| level.word()).collect();
    let thinking = thinking.map_or("not set", Thinking::word);
    let tools: Vec<_> = ServerTool::ALL.iter().map(|tool| tool.word()).collect();
    let used: Vec<_> = used.iter().map(|tool| tool.word()).collect();
    let used = match used.is_empty() {
        true => "not set".to_owned(),
        false => used.join(" and "),
    };
    format!(
        "An agent run from this file starts each new conversation on it. One open already keeps its model until harness's ChangeModel moves it. Of the keys above the closing +++, thinking (how hard it thinks before it answers: {}, where its model takes a level) is {thinking}, and server_tools (the web: {}) is {used}; the words below switch neither on",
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
