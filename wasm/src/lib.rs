//! mrk built for WebAssembly: [`render`] lays Markdown out as mrk prints it and hands it back as JSON.
//!
//! A document is its lines, top to bottom, each a list of spans: text with one style.
//!
//! ```json
//! { "lines": [[{ "text": "Notes", "fg": "#c4a7e7", "bold": true }]] }
//! ```
//!
//! `fg` and `bg` are `#rrggbb`, absent for the default colours; `bold`, `italic`, `underline`, `strike` and `dim` are
//! there, `true`, only when set, to keep the JSON small. Mermaid diagrams are box-drawing text, never pictures; past
//! `TIME_PER_CALL` they show as source, and code is plain.
//!
//! A document not laid out is why, in words: `{ "error": "200000 columns is too wide: 1000 is the most" }`.
//!
//! Every text passed `sanitize::text`; it still quotes the Markdown, which is untrusted: strip control characters
//! before it reaches a terminal.
//!
//! Built with `panic = "abort"`, a panic in a renderer ends the call as a thrown error instead of the fallback the
//! native build gives: instantiate the module again after any error it throws. Load it with `initSync`, handing it the
//! compiled `mrk.wasm`.

use std::time::Duration;

use mrk::document::{Block, Deadline, Document, MIN_CHOSEN_WIDTH, Settings, Span, Style, check_width};
use mrk::markdown::{self, MAX_INPUT_BYTES};
use mrk::sanitize;
use mrk::theme::{self, Appearance, Theme};
use serde_json::{Map, Value, json};
use wasm_bindgen::prelude::wasm_bindgen;

/// The host cannot interrupt a call, so this long after it starts no diagram is laid out and no code line highlighted:
/// those left show as source or plain (`specs/02-security.md` rule 4).
const TIME_PER_CALL: Duration = Duration::from_secs(3);

#[wasm_bindgen]
extern "C" {
    /// The host's clock, in milliseconds: WebAssembly has none of its own.
    #[wasm_bindgen(js_namespace = performance, js_name = now)]
    fn performance_now() -> f64;
}

/// Lays `markdown` out `columns` wide in `theme` (a theme name, or `dark` or `light` for mrk's own pair), as the JSON
/// the crate's doc describes.
#[wasm_bindgen]
pub fn render(markdown: &str, columns: u32, theme: &str) -> String {
    render_until(markdown, columns, theme, host_now)
}

/// The narrowest `columns` `render` lays out, so a host skips the call below it.
#[wasm_bindgen]
pub fn min_columns() -> u32 {
    u32::try_from(MIN_CHOSEN_WIDTH).unwrap_or(u32::MAX)
}

/// The most Markdown `render` reads, in bytes of UTF-8, so a host reads no more of a file.
#[wasm_bindgen]
pub fn max_input_bytes() -> u32 {
    u32::try_from(MAX_INPUT_BYTES).unwrap_or(u32::MAX)
}

/// A clock that cannot be read counts as past every deadline.
fn host_now() -> Duration {
    Duration::try_from_secs_f64(performance_now() / 1000.0).unwrap_or(Duration::MAX)
}

fn render_until(markdown: &str, columns: u32, theme: &str, now: fn() -> Duration) -> String {
    match settings(markdown, columns, theme, now) {
        Ok(settings) => lines(&markdown::render(markdown, &settings)),
        Err(error) => json!({ "error": error }),
    }
    .to_string()
}

fn settings(markdown: &str, columns: u32, theme: &str, now: fn() -> Duration) -> Result<Settings, String> {
    if markdown.len() > MAX_INPUT_BYTES {
        return Err(format!("the file is larger than {} MiB, the most mrk reads", MAX_INPUT_BYTES / 1024 / 1024));
    }
    let mut settings = Settings::default();
    settings.width = width(columns)?;
    settings.theme = theme_named(theme)?;
    settings.deadline = Some(Deadline::Clock { now, at: now().saturating_add(TIME_PER_CALL) });
    Ok(settings)
}

