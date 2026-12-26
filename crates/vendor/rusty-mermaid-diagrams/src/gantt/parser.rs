use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::tokens::{skip, unfit};
use winnow::prelude::*;

use super::ir::*;

pub fn parse(input: &str) -> Result<GanttChart, ParseError> {
    let mut rest = input;
    parse_gantt(&mut rest).map_err(|_| {
        let offset = input.len() - rest.len();
        ParseError::new(ParseErrorKind::UnexpectedToken, offset..offset, input)
    })
}

fn parse_gantt(input: &mut &str) -> ModalResult<GanttChart> {
    skip.parse_next(input)?;
    "gantt".parse_next(input)?;

    let mut chart = GanttChart::new();
    // How a date is written is known before the tasks above the line that says it are read
    if let Some(format) = input
        .lines()
        .find_map(|line| line.trim().strip_prefix("dateFormat"))
    {
        chart.date_format = format.trim().to_string();
    }
    let mut current_section = GanttSection {
        name: None,
        tasks: Vec::new(),
    };

    loop {
        skip.parse_next(input)?;
        if input.is_empty() {
            break;
        }

        let start = *input;
        let line = take_line(input);
        if line.is_empty() {
            continue;
        }

        // Directives
        if let Some(rest) = line.strip_prefix("title") {
            chart.title = Some(rest.trim().to_string());
            continue;
        }
        if let Some(format) = line.strip_prefix("dateFormat") {
            if !reads(format) {
                *input = start;
                return unfit();
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("axisFormat") {
            chart.axis_format = Some(rest.trim().to_string());
            continue;
        }
        if let Some(rest) = line.strip_prefix("section") {
            // Flush previous section
            if !current_section.tasks.is_empty() || current_section.name.is_some() {
                chart.sections.push(current_section);
            }
            current_section = GanttSection {
                name: Some(rest.trim().to_string()),
                tasks: Vec::new(),
            };
            continue;
        }

        // Skip other directives we don't handle yet
        if line.starts_with("excludes")
            || line.starts_with("includes")
            || line.starts_with("todayMarker")
            || line.starts_with("inclusiveEndDates")
            || line.starts_with("topAxis")
            || line.starts_with("weekday")
            || line.starts_with("weekend")
            || line.starts_with("tickInterval")
            || line.starts_with("click ")
        {
            continue;
        }

        // Task line: name :tags, id, start, end
        let Some(task) = parse_task_line(line, &chart.date_format) else {
            *input = start;
            return unfit();
        };
        current_section.tasks.push(task);
    }

    if !current_section.tasks.is_empty() || current_section.name.is_some() {
        chart.sections.push(current_section);
    }

    Ok(chart)
}

fn parse_task_line(line: &str, format: &str) -> Option<GanttTask> {
    // Split on first colon: "Task Name :spec1, spec2, ..."
    let (name, specs) = if let Some(colon_pos) = line.find(':') {
        let name = line[..colon_pos].trim();
        let specs = line[colon_pos + 1..].trim();
        (name, specs)
    } else {
        // No colon — just a task name with auto dates
        return Some(GanttTask {
            name: line.trim().to_string(),
            id: None,
            tags: Vec::new(),
            start: TaskStart::Auto,
            end: TaskEnd::Auto,
        });
    };

    let parts: Vec<&str> = specs
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    let mut tags = Vec::new();
    let mut start = TaskStart::Auto;
    let mut date_parts: Vec<&str> = Vec::new();

    for part in &parts {
        match *part {
            "done" => tags.push(TaskTag::Done),
            "active" => tags.push(TaskTag::Active),
            "crit" => tags.push(TaskTag::Crit),
            "milestone" => tags.push(TaskTag::Milestone),
            // A line across the whole chart, which is not drawn here
            "vert" => return None,
            p if p.starts_with("after ") => {
                start = TaskStart::After(p[6..].trim().to_string());
            }
            p => date_parts.push(p),
        }
    }

    let (parsed_id, parsed_start, parsed_end) = interpret_date_parts(&date_parts, start, format)?;

    Some(GanttTask {
        name: name.to_string(),
        id: parsed_id,
        tags,
        start: parsed_start,
        end: parsed_end,
    })
}

/// What a task's parts say, its id first, then its start, then its end; `None` where they say nothing
/// or its start is no date. An end that is neither a date nor a length is none, as mermaid has it.
fn interpret_date_parts(
    parts: &[&str],
    start: TaskStart,
    format: &str,
) -> Option<(Option<String>, TaskStart, TaskEnd)> {
    let is_date = |s: &str| read_day(s, format).is_some() || looks_like_date(s);
    let until = |s: &str| Some(s.strip_prefix("until ")?.trim().to_string());
    let is_id = |s: &str| !is_date(s) && !is_duration(s) && until(s).is_none();
    let (id, dates) = match parts {
        [id, dates @ ..] if dates.len() == 2 || is_id(id) => (Some(id.to_string()), dates),
        dates => (None, dates),
    };

    let end_of = |s: &str| match until(s) {
        Some(id) => TaskEnd::Until(id),
        None if is_duration(s) => TaskEnd::Duration(s.to_string()),
        None => TaskEnd::Date(s.to_string()),
    };
    let start_of = |s: &str| read_day(s, format).map(|_| TaskStart::Date(s.to_string()));
    let (start, end) = match (dates, start) {
        ([], start) => (start, TaskEnd::Auto),
        ([one], TaskStart::Auto) if is_date(one) => (start_of(one)?, TaskEnd::Auto),
        ([one], start) if !is_id(one) => (start, end_of(one)),
        ([start, end], TaskStart::Auto) => (start_of(start)?, end_of(end)),
        _ => return None,
    };
    Some((id, start, end))
}

const MONTHS: [&str; 12] = [
    "january", "february", "march", "april", "may", "june", "july", "august", "september",
    "october", "november", "december",
];

/// Whether `read_day` reads every part of a date format: none of the parts mermaid has beyond them.
fn reads(format: &str) -> bool {
    !format.contains(|part: char| "dEeGgkQWwZz[".contains(part)) && !format.contains("Do")
}

/// A month by its name or the first three letters of it, and what follows it.
fn month_named(rest: &str) -> Option<(i32, &str)> {
    let letters = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
    let (name, after) = rest.split_at(letters);
    let name = name.to_ascii_lowercase();
    let month = MONTHS.iter().position(|month| *month == name || month[..3] == name)?;
    Some((month as i32 + 1, after))
}

/// Digits, `most` of them at most, and what follows them.
fn number(rest: &str, most: usize) -> Option<(i64, &str)> {
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (digits, after) = rest.split_at(digits.min(most));
    Some((digits.parse().ok()?, after))
}

/// The year, month and day so many days after 1 January 1970.
fn civil(days: i64) -> Option<(i32, i32, i32)> {
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let from_march = (5 * day + 2) / 153;
    let day = day - (153 * from_march + 2) / 5 + 1;
    let month = (from_march + 2) % 12 + 1;
    let year = year + era * 400 + i64::from(month <= 2);
    Some((year.try_into().ok()?, month as i32, day as i32))
}

/// A date as a count of days, written in `format` or as mermaid's default: each month is 30 days,
/// and the day is 0-indexed for consistency.
pub(super) fn read_day(date: &str, format: &str) -> Option<i32> {
    [format, "YYYY-MM-DD"].into_iter().find_map(|format| {
        let mut rest = date.trim();
        let mut form = format.trim();
        let (mut year, mut month, mut day) = (2000, 1, 1);
        while let Some(part) = form.chars().next() {
            let wide = form.chars().take_while(|c| *c == part).count();
            if !"YMDHhmsSAaXx".contains(part) {
                rest = rest.strip_prefix(part)?;
                form = &form[part.len_utf8()..];
                continue;
            }
            form = &form[wide..];
            if matches!(part, 'X' | 'x') {
                let (most, a_day) = match part {
                    'X' => (12, 86_400),
                    _ => (15, 86_400_000),
                };
                let (since_1970, after) = number(rest, most)?;
                (year, month, day) = civil(since_1970 / a_day)?;
                rest = after;
                continue;
            }
            let (read, after) = match part {
                'A' | 'a' => (0, rest.trim_start_matches(|c: char| c.is_ascii_alphabetic())),
                'M' if wide > 2 => month_named(rest)?,
                _ => {
                    let (read, after) = number(rest, wide.clamp(2, 4))?;
                    (read as i32, after)
                }
            };
            rest = after;
            match part {
                'Y' if wide == 2 => year = 2000 + read,
                'Y' => year = read,
                'M' => month = read,
                'D' => day = read,
                _ => {}
            }
        }
        let real = rest.is_empty() && (1..=12).contains(&month) && (1..=31).contains(&day);
        real.then_some((year - 2000) * 365 + (month - 1) * 30 + (day - 1))
    })
}

fn is_duration(s: &str) -> bool {
    let count = s.trim().strip_suffix(['d', 'w', 'h', 'm']);
    count.is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

fn looks_like_date(s: &str) -> bool {
    let s = s.trim();
    // YYYY-MM-DD or similar patterns
    s.len() >= 8
        && s.chars().any(|c| c == '-' || c == '/')
        && s.chars().filter(|c| c.is_ascii_digit()).count() >= 4
}

fn take_line<'i>(input: &mut &'i str) -> &'i str {
    let end = input.find('\n').unwrap_or(input.len());
    let line = input[..end].trim();
    *input = if end < input.len() {
        &input[end + 1..]
    } else {
        ""
    };
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic() {
        let c = parse("gantt\n    title Project Plan\n    dateFormat YYYY-MM-DD\n    section Phase 1\n    Task A :a1, 2024-01-01, 2024-01-10\n    Task B :a2, 2024-01-05, 5d").unwrap();
        assert_eq!(c.title.as_deref(), Some("Project Plan"));
        assert_eq!(c.sections.len(), 1);
        assert_eq!(c.sections[0].tasks.len(), 2);
    }

    #[test]
    fn parse_task_with_tags() {
        let c = parse("gantt\n    Task :done, crit, a1, 2024-01-01, 2024-01-05").unwrap();
        let t = &c.sections[0].tasks[0];
        assert!(t.tags.contains(&TaskTag::Done));
        assert!(t.tags.contains(&TaskTag::Crit));
    }

    #[test]
    fn parse_task_after_dependency() {
        let c = parse("gantt\n    Task A :a1, 2024-01-01, 5d\n    Task B :after a1, 3d").unwrap();
        let t = &c.sections[0].tasks[1];
        assert!(matches!(&t.start, TaskStart::After(id) if id == "a1"));
        assert!(matches!(&t.end, TaskEnd::Duration(d) if d == "3d"));
    }

    #[test]
    fn parse_task_duration_only() {
        let c = parse("gantt\n    Task :5d").unwrap();
        assert!(matches!(&c.sections[0].tasks[0].end, TaskEnd::Duration(d) if d == "5d"));
    }

    #[test]
    fn parse_milestone() {
        let c = parse("gantt\n    Milestone :milestone, m1, 2024-01-15, 0d").unwrap();
        assert!(c.sections[0].tasks[0].tags.contains(&TaskTag::Milestone));
    }

    #[test]
    fn parse_multiple_sections() {
        let c = parse("gantt\n    section Design\n    Wireframes :2024-01-01, 5d\n    section Dev\n    Backend :2024-01-06, 10d").unwrap();
        assert_eq!(c.sections.len(), 2);
        assert_eq!(c.sections[0].name.as_deref(), Some("Design"));
        assert_eq!(c.sections[1].name.as_deref(), Some("Dev"));
    }

    #[test]
    fn parse_date_format() {
        let c = parse("gantt\n    dateFormat DD-MM-YYYY\n    Task :01-01-2024, 5d").unwrap();
        assert_eq!(c.date_format, "DD-MM-YYYY");
    }

    #[test]
    fn parse_axis_format() {
        let c = parse("gantt\n    axisFormat %Y-%m-%d\n    Task :2024-01-01, 5d").unwrap();
        assert_eq!(c.axis_format.as_deref(), Some("%Y-%m-%d"));
    }

    #[test]
    fn parse_comments() {
        let c = parse("gantt\n    %% comment\n    Task :2024-01-01, 5d").unwrap();
        assert_eq!(c.sections[0].tasks.len(), 1);
    }

    #[test]
    fn reject_empty() {
        assert!(parse("").is_err());
    }

    #[test]
    fn reject_wrong_header() {
        assert!(parse("pie\n    title X").is_err());
    }
}
