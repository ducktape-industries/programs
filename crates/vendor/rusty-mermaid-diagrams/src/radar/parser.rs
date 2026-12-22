use super::ir::{Graticule, RadarAxis, RadarChart, RadarCurve};
use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::tokens::{comma_list, number};

pub fn parse(input: &str) -> Result<RadarChart, ParseError> {
    let mut chart = RadarChart::default();
    let mut header_found = false;

    // Read once every axis is known: a curve may stand above the axes it names
    let mut curves = Vec::new();
    let mut lines = input.lines().enumerate();
    while let Some((line_no, raw_line)) = lines.next() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }

        if !header_found {
            if line.starts_with("radar") {
                header_found = true;
                continue;
            }
            return Err(ParseError::on_line(input, line_no));
        }

        if let Some(rest) = line.strip_prefix("title") {
            chart.title = Some(rest.trim().trim_matches('"').to_string());
            continue;
        }

        if let Some(rest) = line.strip_prefix("ticks") {
            let Ok(n) = rest.trim().parse::<usize>() else {
                return Err(ParseError::on_line(input, line_no));
            };
            chart.ticks = n.max(1);
            continue;
        }

        if let Some(rest) = line.strip_prefix("min") {
            let Some(v) = number(rest) else {
                return Err(ParseError::on_line(input, line_no));
            };
            chart.min = v;
            continue;
        }

        if let Some(rest) = line.strip_prefix("max") {
            let Some(v) = number(rest) else {
                return Err(ParseError::on_line(input, line_no));
            };
            chart.max = Some(v);
            continue;
        }

        if let Some(rest) = line.strip_prefix("graticule") {
            chart.graticule = match rest.trim() {
                "circle" => Graticule::Circle,
                "polygon" => Graticule::Polygon,
                _ => return Err(ParseError::on_line(input, line_no)),
            };
            continue;
        }

        if line.starts_with("showLegend") {
            continue; // legend always shown for now
        }

        if let Some(rest) = line.strip_prefix("axis") {
            let Some(axes) = parse_axes(rest) else {
                return Err(ParseError::on_line(input, line_no));
            };
            chart.axes.extend(axes);
            continue;
        }

        if let Some(rest) = line.strip_prefix("curve") {
            // A curve's values may run over several lines, to the brace that closes them
            let mut text = rest.to_string();
            while text.matches('{').count() > text.matches('}').count()
                && let Some((_, more)) = lines.next()
            {
                text.push(' ');
                text.push_str(more.trim());
            }
            curves.push((line_no, text));
            continue;
        }

        return Err(ParseError::on_line(input, line_no));
    }

    if !header_found {
        return Err(ParseError::new(
            ParseErrorKind::UnexpectedToken,
            0..input.len().min(10),
            input,
        ));
    }

    for (line_no, text) in curves {
        let Some(read) = parse_curves(&text, &chart.axes) else {
            return Err(ParseError::on_line(input, line_no));
        };
        chart.curves.extend(read);
    }

    Ok(chart)
}

/// Parse "A,B,C" or "A[\"Label A\"], B[\"Label B\"]"
fn parse_axes(s: &str) -> Option<Vec<RadarAxis>> {
    comma_list(s)
        .into_iter()
        .map(|axis| parse_name(axis).map(|(id, label)| RadarAxis { id, label }))
        .collect()
}

/// Parse "name" or "name[\"Label\"]": the name and the label it is drawn with.
fn parse_name(s: &str) -> Option<(String, String)> {
    let (id, label) = match s.split_once('[') {
        Some((id, label)) => (id.trim(), label.strip_suffix(']')?.trim().trim_matches('"')),
        None => (s, s),
    };
    (!id.is_empty()).then(|| (id.to_string(), label.to_string()))
}

/// Parse one curve or several: "a{1,2,3}, b{3,2,1}"
fn parse_curves(s: &str, axes: &[RadarAxis]) -> Option<Vec<RadarCurve>> {
    let (curves, rest) = s.rsplit_once('}')?;
    if !rest.trim().is_empty() {
        return None;
    }
    curves
        .split('}')
        .map(|curve| parse_curve(curve.trim().trim_start_matches(','), axes))
        .collect()
}

/// Parse "name{1,2,3" or "name[\"Label\"]{A: 1, B: 2}"
fn parse_curve(s: &str, axes: &[RadarAxis]) -> Option<RadarCurve> {
    let (header, data) = s.split_once('{')?;
    let header = header.trim();

    let (id, label) = parse_name(header)?;

    // Try named values first: "A: 1, B: 2"
    let values = if data.contains(':') {
        let mut vals = vec![None; axes.len()];
        for pair in data.split(',') {
            let (name, val) = pair.split_once(':')?;
            let name = name.trim();
            let idx = axes.iter().position(|a| a.id == name)?;
            vals[idx] = Some(number(val)?);
        }
        vals.into_iter().collect::<Option<_>>()?
    } else {
        // Positional: "1,2,3"
        data.split(',').map(number).collect::<Option<_>>()?
    };

    Some(RadarCurve { id, label, values })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic() {
        let c = parse("radar-beta\naxis A,B,C\ncurve x{1,2,3}").unwrap();
        assert_eq!(c.axes.len(), 3);
        assert_eq!(c.curves.len(), 1);
        assert_eq!(c.curves[0].values, vec![1.0, 2.0, 3.0]);
    }

    #[test]
    fn parse_labeled_axes() {
        let c = parse("radar-beta\naxis A[\"Speed\"], B[\"Power\"]\ncurve x{5,3}").unwrap();
        assert_eq!(c.axes[0].label, "Speed");
        assert_eq!(c.axes[1].label, "Power");
    }

    #[test]
    fn parse_named_values() {
        let c = parse("radar-beta\naxis A,B,C\ncurve x{C: 3, A: 1, B: 2}").unwrap();
        assert_eq!(c.curves[0].values, vec![1.0, 2.0, 3.0]);
    }

    #[test]
    fn parse_title() {
        let c = parse("radar-beta\ntitle Skills\naxis A\ncurve x{5}").unwrap();
        assert_eq!(c.title.as_deref(), Some("Skills"));
    }

    #[test]
    fn parse_options() {
        let c = parse("radar-beta\nticks 3\nmin 1\nmax 10\ngraticule circle\naxis A\ncurve x{5}")
            .unwrap();
        assert_eq!(c.ticks, 3);
        assert!((c.min - 1.0).abs() < f64::EPSILON);
        assert!((c.max.unwrap() - 10.0).abs() < f64::EPSILON);
        assert_eq!(c.graticule, Graticule::Circle);
    }

    #[test]
    fn parse_multiple_curves() {
        let c = parse("radar-beta\naxis A,B,C\ncurve a{1,2,3}\ncurve b{4,5,6}").unwrap();
        assert_eq!(c.curves.len(), 2);
    }

    #[test]
    fn reject_no_header() {
        assert!(parse("axis A,B\ncurve x{1,2}").is_err());
    }

    #[test]
    fn empty_radar_ok() {
        let c = parse("radar-beta").unwrap();
        assert!(c.axes.is_empty());
        assert!(c.curves.is_empty());
    }

    #[test]
    fn curve_without_axes_ok() {
        let c = parse("radar-beta\ncurve x{1,2,3}").unwrap();
        assert_eq!(c.curves.len(), 1);
        assert!(c.axes.is_empty());
    }

    #[test]
    fn reject_wrong_header() {
        assert!(parse("pie\naxis A").is_err());
    }
}
