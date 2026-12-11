use vt_mermaid::{Emphasis, GlyphSet, Paint, Role, Run};

use super::DiagramError;
use super::catch::caught;
use crate::document::{Line, Rgb, Span, Style};
use crate::theme::Palette;

/// The diagram as vt-mermaid draws it no wider than `width`: node borders in `muted`, edges and their tips in
/// `accent`, group frames in `subtle`, labels in `text`, bold or italic where their markup says so, lines heavy or dashed
/// where the source's styles say.
pub fn render(source: &str, width: usize, palette: &Palette) -> Result<Vec<Line>, DiagramError> {
    let max_width = u16::try_from(width).unwrap_or(u16::MAX);
    let canvas = caught(|| vt_mermaid::render(source, max_width))?.map_err(|error| DiagramError::invalid(&error))?;
    let lines: Vec<Line> = canvas.rows(GlyphSet::Unicode).map(|runs| line(runs, palette)).collect();
    if lines.is_empty() {
        return Err(DiagramError::Empty);
    }
    if lines.iter().any(|line| line.width() > width) {
        return Err(DiagramError::TooWide(width));
    }

    Ok(lines)
}

/// Every row is as wide as the canvas: the empty cells closing a shorter one are left out, however many runs they
/// split into.
fn line(mut runs: Vec<Run<Paint>>, palette: &Palette) -> Line {
    let blank_tail = runs.iter().rev().take_while(|run| role(run) == Role::Plain && run.text.trim_end().is_empty()).count();
    runs.truncate(runs.len() - blank_tail);
    if let Some(last) = runs.last_mut().filter(|run| role(run) == Role::Plain) {
        last.text.truncate(last.text.trim_end().len());
    }
    let drawn = runs.into_iter().filter(|run| !run.text.is_empty());
    Line::new(drawn.map(|run| span(run, palette)).collect())
}

fn span(run: Run<Paint>, palette: &Palette) -> Span {
    let style = style(role(&run), run.emphasis, palette);
    Span::new(run.text, style)
}

fn role(run: &Run<Paint>) -> Role {
    let Paint { role, .. } = run.role;
    role
}

fn style(role: Role, emphasis: Emphasis, palette: &Palette) -> Style {
    let style = Style::fg(colour(role, palette));
    let style = if emphasis.is_bold() { style.bold() } else { style };
    if emphasis.is_italic() { style.italic() } else { style }
}

