use super::ir::*;
use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::tokens::bracketed;

pub fn parse(input: &str) -> Result<ArchDiagram, ParseError> {
    let mut diagram = ArchDiagram::default();
    let mut header_found = false;

    for (line_no, raw_line) in input.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }

        if !header_found {
            if line.starts_with("architecture") {
                header_found = true;
                continue;
            }
            return Err(ParseError::on_line(input, line_no));
        }

        if !read_line(line, &mut diagram) {
            return Err(ParseError::on_line(input, line_no));
        }
    }

    if !header_found {
        return Err(ParseError::new(
            ParseErrorKind::UnexpectedToken,
            0..input.len().min(10),
            input,
        ));
    }

    Ok(diagram)
}

/// Read one line into the diagram, or answer that nothing reads it.
fn read_line(line: &str, diagram: &mut ArchDiagram) -> bool {
    if let Some(rest) = line.strip_prefix("group ") {
        let group = parse_block(rest).map(|block| ArchGroup {
            id: block.id,
            icon: block.icon,
            label: block.label,
            parent: block.parent,
        });
        let read = group.is_some();
        diagram.groups.extend(group);
        return read;
    }
    if let Some(rest) = line.strip_prefix("service ") {
        let service = parse_block(rest).map(|block| ArchService {
            id: block.id,
            icon: block.icon,
            label: block.label,
            group: block.parent,
        });
        let read = service.is_some();
        diagram.services.extend(service);
        return read;
    }
    if let Some(rest) = line.strip_prefix("junction ") {
        let junction = parse_junction(rest);
        let read = junction.is_some();
        diagram.junctions.extend(junction);
        return read;
    }
    // The title mermaid reads here is drawn by neither
    if line.starts_with("title") {
        return true;
    }
    let edge = parse_edge(line);
    let read = edge.is_some();
    diagram.edges.extend(edge);
    read
}

struct Block {
    id: String,
    icon: String,
    label: String,
    parent: Option<String>,
}

/// Parse "id(icon)[label] in parent", a group's or a service's: all but the id may be left out.
fn parse_block(s: &str) -> Option<Block> {
    let s = s.trim();
    let id_end = s.find(['(', '[', ' ', '\t']).unwrap_or(s.len());
    let (id, rest) = s.split_at(id_end);
    if id.is_empty() {
        return None;
    }
    let rest = rest.trim_start();
    let (icon, rest) = match rest.strip_prefix('(') {
        Some(rest) => rest.split_once(')')?,
        None => ("", rest),
    };
    let (label, rest) = match rest.trim_start().strip_prefix('[') {
        Some(rest) => rest.split_once(']')?,
        None => (id, rest),
    };
    let rest = rest.trim();
    let parent = match rest.strip_prefix("in ") {
        Some(parent) => Some(parent.trim().to_string()),
        None if rest.is_empty() => None,
        None => return None,
    };
    Some(Block {
        id: id.to_string(),
        icon: icon.trim().to_string(),
        label: label.to_string(),
        parent,
    })
}

/// Parse "id in group" or just "id"
fn parse_junction(s: &str) -> Option<ArchJunction> {
    let words: Vec<&str> = s.split_whitespace().collect();
    let (id, group) = match words[..] {
        [id] => (id, None),
        [id, "in", group] => (id, Some(group.to_string())),
        _ => return None,
    };
    Some(ArchJunction {
        id: id.to_string(),
        group,
    })
}

/// Parse "from:DIR -- DIR:to", with `<` and `>` at either end of the line. The label in
/// "from:DIR -[label]- DIR:to" is read past.
fn parse_edge(line: &str) -> Option<ArchEdge> {
    let (left, right) = match line.split_once("-[") {
        Some((left, rest)) => (left, rest.split_once("]-")?.1),
        None => line.split_once("--")?,
    };
    let (left, arrow_left) = match left.trim().strip_suffix('<') {
        Some(left) => (left, true),
        None => (left, false),
    };
    let (right, arrow_right) = match right.trim().strip_prefix('>') {
        Some(right) => (right, true),
        None => (right, false),
    };

    let (from_id, from_dir) = parse_endpoint(left.trim())?;
    let (to_id, to_dir) = parse_endpoint(right.trim())?;

    Some(ArchEdge {
        from: from_id,
        to: to_id,
        from_dir,
        to_dir,
        arrow_left,
        arrow_right,
    })
}

