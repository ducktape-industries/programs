use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::tokens::{
    bracketed, comma_list, line_ends, number, read_or_stop, rest_of_line, skip,
};
use winnow::prelude::*;

use super::ir::*;

pub fn parse(input: &str) -> Result<XyChart, ParseError> {
    let mut rest = input;
    parse_xychart(&mut rest).map_err(|_| {
        let offset = input.len() - rest.len();
        ParseError::new(ParseErrorKind::UnexpectedToken, offset..offset, input)
    })
}

fn parse_xychart(input: &mut &str) -> ModalResult<XyChart> {
    skip.parse_next(input)?;
    "xychart-beta".parse_next(input).or_else(
        |_: winnow::error::ErrMode<winnow::error::ContextError>| "xychart".parse_next(input),
    )?;

    let mut chart = XyChart::new();

    // Optional orientation
    skip_horizontal_ws(input);
    if input.starts_with("horizontal") {
        *input = &input[10..];
        chart.horizontal = true;
    } else if input.starts_with("vertical") {
        *input = &input[8..];
    }

    loop {
        skip.parse_next(input)?;
        if input.is_empty() {
            break;
        }

        read_or_stop(input, |input| {
            Ok(read_line(rest_of_line(input), &mut chart).is_some())
        })?;
    }

    Ok(chart)
}

/// Read one line into the chart, or answer `None` for one with a word or a value nothing reads.
fn read_line(line: &str, chart: &mut XyChart) -> Option<()> {
    if let Some(rest) = line.strip_prefix("title") {
        chart.title = Some(rest.trim().trim_matches('"').to_string());
    } else if let Some(rest) = line.strip_prefix("x-axis") {
        chart.x_axis = parse_axis_def(rest)?;
    } else if let Some(rest) = line.strip_prefix("y-axis") {
        chart.y_axis = parse_axis_def(rest)?;
    } else if let Some(rest) = line.strip_prefix("line") {
        chart.plots.push(parse_plot_data(rest, PlotType::Line)?);
    } else {
        let rest = line.strip_prefix("bar")?;
        chart.plots.push(parse_plot_data(rest, PlotType::Bar)?);
    }
    Some(())
}

/// Parse a title and the list in brackets after it: `"Title" [a, b]`, `Title [a, b]` or `[a, b]`.
fn titled_list(s: &str) -> Option<(Option<String>, Vec<&str>)> {
    let (title, rest) = match s.trim().strip_prefix('"') {
        Some(quoted) => quoted.split_once('"')?,
        None => s.split_at(s.find('[')?),
    };
    let (before, items, after) = bracketed(rest, '[', ']')?;
    if !before.trim().is_empty() || !line_ends(after) {
        return None;
    }
    let title = title.trim();
    Some((
        (!title.is_empty()).then(|| title.to_string()),
        comma_list(items),
    ))
}

fn parse_axis_def(rest: &str) -> Option<AxisDef> {
    let rest = rest.trim();

    // Check for range: title min --> max or just min --> max
    if let Some((before, max)) = rest.split_once("-->") {
        let max = number(max.split("%%").next()?)?;
        let before = before.trim();
        let min_at = before
            .char_indices()
            .rfind(|(_, c)| *c == '"' || c.is_whitespace())
            .map_or(0, |(at, c)| at + c.len_utf8());
        let (title, min) = before.split_at(min_at);
        let title = title.trim().trim_matches('"');
        return Some(AxisDef::Linear {
            title: (!title.is_empty()).then(|| title.to_string()),
            min: Some(number(min)?),
            max: Some(max),
        });
    }

    // Just a title
    let title = match rest.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').filter(|(_, after)| line_ends(after)),
        None => (!rest.contains('[')).then_some((rest, "")),
    };
    if let Some((title, _)) = title {
        return Some(AxisDef::Linear {
            title: (!title.is_empty()).then(|| title.to_string()),
            min: None,
            max: None,
        });
    }

    // Categories: [cat1, cat2, ...]
    let (title, categories) = titled_list(rest)?;
    let categories = categories.iter().map(|name| name.trim_matches('"'));
    Some(AxisDef::Band {
        title,
        categories: categories
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect(),
    })
}

fn parse_plot_data(rest: &str, plot_type: PlotType) -> Option<PlotData> {
    let (label, values) = titled_list(rest)?;
    Some(PlotData {
        plot_type,
        label,
        values: values.into_iter().map(number).collect::<Option<_>>()?,
    })
}

