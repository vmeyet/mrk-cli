/// The line that opens the diagram, after any front matter and comment.
pub(super) fn header(source: &str) -> Option<&str> {
    let body = skip_front_matter(source);
    body.lines().map(str::trim).find(|line| !line.is_empty() && !line.starts_with("%%"))
}

fn skip_front_matter(source: &str) -> &str {
    let trimmed = source.trim_start();
    let Some(rest) = trimmed.strip_prefix("---") else { return source };
    rest.split_once("\n---").map_or(source, |(_, body)| body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_is_the_first_line_after_front_matter_and_comments() {
        assert_eq!(header("---\ntitle: x\n---\n%%{init: {}}%%\n\n  pie\n  \"a\": 1"), Some("pie"));
        assert_eq!(header("---\nunterminated"), Some("---"));
        assert_eq!(header("%% only a comment\n"), None);
    }
}
