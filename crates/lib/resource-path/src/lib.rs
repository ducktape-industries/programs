//! How a link under one program names a resource of another: the resource's program (`@owner` and name
//! when it is namespaced), its kind and its id, each part inside it as `kind:id`, and last the number of
//! what stands there, such as a message's. Whoever opens such a link reads this and asks which view
//! takes the kind, whichever program the link is under.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourcePath {
    pub program: String,
    pub kind: String,
    pub id: String,
    pub parts: Vec<(String, String)>,
    pub number: Option<u64>,
}

impl ResourcePath {
    pub fn read(path: &[&str]) -> Option<Self> {
        let (program, rest) = match path {
            [owner, name, rest @ ..] if owner.starts_with('@') => {
                (format!("{}/{name}", &owner[1..]), rest)
            }
            [name, rest @ ..] => (name.to_string(), rest),
            [] => return None,
        };
        let [kind, id, rest @ ..] = rest else {
            return None;
        };
        let (parts, number) = match rest.split_last() {
            Some((last, parts)) if !last.contains(':') => (parts, Some(last.parse().ok()?)),
            _ => (rest, None),
        };
        let part = |part: &&str| {
            let (kind, id) = part.split_once(':')?;
            Some((kind.to_owned(), id.to_owned()))
        };
        Some(Self {
            program,
            kind: kind.to_string(),
            id: id.to_string(),
            parts: parts.iter().map(part).collect::<Option<_>>()?,
            number,
        })
    }

    pub fn segments(&self) -> Vec<String> {
        let mut path = match self.program.split_once('/') {
            Some((owner, name)) => vec![format!("@{owner}"), name.to_owned()],
            None => vec![self.program.clone()],
        };
        path.extend([self.kind.clone(), self.id.clone()]);
        path.extend((self.parts.iter()).map(|(kind, id)| format!("{kind}:{id}")));
        path.extend(self.number.map(|number| number.to_string()));
        path
    }

    /// The resource and the parts inside it, without the number of what stands there.
    pub fn place(self) -> Self {
        Self {
            number: None,
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ResourcePath;

    fn read(path: &str) -> Option<ResourcePath> {
        ResourcePath::read(&path.split('/').collect::<Vec<_>>())
    }

    #[test]
    fn a_path_reads_back_as_it_was_written() {
        for path in [
            "chat/room/general",
            "chat/room/general/12",
            "@ducktape-industries/pages/page/31/block:7/12",
            "@ducktape-industries/pages/page/31/block:7/message:9",
        ] {
            let named = read(path).expect(path);
            assert_eq!(named.segments().join("/"), path);
        }
        let named = read("@ducktape-industries/pages/page/31/block:7/12").unwrap();
        assert_eq!(named.program, "ducktape-industries/pages");
        assert_eq!((&*named.kind, &*named.id), ("page", "31"));
        assert_eq!(named.parts, [("block".to_owned(), "7".to_owned())]);
        assert_eq!(named.number, Some(12));
        assert_eq!(
            named.place().segments().join("/"),
            "@ducktape-industries/pages/page/31/block:7"
        );
    }

    #[test]
    fn a_path_of_the_links_own_program_names_no_resource_of_another() {
        for path in ["", "general", "general/12", "programs/blob/main/src"] {
            assert_eq!(read(path), None, "{path:?}");
        }
    }
}