/// Parse "id:DIR" or "DIR:id" — also handles "id{group}:DIR"
fn parse_endpoint(s: &str) -> Option<(String, Dir)> {
    let s = s.trim();
    // Strip {group} modifier
    let s = match bracketed(s, '{', '}') {
        Some((before, _, after)) => format!("{before}{after}"),
        None => s.to_string(),
    };

    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 2 {
        return None;
    }

    let (id, dir_str) = if parts[0].len() == 1 && "TBLR".contains(parts[0]) {
        (parts[1].trim(), parts[0].trim())
    } else {
        (parts[0].trim(), parts[1].trim())
    };

    let dir = match dir_str {
        "T" => Dir::T,
        "B" => Dir::B,
        "L" => Dir::L,
        "R" => Dir::R,
        _ => return None,
    };

    Some((id.to_string(), dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic() {
        let d = parse("architecture-beta\n  service db(database)[Database]\n  service srv(server)[Server]\n  db:R -- L:srv").unwrap();
        assert_eq!(d.services.len(), 2);
        assert_eq!(d.edges.len(), 1);
        assert_eq!(d.edges[0].from, "db");
        assert_eq!(d.edges[0].from_dir, Dir::R);
        assert_eq!(d.edges[0].to_dir, Dir::L);
    }

    #[test]
    fn parse_group() {
        let d =
            parse("architecture-beta\n  group api(cloud)[API]\n  service db(database)[DB] in api")
                .unwrap();
        assert_eq!(d.groups.len(), 1);
        assert_eq!(d.groups[0].label, "API");
        assert_eq!(d.services[0].group.as_deref(), Some("api"));
    }

    #[test]
    fn parse_junction() {
        let d = parse("architecture-beta\n  junction mid in grp").unwrap();
        assert_eq!(d.junctions[0].id, "mid");
        assert_eq!(d.junctions[0].group.as_deref(), Some("grp"));
    }

    #[test]
    fn parse_arrows() {
        let d = parse(
            "architecture-beta\n  service a(server)[A]\n  service b(server)[B]\n  a:R --> L:b",
        )
        .unwrap();
        assert!(d.edges[0].arrow_right);
        assert!(!d.edges[0].arrow_left);
    }

    #[test]
    fn reject_no_header() {
        assert!(parse("service a(server)[A]").is_err());
    }

    #[test]
    fn reject_wrong_header() {
        assert!(parse("C4Context\n  service a(server)[A]").is_err());
    }

    #[test]
    fn empty_architecture_ok() {
        let d = parse("architecture-beta").unwrap();
        assert!(d.services.is_empty());
        assert!(d.groups.is_empty());
    }

    #[test]
    fn left_arrow() {
        let d = parse(
            "architecture-beta\n  service a(server)[A]\n  service b(server)[B]\n  a:R <-- L:b",
        )
        .unwrap();
        assert!(d.edges[0].arrow_left);
        assert!(!d.edges[0].arrow_right);
    }

    #[test]
    fn service_icon_parsed() {
        let d = parse("architecture-beta\n  service db(database)[My DB]").unwrap();
        assert_eq!(d.services[0].icon, "database");
        assert_eq!(d.services[0].label, "My DB");
    }

    #[test]
    fn junction_without_group() {
        let d = parse("architecture-beta\n  junction mid").unwrap();
        assert_eq!(d.junctions[0].id, "mid");
        assert!(d.junctions[0].group.is_none());
    }

    #[test]
    fn service_without_group() {
        let d = parse("architecture-beta\n  service api(server)[API Server]").unwrap();
        assert_eq!(d.services[0].id, "api");
        assert!(d.services[0].group.is_none());
    }

    #[test]
    fn edge_all_directions() {
        let d = parse(
            "architecture-beta\n  service a(s)[A]\n  service b(s)[B]\n  service c(s)[C]\n  service d(s)[D]\n  a:T -- B:b\n  c:L -- R:d",
        )
        .unwrap();
        assert_eq!(d.edges[0].from_dir, Dir::T);
        assert_eq!(d.edges[0].to_dir, Dir::B);
        assert_eq!(d.edges[1].from_dir, Dir::L);
        assert_eq!(d.edges[1].to_dir, Dir::R);
    }

    #[test]
    fn nested_group_in_parent() {
        let d = parse(
            "architecture-beta\n  group outer(cloud)[Outer]\n  group inner(cloud)[Inner] in outer",
        )
        .unwrap();
        assert_eq!(d.groups.len(), 2);
        assert!(d.groups[0].parent.is_none());
        assert_eq!(d.groups[1].parent.as_deref(), Some("outer"));
    }

    #[test]
    fn comments_ignored() {
        let d = parse("architecture-beta\n  %% this is a comment\n  service s(server)[S]").unwrap();
        assert_eq!(d.services.len(), 1);
    }

    #[test]
    fn multiple_edges() {
        let d = parse(
            "architecture-beta\n  service a(s)[A]\n  service b(s)[B]\n  service c(s)[C]\n  a:R -- L:b\n  b:R --> L:c",
        )
        .unwrap();
        assert_eq!(d.edges.len(), 2);
        assert!(!d.edges[0].arrow_right);
        assert!(d.edges[1].arrow_right);
    }
}