fn colour(role: Role, palette: &Palette) -> Rgb {
    match role {
        Role::Node => palette.muted,
        Role::Edge => palette.accent,
        Role::Group => palette.subtle,
        _ => palette.text,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::theme::MRK_DARK;

    #[cfg(feature = "cli")]
    fn ansi(lines: Vec<Line>) -> String {
        crate::snapshot::ansi(&crate::document::Document { blocks: vec![crate::document::Block::Lines(lines)] })
    }

    const FLOWCHART: &str =
        "flowchart TD\n  subgraph ci [CI]\n    A[Build] --> B{Tests pass?}\n  end\n  B -->|yes| C[Deploy]\n  B -->|no| A";

    #[test]
    fn a_flowchart_draws_its_groups_nodes_edges_and_labels() {
        let lines = render(FLOWCHART, 80, &MRK_DARK.palette).unwrap();

        insta::assert_snapshot!(lines.iter().map(Line::plain).collect::<Vec<_>>().join("\n"));
    }

    #[cfg(feature = "cli")]
    #[test]
    fn each_role_takes_its_colour() {
        let lines = render(FLOWCHART, 80, &MRK_DARK.palette).unwrap();

        insta::assert_snapshot!(ansi(lines));
    }

    #[cfg(feature = "cli")]
    #[test]
    fn a_label_marked_bold_or_italic_is_drawn_so_in_its_colour() {
        let lines = render("flowchart LR\n  A[\"<b>x</b> y\"] --> B[\"<i>z</i>\"]", 80, &MRK_DARK.palette).unwrap();

        insta::assert_snapshot!(ansi(lines));
    }

    #[cfg(feature = "cli")]
    #[test]
    fn a_styled_edge_is_drawn_heavy_in_the_theme_colour() {
        let lines = render("flowchart LR\n  A --> B\n  linkStyle 0 stroke:#ff0000,stroke-width:4px", 80, &MRK_DARK.palette).unwrap();

        insta::assert_snapshot!(ansi(lines));
    }

    #[cfg(feature = "cli")]
    #[test]
    fn a_dashed_edge_style_is_drawn_dashed_in_the_theme_colour() {
        let lines = render("flowchart LR\n  A --> B\n  linkStyle 0 stroke:#ff0000,stroke-dasharray:3 3", 80, &MRK_DARK.palette).unwrap();

        insta::assert_snapshot!(ansi(lines));
    }

    #[cfg(feature = "cli")]
    #[test]
    fn a_node_given_a_heavy_class_is_drawn_heavy_in_the_theme_colour() {
        let source = "flowchart LR\n  A --> B\n  classDef hot stroke:#ff0000,stroke-width:4px\n  class A hot";
        let lines = render(source, 80, &MRK_DARK.palette).unwrap();

        insta::assert_snapshot!(ansi(lines));
    }

    #[test]
    fn rows_end_on_what_was_drawn() {
        let sources = [
            FLOWCHART,
            "flowchart TD\n  A[a long label here] --> B[b]\n  A --> C[c]\n  style A fill:#ff0000\n  style B fill:#00ff00\n  click B \"https://x\"\n  click A \"https://y\"",
            "flowchart LR\n  subgraph s [Group]\n    A[wide node label] --> B\n  end\n  style s fill:#ff0000\n  click A \"https://x\"\n  click B \"https://y\"",
            "flowchart TD\n  A[\"one<br>two<br>three\"] --> B[b]\n  A --> C\n  style A fill:#ff0000,color:#00ff00\n  style C fill:#0000ff\n  click A \"https://x\"",
        ];

        for source in sources {
            let lines = render(source, 80, &MRK_DARK.palette).unwrap();

            assert!(lines.iter().all(|line| !line.plain().ends_with(' ')), "{source:?}");
        }
    }

    #[test]
    fn drawing_never_exceeds_the_width() {
        let source = "graph LR\n  A[Alpha] --> B[Bravo] --> C[Charlie] --> D[Delta] --> E[Echo] --> F[Foxtrot]";

        for width in [20, 40, 60, 80, 120] {
            match render(source, width, &MRK_DARK.palette) {
                Ok(lines) => assert!(lines.iter().all(|line| line.width() <= width), "width {width}"),
                Err(error) => assert!(error.to_string().starts_with("the drawing needs"), "{error:?}"),
            }
        }
    }

    #[test]
    fn sequence_state_class_er_block_and_architecture_diagrams_draw() {
        let sources = [
            ("sequenceDiagram\n  Alice->>Bob: Hello", "Alice"),
            ("stateDiagram-v2\n  [*] --> Idle\n  Idle --> Busy", "Busy"),
            ("classDiagram\n  Animal <|-- Duck", "Duck"),
            ("erDiagram\n  CUSTOMER ||--o{ ORDER : places", "ORDER"),
            ("block-beta\n  api db\n  api --> db", "api"),
            ("architecture-beta\n  service api(server)[Gateway]\n  service db(database)[Store]\n  api:R --> L:db", "Gateway"),
        ];

        for (source, label) in sources {
            let lines = render(source, 80, &MRK_DARK.palette).unwrap();

            assert!(lines.iter().any(|line| line.plain().contains(label)), "{source:?}");
        }
    }

    #[test]
    fn the_style_and_link_limits_the_spec_gives_are_vt_mermaids() {
        assert_eq!(vt_mermaid::MAX_CLASSES, 200);
        assert_eq!(vt_mermaid::MAX_STYLED_IDS, 200);
        assert_eq!(vt_mermaid::MAX_DECLARATIONS, 100);
        assert_eq!(vt_mermaid::MAX_NODE_CLASSES, 50);
        assert_eq!(vt_mermaid::MAX_URL_BYTES, 2048);
    }

    #[test]
    fn a_kind_vt_mermaid_does_not_draw_is_unsupported() {
        let error = render("pie\n  \"a\" : 1", 80, &MRK_DARK.palette).unwrap_err();

        assert_eq!(error.to_string(), "pie diagrams are not drawn as text yet");
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(matches!(render("not a diagram at all", 80, &MRK_DARK.palette), Err(DiagramError::Invalid(_))));
    }

    #[test]
    fn a_flowchart_with_nothing_after_its_header_has_nothing_to_draw() {
        assert_eq!(render("graph", 80, &MRK_DARK.palette), Err(DiagramError::Empty));
    }

    #[test]
    fn a_clicked_node_shows_its_label_alone() {
        let lines = render("flowchart LR\n a --> b\n click a \"https://x\"", 80, &MRK_DARK.palette).unwrap();

        assert!(lines.iter().all(|line| !line.plain().contains("https")));
    }
}
