pub fn line_range(segment: &str) -> Option<(u64, u64)> {
    let line = |part: &str| {
        let digits = part.strip_prefix('L')?;
        let only_digits = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
        only_digits
            .then(|| digits.parse::<u64>().ok())
            .flatten()
            .filter(|line| *line >= 1)
    };
    let (first, last) = segment.split_once('-').unwrap_or((segment, segment));
    let (first, last) = (line(first)?, line(last)?);
    (first <= last).then_some((first, last))
}

pub fn change_link(tail: &[String]) -> Option<(String, u64)> {
    let (repo, rest) = crate::repo_in(tail)?;
    let number = match rest {
        [number] => number,
        [kind, number] if kind == crate::CHANGE_KIND => number,
        _ => return None,
    };
    Some((repo, number.parse().ok()?))
}

pub fn change_path(repo: &str, n: u64) -> Vec<String> {
    crate::repo_segments(repo)
        .into_iter()
        .map(str::to_owned)
        .chain([crate::CHANGE_KIND.to_owned(), n.to_string()])
        .collect()
}