fn skip_horizontal_ws(input: &mut &str) {
    *input = input.trim_start_matches(|c: char| c == ' ' || c == '\t');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic() {
        let c = parse("xychart-beta\n    title \"Sales\"\n    x-axis [Jan, Feb, Mar]\n    y-axis 0 --> 100\n    bar [30, 60, 45]").unwrap();
        assert_eq!(c.title.as_deref(), Some("Sales"));
        assert_eq!(c.plots.len(), 1);
        assert_eq!(c.plots[0].values, vec![30.0, 60.0, 45.0]);
    }

    #[test]
    fn parse_categories() {
        let c = parse("xychart-beta\n    x-axis [A, B, C]").unwrap();
        if let AxisDef::Band { categories, .. } = &c.x_axis {
            assert_eq!(categories, &["A", "B", "C"]);
        } else {
            panic!("expected band axis");
        }
    }

    #[test]
    fn parse_y_axis_range() {
        let c = parse("xychart-beta\n    y-axis \"Revenue\" 0 --> 500").unwrap();
        if let AxisDef::Linear { title, min, max } = &c.y_axis {
            assert_eq!(title.as_deref(), Some("Revenue"));
            assert_eq!(*min, Some(0.0));
            assert_eq!(*max, Some(500.0));
        } else {
            panic!("expected linear axis");
        }
    }

    #[test]
    fn parse_line_and_bar() {
        let c = parse(
            "xychart-beta\n    x-axis [A, B]\n    line \"L1\" [10, 20]\n    bar \"B1\" [5, 15]",
        )
        .unwrap();
        assert_eq!(c.plots.len(), 2);
        assert_eq!(c.plots[0].plot_type, PlotType::Line);
        assert_eq!(c.plots[1].plot_type, PlotType::Bar);
    }

    #[test]
    fn parse_horizontal() {
        let c = parse("xychart-beta horizontal\n    bar [1, 2, 3]").unwrap();
        assert!(c.horizontal);
    }

    #[test]
    fn parse_xychart_without_beta() {
        let c = parse("xychart\n    bar [1, 2]").unwrap();
        assert_eq!(c.plots.len(), 1);
    }

    #[test]
    fn parse_comments() {
        let c = parse("xychart-beta\n    %% comment\n    bar [10, 20]").unwrap();
        assert_eq!(c.plots.len(), 1);
    }

    #[test]
    fn reject_empty() {
        assert!(parse("").is_err());
    }

    #[test]
    fn reject_wrong_header() {
        assert!(parse("pie\n    title X").is_err());
    }

    #[test]
    fn single_data_point() {
        let c = parse("xychart-beta\n    bar [42]").unwrap();
        assert_eq!(c.plots[0].values, vec![42.0]);
    }

    #[test]
    fn empty_title_string() {
        let c = parse("xychart-beta\n    title \"\"\n    bar [1, 2]").unwrap();
        assert_eq!(c.title.as_deref(), Some(""));
    }

    #[test]
    fn mixed_bar_and_line() {
        let c =
            parse("xychart-beta\n    x-axis [A, B, C]\n    bar [10, 20, 30]\n    line [5, 15, 25]")
                .unwrap();
        assert_eq!(c.plots.len(), 2);
        assert_eq!(c.plots[0].plot_type, PlotType::Bar);
        assert_eq!(c.plots[1].plot_type, PlotType::Line);
        assert_eq!(c.plots[0].values, vec![10.0, 20.0, 30.0]);
        assert_eq!(c.plots[1].values, vec![5.0, 15.0, 25.0]);
    }

    #[test]
    fn large_values() {
        let c = parse("xychart-beta\n    bar [1000000, 2500000, 999999]").unwrap();
        assert_eq!(c.plots[0].values, vec![1000000.0, 2500000.0, 999999.0]);
    }

    #[test]
    fn y_axis_title_only() {
        let c = parse("xychart-beta\n    y-axis \"Revenue\"").unwrap();
        if let AxisDef::Linear { title, min, max } = &c.y_axis {
            assert_eq!(title.as_deref(), Some("Revenue"));
            assert!(min.is_none());
            assert!(max.is_none());
        } else {
            panic!("expected linear axis");
        }
    }

    #[test]
    fn no_title_no_axes() {
        let c = parse("xychart-beta\n    bar [1, 2, 3]").unwrap();
        assert!(c.title.is_none());
    }

    #[test]
    fn plot_with_label() {
        let c = parse("xychart-beta\n    line \"Trend\" [10, 20]").unwrap();
        assert_eq!(c.plots[0].label.as_deref(), Some("Trend"));
    }
}
