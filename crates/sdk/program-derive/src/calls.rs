//! `calls!()`: what a program calls, from its own Cargo.toml: each dependency on a contract crate
//! (its package is named `<program>-contract`) is a program it speaks to, and each on a role's crate
//! (`<role>-role`) is whichever program fills that role. A call the program's own contract makes is the
//! program's too, so what that contract links the program links as well.
//! `asks!()` answers the traits it asks by the same way, each a dependency on a `<trait>-trait` crate,
//! and `calls!()` names the program at each one's role among those it speaks to. `asks!(files: 2)` asks
//! by `files` from its second version on, for a program that can do nothing with one that speaks less.
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::{Span, TokenStream as Tokens};
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream, Parser as _};
use syn::punctuated::Punctuated;
use syn::{Error, Ident, LitInt, Token};
use toml::{Table, Value};

const TRAIT: &str = "-trait";

/// The kinds of crates a program asks by, each by how their packages' names end.
const CALLED: &[&str] = &["-contract", "-role"];
const ASKED: &[&str] = &[TRAIT];

pub fn expand(input: Tokens) -> syn::Result<Tokens> {
    let asked = of_the_manifest(|home| said(home, ASKED))?;
    let says_what_it_asks = (!asked.is_empty()).then(|| {
        quote!(const {
            ::core::assert!(
                !<Self as ::program::Program>::ASKS.is_empty(),
                "its Cargo.toml links a trait: say const ASKS = program::asks!()"
            )
        };)
    });
    if !input.is_empty() {
        let why = "it takes nothing: it reads the crate's Cargo.toml";
        return Err(Error::new_spanned(input, why));
    }
    let linked = of_the_manifest(|home| said(home, CALLED))?;
    let called = linked
        .iter()
        .map(|linked| quote!(::program::schema::called::<::#linked::Contract>()));
    let asked = asked
        .iter()
        .map(|linked| quote!(::program::schema::asked::<::#linked::Op>()));
    Ok(quote! {{
        #says_what_it_asks
        ::program::schema::calls::<Self>(::std::vec![#(#called),*], ::std::vec![#(#asked),*])
    }})
}

/// A trait asked by from one of its versions on: `files: 2`.
struct Since {
    of: Ident,
    version: LitInt,
}

impl Parse for Since {
    fn parse(input: ParseStream) -> syn::Result<Since> {
        let of = input.parse()?;
        input.parse::<Token![:]>()?;
        let version = input.parse()?;
        Ok(Since { of, version })
    }
}

pub fn asked(input: Tokens) -> syn::Result<Tokens> {
    let linked = of_the_manifest(|home| said(home, ASKED))?;
    asked_of(&linked, input)
}

fn asked_of(linked: &[Ident], input: Tokens) -> syn::Result<Tokens> {
    let named = Punctuated::<Since, Token![,]>::parse_terminated.parse2(input)?;
    let is_of = |since: &Since, linked: &Ident| *linked == format_ident!("{}_trait", since.of);
    let unlinked = (named.iter()).find(|since| !linked.iter().any(|linked| is_of(since, linked)));
    if let Some(Since { of, .. }) = unlinked {
        let why = format!("its Cargo.toml links no {of}{TRAIT}");
        return Err(Error::new_spanned(of, why));
    }
    let asked = linked.iter().map(|linked| {
        let since = named.iter().find(|since| is_of(since, linked));
        match since.map(|since| &since.version) {
            Some(version) => quote!(::program::within::asks_from::<::#linked::Op>(#version)),
            None => quote!(::program::within::asks::<::#linked::Op>()),
        }
    });
    Ok(quote!(&[#(#asked),*]))
}

fn of_the_manifest(
    linked: impl Fn(&Path) -> Result<BTreeMap<String, String>, String>,
) -> syn::Result<Vec<Ident>> {
    let home = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from);
    let linked = home
        .ok_or_else(|| "cargo set no CARGO_MANIFEST_DIR".to_owned())
        .and_then(|home| linked(&home))
        .map_err(|why| Error::new(Span::call_site(), why))?;
    let named = |linked: &String| format_ident!("{}", linked.replace('-', "_"));
    Ok(linked.keys().map(named).collect())
}

// What the program in `home` links of some kinds, each one its own contract links among them. That
// contract is in the program's folder, or beside it where the program is an extension's chain crate.
fn said(home: &Path, kinds: &[&str]) -> Result<BTreeMap<String, String>, String> {
    let linked = crates(home, kinds)?;
    for own in [home.join("contract"), home.join("../contract")] {
        if !own.join("Cargo.toml").is_file() {
            continue;
        }
        let unsaid = crates(&own, kinds)?
            .into_values()
            .find(|package| !linked.values().any(|linked| linked == package));
        if let Some(package) = unsaid {
            return Err(format!(
                "{} links {package}, and what it asks there this program calls: link {package} in {} too",
                own.join("Cargo.toml").display(),
                home.join("Cargo.toml").display()
            ));
        }
    }
    Ok(linked)
}

// The crates of some kinds `home`'s manifest links: the name its code calls each, and its package.
fn crates(home: &Path, kinds: &[&str]) -> Result<BTreeMap<String, String>, String> {
    let manifest = read(&home.join("Cargo.toml"))?;
    let targets = manifest.get("target").and_then(Value::as_table);
    let dependencies = targets
        .into_iter()
        .flat_map(|targets| targets.values())
        .chain([&Value::Table(manifest.clone())])
        .filter_map(|section| section.get("dependencies")?.as_table().cloned())
        .collect::<Vec<Table>>();
    let shared = shared(home)?;
    let package = |name: &String, spec: &Value| {
        let inherited = spec.get("workspace").and_then(Value::as_bool) == Some(true);
        let spec = match inherited {
            true => shared.get(name),
            false => Some(spec),
        };
        let named = spec.and_then(|spec| spec.get("package")?.as_str());
        named.unwrap_or(name).to_owned()
    };
    let is_one = |package: &str| kinds.iter().any(|kind| package.ends_with(kind));
    Ok(dependencies
        .iter()
        .flatten()
        .map(|(name, spec)| (name.clone(), package(name, spec)))
        .filter(|(_, package)| is_one(package))
        .collect())
}

// `[workspace.dependencies]` of the workspace `home` is in.
fn shared(home: &Path) -> Result<Table, String> {
    for folder in home.ancestors() {
        let manifest = folder.join("Cargo.toml");
        if !manifest.is_file() {
            continue;
        }
        if let Some(workspace) = read(&manifest)?.get("workspace") {
            let listed = workspace.get("dependencies").and_then(Value::as_table);
            return Ok(listed.cloned().unwrap_or_default());
        }
    }
    Ok(Table::new())
}

fn read(manifest: &Path) -> Result<Table, String> {
    let at = |why: String| format!("{}: {why}", manifest.display());
    let text = fs::read_to_string(manifest).map_err(|why| at(why.to_string()))?;
    text.parse()
        .map_err(|why: toml::de::Error| at(why.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_calls_each_contract_and_role_its_manifest_links_by_the_name_its_code_does() {
        let root = tempfile::tempdir().unwrap();
        let workspace = r#"
            [workspace.dependencies]
            chat-contract = { git = "duck://a-00000000/forge/programs", rev = "0" }
            who = { package = "identity-contract", path = "identity/contract" }
            store = { path = "store" }
        "#;
        fs::write(root.path().join("Cargo.toml"), workspace).unwrap();
        let home = root.path().join("app/poll");
        fs::create_dir_all(&home).unwrap();
        let manifest = r#"
            [package]
            name = "poll"
            [dependencies]
            poll-contract = { path = "contract" }
            chat-contract = { workspace = true }
            who.workspace = true
            store = { workspace = true }
            programs-role = { path = "../../roles/programs" }
            model-contract = { package = "halo-extension-model-contract", path = "../model/contract" }
            [dev-dependencies]
            files-contract = { path = "../files/contract" }
            [target.'cfg(unix)'.dependencies]
            task-contract = { path = "../task/contract" }
        "#;
        fs::write(home.join("Cargo.toml"), manifest).unwrap();
        let linked: Vec<String> = crates(&home, CALLED).unwrap().into_keys().collect();
        let all = [
            "chat-contract",
            "model-contract",
            "poll-contract",
            "programs-role",
            "task-contract",
            "who",
        ];
        assert_eq!(linked, all);
    }

    #[test]
    fn a_trait_is_asked_by_from_the_version_named_and_only_where_it_is_linked() {
        let linked = [format_ident!("files_trait"), format_ident!("model_trait")];
        let asked = asked_of(&linked, quote!(files: 2)).unwrap();
        let from = quote!(&[
            ::program::within::asks_from::<::files_trait::Op>(2),
            ::program::within::asks::<::model_trait::Op>()
        ]);
        assert_eq!(asked.to_string(), from.to_string());
        let refused = asked_of(&linked, quote!(chat: 2)).unwrap_err();
        assert!(refused.to_string().contains("chat-trait"), "{refused}");
    }

    #[test]
    fn what_a_programs_own_contract_links_the_program_says_too() {
        let asks = "[dependencies]\nidentity-role = { path = \"../../roles/identity\" }\n";
        for (program, contract) in [("poll", "poll/contract"), ("poll/chain", "poll/contract")] {
            let root = tempfile::tempdir().unwrap();
            let (home, own) = (root.path().join(program), root.path().join(contract));
            fs::create_dir_all(&home).unwrap();
            fs::create_dir_all(&own).unwrap();
            fs::write(own.join("Cargo.toml"), asks).unwrap();
            let silent = "[dependencies]\npoll-contract = { path = \"contract\" }\n";
            fs::write(home.join("Cargo.toml"), silent).unwrap();
            let refused = said(&home, CALLED).unwrap_err();
            assert!(refused.contains("link identity-role"), "{refused}");
            let spoken = format!("{silent}who = {{ package = \"identity-role\", path = \"i\" }}\n");
            fs::write(home.join("Cargo.toml"), spoken).unwrap();
            let linked: Vec<String> = said(&home, CALLED).unwrap().into_keys().collect();
            assert_eq!(linked, ["poll-contract", "who"], "{program}");
        }
    }
}
