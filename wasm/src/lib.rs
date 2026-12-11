//! mrk built for WebAssembly: [`render`] lays Markdown out as mrk prints it and hands it back as JSON.
//!
//! A document is its rows, top to bottom, each a list of runs: text with one style.
//!
//! ```json
//! { "rows": [[{ "text": "Notes", "fg": "#c4a7e7", "bold": true }]] }
//! ```
//!
//! `fg` and `bg` are `#rrggbb`, absent for the default colours; `bold`, `italic`, `underline`, `strike` and `dim` are
//! there, `true`, only when set, to keep the JSON small. Mermaid diagrams are box-drawing text, never pictures.
//!
//! A document not laid out is why, in words: `{ "error": "200000 columns is too wide: 1000 is the most" }`.
//!
//! Every text passed `sanitize::text`; it still quotes the Markdown, which is untrusted: strip control characters
//! before it reaches a terminal.

use mrk::document::{Block, Document, Settings, Span, Style};
use mrk::theme::{self, Appearance, Theme};
use mrk::{markdown, sanitize};
use serde_json::{Map, Value, json};
use wasm_bindgen::prelude::wasm_bindgen;

/// `mrk --width`'s bounds.
const MIN_COLUMNS: u32 = 20;
const MAX_COLUMNS: u32 = 1000;
/// The most `mrk` reads of a file.
const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;

/// Lays `markdown` out `columns` wide in `theme` (a theme name, or `dark` or `light` for mrk's own pair), as the JSON
/// the crate's doc describes.
#[wasm_bindgen]
pub fn render(markdown: &str, columns: u32, theme: &str) -> String {
    match settings(markdown, columns, theme) {
        Ok(settings) => rows(&markdown::render(markdown, &settings)),
        Err(error) => json!({ "error": error }),
    }
    .to_string()
}

fn settings(markdown: &str, columns: u32, theme: &str) -> Result<Settings, String> {
    if markdown.len() > MAX_INPUT_BYTES {
        return Err(format!("the file is larger than {} MiB, the most mrk reads", MAX_INPUT_BYTES / 1024 / 1024));
    }
    let mut settings = Settings::default();
    settings.width = width(columns)?;
    settings.theme = theme_named(theme)?;
    Ok(settings)
}

fn width(columns: u32) -> Result<usize, String> {
    match columns {
        ..MIN_COLUMNS => Err(format!("{columns} columns is too narrow: {MIN_COLUMNS} is the least")),
        MIN_COLUMNS..=MAX_COLUMNS => usize::try_from(columns).map_err(|error| error.to_string()),
        _ => Err(format!("{columns} columns is too wide: {MAX_COLUMNS} is the most")),
    }
}

fn theme_named(theme: &str) -> Result<Theme, String> {
    match theme {
        "dark" => Ok(theme::default_for(Appearance::Dark)),
        "light" => Ok(theme::default_for(Appearance::Light)),
        name => theme::find(name).ok_or_else(|| format!("no theme is called {}", sanitize::text(name))),
    }
}

fn rows(document: &Document) -> Value {
    let rows: Vec<Vec<Value>> =
        document.blocks.iter().flat_map(Block::lines).map(|line| line.spans.iter().filter_map(run).collect()).collect();
    json!({ "rows": rows })
}

fn run(span: &Span) -> Option<Value> {
    let text = sanitize::text(&span.text);
    if text.is_empty() {
        return None;
    }
    let mut run = Map::from_iter([("text".to_owned(), Value::String(text))]);
    run.extend(style_fields(span.style));
    Some(Value::Object(run))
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

    use super::*;

    fn rendered(markdown: &str, columns: u32) -> Value {
        serde_json::from_str(&render(markdown, columns, "dark")).unwrap()
    }

    fn texts(rendered: &Value) -> Vec<String> {
        let row = |row: &Value| row.as_array().unwrap().iter().map(|run| run["text"].as_str().unwrap()).collect::<String>();
        rendered["rows"].as_array().unwrap().iter().map(row).collect()
    }

    fn first_run(rendered: &Value) -> &Value {
        &rendered["rows"][0][0]
    }

    #[test]
    fn the_rows_are_the_lines_mrk_lays_out() {
        let markdown = "# Notes\n\n- one\n- two\n\n```rust\nfn main() {}\n```\n";

        let mut settings = Settings::default();
        settings.width = 40;
        let document = mrk::document::plain(&markdown::render(markdown, &settings));

        let rows: Vec<String> = texts(&rendered(markdown, 40)).iter().map(|row| row.trim_end().to_owned()).collect();
        assert_eq!(rows, document.lines().collect::<Vec<_>>());
    }

    #[test]
    fn a_run_carries_its_colours_as_hex_and_only_the_effects_it_sets() {
        let heading = rendered("# Notes", 40);

        let expected = json!({ "text": "Notes", "fg": theme::MRK_DARK.palette.h1.hex(), "bold": true });
        assert_eq!(first_run(&heading), &expected);
    }

    #[test]
    fn inline_code_has_a_background() {
        let code = rendered("`x`", 40);

        assert!(first_run(&code)["bg"].as_str().is_some_and(|bg| bg.starts_with('#')), "{code}");
    }

    #[test]
    fn dark_and_light_name_mrks_own_pair_and_a_theme_is_found_by_name() {
        let h1 = |theme: &str| serde_json::from_str::<Value>(&render("# T", 40, theme)).unwrap()["rows"][0][0]["fg"].clone();

        assert_eq!(h1("light"), json!(theme::MRK_LIGHT.palette.h1.hex()));
        assert_eq!(h1("dark"), json!(theme::MRK_DARK.palette.h1.hex()));
        assert_eq!(h1("nord"), json!(theme::NORD.palette.h1.hex()));
    }

    #[test]
    fn an_unknown_theme_is_an_error_without_its_controls() {
        assert_eq!(render("# T", 40, "no\u{1b}pe"), json!({ "error": "no theme is called nope" }).to_string());
    }

    #[test]
    fn columns_within_the_cli_bounds_lay_out_and_outside_are_an_error() {
        assert!(rendered("x", MIN_COLUMNS).get("rows").is_some());
        assert!(rendered("x", MAX_COLUMNS).get("rows").is_some());
        assert_eq!(rendered("x", MIN_COLUMNS - 1), json!({ "error": "19 columns is too narrow: 20 is the least" }));
        assert_eq!(rendered("x", MAX_COLUMNS + 1), json!({ "error": "1001 columns is too wide: 1000 is the most" }));
    }

    #[test]
    fn markdown_over_8_mib_is_an_error() {
        let markdown = "a".repeat(MAX_INPUT_BYTES + 1);

        assert_eq!(rendered(&markdown, 80), json!({ "error": "the file is larger than 8 MiB, the most mrk reads" }));
        assert!(rendered(&markdown[..MAX_INPUT_BYTES], 80).get("rows").is_some());
    }

    #[test]
    fn escape_sequences_never_reach_a_run() {
        let hostile = rendered("# \u{1b}]52;c;aGk=\u{7}title\n\n`\u{1b}[31mred`\n\n\u{9b}2J text", 40);

        let texts = texts(&hostile).concat();
        assert!(!texts.chars().any(char::is_control), "{texts:?}");
    }

    #[test]
    fn a_mermaid_diagram_is_drawn_as_text() {
        let diagram = texts(&rendered("```mermaid\nflowchart LR\n  A --> B\n```", 40));

        assert!(diagram.iter().any(|row| row.contains('┌')), "{diagram:?}");
    }
}
