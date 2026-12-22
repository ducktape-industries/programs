use super::ir::{TreemapDiagram, TreemapNode};
use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::tokens::{depths, number};

pub fn parse(input: &str) -> Result<TreemapDiagram, ParseError> {
    let mut header_found = false;
    let mut entries: Vec<(usize, String, Option<f64>)> = Vec::new();

    for (line_no, raw_line) in input.lines().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with("%%") || trimmed.starts_with("classDef") {
            continue;
        }
        if !header_found {
            if trimmed.starts_with("treemap") {
                header_found = true;
                continue;
            }
            return Err(ParseError::on_line(input, line_no));
        }

        let indent = raw_line.len() - raw_line.trim_start().len();
        let Some((name, value)) = parse_name_value(trimmed) else {
            return Err(ParseError::on_line(input, line_no));
        };
        entries.push((indent, name, value));
    }

    if !header_found {
        return Err(ParseError::new(
            ParseErrorKind::UnexpectedToken,
            0..input.len().min(10),
            input,
        ));
    }

    let depths = depths(entries.iter().map(|(indent, _, _)| *indent));
    let entries: Vec<(usize, String, Option<f64>)> = depths
        .into_iter()
        .zip(entries)
        .map(|(depth, (_, name, val))| (depth, name, val))
        .collect();

    let roots = build_children(&entries, &mut 0, 0);
    Ok(TreemapDiagram { roots })
}

/// Parse `"name"`, `"name": value` or `"name", value`, whose value is a number; between no quotes,
/// a colon with no number after it is of the name.
fn parse_name_value(s: &str) -> Option<(String, Option<f64>)> {
    if let Some(quoted) = s.strip_prefix('"') {
        let (name, rest) = quoted.split_once('"')?;
        // Strip :::className
        let rest = rest.split(":::").next()?.trim();
        let value = match rest.strip_prefix([':', ',']) {
            Some(value) => Some(number(value)?),
            None if rest.is_empty() => None,
            None => return None,
        };
        return Some((name.to_string(), value));
    }

    let s = s.split(":::").next()?.trim();
    let split = s.rsplit_once(':').or_else(|| s.rsplit_once(','));
    let valued = split.and_then(|(name, value)| Some((name, number(value)?)));
    Some(match valued {
        Some((name, value)) => (name.trim().to_string(), Some(value)),
        None => (s.to_string(), None),
    })
}

fn build_children(
    entries: &[(usize, String, Option<f64>)],
    pos: &mut usize,
    depth: usize,
) -> Vec<TreemapNode> {
    let mut nodes = Vec::new();
    while *pos < entries.len() && entries[*pos].0 >= depth {
        if entries[*pos].0 == depth {
            let name = entries[*pos].1.clone();
            let value = entries[*pos].2;
            *pos += 1;
            let children = build_children(entries, pos, depth + 1);
            // If has children, value comes from children (section)
            let value = if children.is_empty() { value } else { None };
            nodes.push(TreemapNode {
                name,
                value,
                children,
            });
        } else {
            *pos += 1;
        }
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic() {
        let d = parse("treemap\n    \"Root\"\n        \"A\": 60\n        \"B\": 40").unwrap();
        assert_eq!(d.roots.len(), 1);
        assert_eq!(d.roots[0].children.len(), 2);
        assert!((d.roots[0].children[0].total_value() - 60.0).abs() < f64::EPSILON);
    }

    #[test]
    fn parse_nested() {
        let d = parse("treemap\n    Section\n        Sub\n            Leaf: 10").unwrap();
        assert!(!d.roots[0].is_leaf());
        assert!(d.roots[0].children[0].children[0].is_leaf());
    }

    #[test]
    fn parse_multiple_roots() {
        let d = parse("treemap\n    A: 50\n    B: 30").unwrap();
        assert_eq!(d.roots.len(), 2);
    }

    #[test]
    fn parse_comma_value() {
        let d = parse("treemap\n    \"Item\", 42").unwrap();
        assert!((d.roots[0].total_value() - 42.0).abs() < f64::EPSILON);
    }

    #[test]
    fn reject_no_header() {
        assert!(parse("    A: 10").is_err());
    }

    #[test]
    fn reject_wrong_header() {
        assert!(parse("pie\n    A: 10").is_err());
    }

    #[test]
    fn section_value_from_children() {
        let d = parse("treemap\n    Section\n        A: 60\n        B: 40").unwrap();
        assert!(
            d.roots[0].value.is_none(),
            "section should have no direct value"
        );
        assert!((d.roots[0].total_value() - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn empty_treemap_ok() {
        assert!(parse("treemap").is_ok());
    }

    #[test]
    fn single_leaf_node() {
        let d = parse("treemap\n    Solo: 100").unwrap();
        assert_eq!(d.roots.len(), 1);
        assert!(d.roots[0].is_leaf());
        assert!((d.roots[0].total_value() - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn deeply_nested_three_levels() {
        let d =
            parse("treemap\n    L1\n        L2\n            L3\n                Leaf: 5").unwrap();
        let l3 = &d.roots[0].children[0].children[0];
        assert_eq!(l3.name, "L3");
        assert_eq!(l3.children[0].name, "Leaf");
        assert!(l3.children[0].is_leaf());
    }

    #[test]
    fn zero_value_leaf() {
        let d = parse("treemap\n    A: 0").unwrap();
        assert!((d.roots[0].total_value() - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn duplicate_names_allowed() {
        let d = parse("treemap\n    Dup: 10\n    Dup: 20").unwrap();
        assert_eq!(d.roots.len(), 2);
        assert_eq!(d.roots[0].name, "Dup");
        assert_eq!(d.roots[1].name, "Dup");
    }

    #[test]
    fn comments_skipped() {
        let d = parse("treemap\n    %% comment\n    A: 50").unwrap();
        assert_eq!(d.roots.len(), 1);
        assert_eq!(d.roots[0].name, "A");
    }

    #[test]
    fn class_def_lines_skipped() {
        let d = parse("treemap\n    classDef foo fill:#ff0\n    A: 30").unwrap();
        assert_eq!(d.roots.len(), 1);
        assert_eq!(d.roots[0].name, "A");
    }
}