fn width(columns: u32) -> Result<usize, String> {
    let columns = usize::try_from(columns).unwrap_or(usize::MAX);
    check_width(columns).map_err(|error| error.to_string())
}

fn theme_named(theme: &str) -> Result<Theme, String> {
    match theme {
        "dark" => Ok(theme::default_for(Appearance::Dark)),
        "light" => Ok(theme::default_for(Appearance::Light)),
        name => theme::find(name).ok_or_else(|| format!("no theme is called {}", sanitize::text(name))),
    }
}

fn lines(document: &Document) -> Value {
    let lines: Vec<Vec<Value>> =
        document.blocks.iter().flat_map(Block::lines).map(|line| line.spans.iter().filter_map(span).collect()).collect();
    json!({ "lines": lines })
}

fn span(span: &Span) -> Option<Value> {
    let text = sanitize::text(&span.text);
    if text.is_empty() {
        return None;
    }
    let mut fields = Map::from_iter([("text".to_owned(), Value::String(text))]);
    fields.extend(style_fields(span.style));
    Some(Value::Object(fields))
}

/// The style's colours and the effects it sets, leaving out what it does not.
fn style_fields(style: Style) -> impl Iterator<Item = (String, Value)> {
    let colours = [("fg", style.fg), ("bg", style.bg)].into_iter().filter_map(|(name, colour)| Some((name, Value::String(colour?.hex()))));
    let effects =
        [("bold", style.bold), ("italic", style.italic), ("underline", style.underline), ("strike", style.strike), ("dim", style.dim)];
    let set = effects.into_iter().filter(|&(_, is_set)| is_set).map(|(name, _)| (name, Value::Bool(true)));
    colours.chain(set).map(|(name, value)| (name.to_owned(), value))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::atomic::{AtomicU64, Ordering};

    use mrk::document::MAX_CHOSEN_WIDTH;

    use super::*;

    /// A clock that stands still, so no deadline passes.
    fn stopped() -> Duration {
        Duration::ZERO
    }

    /// A clock an hour later at every read, so a deadline passes once read again.
    fn racing() -> Duration {
        static HOURS: AtomicU64 = AtomicU64::new(0);
        Duration::from_secs(3600 * HOURS.fetch_add(1, Ordering::Relaxed))
    }

    fn rendered_in(markdown: &str, columns: u32, theme: &str) -> Value {
        serde_json::from_str(&render_until(markdown, columns, theme, stopped)).unwrap()
    }

    fn rendered(markdown: &str, columns: u32) -> Value {
        rendered_in(markdown, columns, "dark")
    }

    fn texts(rendered: &Value) -> Vec<String> {
        let line = |line: &Value| line.as_array().unwrap().iter().map(|span| span["text"].as_str().unwrap()).collect::<String>();
        rendered["lines"].as_array().unwrap().iter().map(line).collect()
    }

    fn first_span(rendered: &Value) -> &Value {
        &rendered["lines"][0][0]
    }

    #[test]
    fn the_lines_are_those_mrk_lays_out() {
        let markdown = "# Notes\n\n- one\n- two\n\n```rust\nfn main() {}\n```\n";

        let mut settings = Settings::default();
        settings.width = 40;
        let document = mrk::document::plain(&markdown::render(markdown, &settings));

        let lines: Vec<String> = texts(&rendered(markdown, 40)).iter().map(|line| line.trim_end().to_owned()).collect();
        assert_eq!(lines, document.lines().collect::<Vec<_>>());
    }

    #[test]
    fn a_span_carries_its_colours_as_hex_and_only_the_effects_it_sets() {
        let heading = rendered("# Notes", 40);

        let expected = json!({ "text": "Notes", "fg": theme::MRK_DARK.palette.h1.hex(), "bold": true });
        assert_eq!(first_span(&heading), &expected);
    }

    #[test]
    fn inline_code_has_a_background() {
        let code = rendered("`x`", 40);

        assert!(first_span(&code)["bg"].as_str().is_some_and(|bg| bg.starts_with('#')), "{code}");
    }

    #[test]
    fn dark_and_light_name_mrks_own_pair_and_a_theme_is_found_by_name() {
        let h1 = |theme: &str| rendered_in("# T", 40, theme)["lines"][0][0]["fg"].clone();

        assert_eq!(h1("light"), json!(theme::MRK_LIGHT.palette.h1.hex()));
        assert_eq!(h1("dark"), json!(theme::MRK_DARK.palette.h1.hex()));
        assert_eq!(h1("nord"), json!(theme::NORD.palette.h1.hex()));
    }

    #[test]
    fn the_mod_offers_every_theme_mrk_ships_and_each_lays_out() {
        let manifest: Value = serde_json::from_str(include_str!("../../claude-plugin/.claude-plugin/plugin.json")).unwrap();
        let theme_field = &manifest["userConfig"]["theme"];
        let offered: Vec<&str> = theme_field["options"].as_array().unwrap().iter().map(|name| name.as_str().unwrap()).collect();

        assert_eq!(offered, theme::names().collect::<Vec<_>>());
        assert_eq!(theme_field["default"], json!(theme::MRK_DARK.name));
        for name in offered {
            assert!(rendered_in("# T", 40, name).get("lines").is_some(), "{name}");
        }
    }

    #[test]
    fn an_unknown_theme_is_an_error_without_its_controls() {
        assert_eq!(rendered_in("# T", 40, "no\u{1b}pe"), json!({ "error": "no theme is called nope" }));
    }

    #[test]
    fn columns_within_the_cli_bounds_lay_out_and_outside_are_an_error() {
        let [least, most] = [MIN_CHOSEN_WIDTH, MAX_CHOSEN_WIDTH].map(|width| u32::try_from(width).unwrap());

        assert!(rendered("x", least).get("lines").is_some());
        assert!(rendered("x", most).get("lines").is_some());
        assert_eq!(rendered("x", least - 1), json!({ "error": "19 is too narrow: 20 is the least" }));
        assert_eq!(rendered("x", most + 1), json!({ "error": "1001 is too wide: 1000 is the most" }));
    }

    #[test]
    fn the_bounds_a_host_reads_are_the_librarys() {
        assert_eq!(min_columns(), 20);
        assert_eq!(max_input_bytes(), 8 * 1024 * 1024);
    }

    #[test]
    fn markdown_over_8_mib_is_an_error() {
        let markdown = "a".repeat(MAX_INPUT_BYTES + 1);

        assert_eq!(rendered(&markdown, 80), json!({ "error": "the file is larger than 8 MiB, the most mrk reads" }));
        assert!(rendered(&markdown[..MAX_INPUT_BYTES], 80).get("lines").is_some());
    }

    #[test]
    fn escape_sequences_never_reach_a_span() {
        let hostile = rendered("# \u{1b}]52;c;aGk=\u{7}title\n\n`\u{1b}[31mred`\n\n\u{9b}2J text", 40);

        let texts = texts(&hostile).concat();
        assert!(!texts.chars().any(char::is_control), "{texts:?}");
    }

    #[test]
    fn a_mermaid_diagram_is_drawn_as_text() {
        let diagram = texts(&rendered("```mermaid\nflowchart LR\n  A --> B\n```", 40));

        assert!(diagram.iter().any(|line| line.contains('┌')), "{diagram:?}");
    }

    #[test]
    fn a_diagram_once_the_deadline_passed_shows_as_source_with_its_note() {
        let markdown = "```mermaid\nflowchart LR\n  A --> B\n```";

        let late: Value = serde_json::from_str(&render_until(markdown, 80, "dark", racing)).unwrap();

        let texts = texts(&late);
        assert_eq!(texts[0].trim(), "mermaid: out of time for the document's diagrams", "{texts:?}");
        assert!(texts.iter().any(|line| line.contains("A --> B")), "{texts:?}");
    }
}
