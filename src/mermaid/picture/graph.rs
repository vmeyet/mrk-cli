use std::collections::HashMap;

pub use mermaid_rs_renderer::Graph;
use mermaid_rs_renderer::{DiagramKind, Edge};

use super::kind;
use crate::mermaid::DiagramError;
use crate::mermaid::budget::Load;
use crate::mermaid::catch::caught;

/// mermaid-rs-renderer's graph of a diagram, the one a picture lays out and both engines' counts read.
pub fn parsed(source: &str) -> Result<Graph, DiagramError> {
    if !kind::is_known(source) {
        return Err(DiagramError::UnknownKind);
    }
    let parsed = caught(|| mermaid_rs_renderer::parse_mermaid_strict(source))?.map_err(|error| DiagramError::invalid(&error))?;
    Ok(parsed.graph)
}

/// What laying the graph out as a picture costs, or why its count refuses it.
pub fn picture_cost(graph: &Graph) -> Result<usize, DiagramError> {
    let (load, count) = picture_load(graph);
    load.within(count)
}

/// The edges vt-mermaid routes: those of a graph kind, none for a sequence, `None` for a kind it does not draw.
pub fn text_edges(graph: &Graph) -> Option<usize> {
    match graph.kind {
        DiagramKind::Flowchart
        | DiagramKind::Class
        | DiagramKind::State
        | DiagramKind::Er
        | DiagramKind::Block
        | DiagramKind::Architecture => Some(graph.edges.len()),
        DiagramKind::Sequence => Some(0),
        _ => None,
    }
}

fn picture_load(graph: &Graph) -> (Load, usize) {
    let shapes = graph.nodes.len() + graph.edges.len() + graph.subgraphs.len();
    match graph.kind {
        DiagramKind::Flowchart
        | DiagramKind::Class
        | DiagramKind::State
        | DiagramKind::Er
        | DiagramKind::Requirement
        | DiagramKind::Architecture => (Load::Links, shapes + labels(&graph.edges) + doublings(&graph.edges) + graph.state_notes.len()),
        DiagramKind::Sequence | DiagramKind::ZenUML => {
            (Load::Messages, graph.nodes.len() + graph.edges.len() + graph.sequence_notes.len() + frame_parts(graph))
        }
        _ => (Load::Elements, shapes + graph.gitgraph.commits.len() + graph.c4.shapes.len() + graph.c4.rels.len() + chart_marks(graph)),
    }
}

/// Each part of a sequence frame: an `alt` with one `else` is two.
fn frame_parts(graph: &Graph) -> usize {
    graph.sequence_frames.iter().map(|frame| frame.sections.len()).sum()
}

/// What the chart parsers keep outside the nodes: pie slices, timeline periods and their events, and xy chart
/// categories, series and their values.
fn chart_marks(graph: &Graph) -> usize {
    let timeline: usize = graph.timeline.events.iter().map(|period| 1 + period.events.len()).sum();
    let series: usize = graph.xychart.series.iter().map(|series| 1 + series.values.len()).sum();
    graph.pie_slices.len() + timeline + graph.xychart.x_axis_categories.len() + series
}

fn labels(edges: &[Edge]) -> usize {
    edges.iter().flat_map(|edge| [&edge.label, &edge.start_label, &edge.end_label]).filter(|label| label.is_some()).count()
}

/// Edges between the same two nodes route and label around each other, so each costs one more per edge before it.
fn doublings(edges: &[Edge]) -> usize {
    let mut seen: HashMap<(&str, &str), usize> = HashMap::new();
    edges
        .iter()
        .map(|edge| {
            let pair = if edge.from <= edge.to { (edge.from.as_str(), edge.to.as_str()) } else { (edge.to.as_str(), edge.from.as_str()) };
            let earlier = seen.entry(pair).or_default();
            *earlier += 1;
            *earlier - 1
        })
        .sum()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    fn graph(source: &str) -> Graph {
        mermaid_rs_renderer::parse_mermaid(source).unwrap().graph
    }

    fn load_of(source: &str) -> (Load, usize) {
        picture_load(&graph(source))
    }

    #[test]
    fn nodes_edges_labels_subgraphs_and_doubled_edges_are_links() {
        assert_eq!(load_of("graph TD\n  a --> b\n  b --> c"), (Load::Links, 3 + 2));
        assert_eq!(load_of("graph TD\n  a -->|yes| b"), (Load::Links, 2 + 1 + 1));
        assert_eq!(load_of("graph TD\n  subgraph s\n  a --> b\n  end"), (Load::Links, 2 + 1 + 1));
        assert_eq!(load_of("graph TD\n  a --> b\n  b --> a\n  a --> b"), (Load::Links, 2 + 3 + (1 + 2)));
        assert_eq!(load_of("graph TD\n  a & b --> c & d"), (Load::Links, 4 + 4));
        assert_eq!(load_of("classDiagram\n  A --> B").0, Load::Links);
    }

    #[test]
    fn each_kind_counts_what_its_layout_grows_with() {
        assert_eq!(load_of("sequenceDiagram\n  a ->> b: hi\n  b ->> a: ho\n  note over a: x"), (Load::Messages, 2 + 2 + 1));
        assert_eq!(load_of("pie\n  \"a\" : 1").0, Load::Elements);
        assert_eq!(load_of("packet-beta\n  0-15: \"Source\"").0, Load::Elements);
        assert_eq!(load_of("gitGraph\n  commit\n  commit"), (Load::Elements, 2));
    }

    #[test]
    fn what_a_parser_keeps_outside_nodes_and_edges_counts_too() {
        assert_eq!(load_of("pie\n  \"a\" : 1\n  \"b\" : 2"), (Load::Elements, 2));
        assert_eq!(load_of("timeline\n  2001 : a : b\n  2002 : c"), (Load::Elements, 2 + 3));
        assert_eq!(load_of("xychart-beta\n  x-axis [a, b]\n  bar [1, 2]\n  line [3, 4]"), (Load::Elements, 2 + 2 * (1 + 2)));
        assert_eq!(load_of("sequenceDiagram\n  alt x\n  a ->> b: hi\n  else y\n  a ->> b: ho\n  end"), (Load::Messages, 2 + 2 + 2));
        assert_eq!(load_of("stateDiagram-v2\n  a --> b\n  note right of a : n\n  note left of b : m"), (Load::Links, 2 + 1 + 2));
    }

    #[test]
    fn the_text_engine_counts_the_parsed_edges_of_a_graph_kind() {
        assert_eq!(text_edges(&graph("graph TD\n  a --> b --> c\n  d; e")), Some(2));
        assert_eq!(text_edges(&graph("graph TD\n  a & b & c --> d & e & f")), Some(9));
        assert_eq!(text_edges(&graph("erDiagram\n  A ||--o{ B : has")), Some(1));
        assert_eq!(text_edges(&graph("block-beta\n  a b c\n  a --> b\n  b --> c")), Some(2));
        assert_eq!(text_edges(&graph("architecture-beta\n  service a(server)[A]\n  service b(disk)[B]\n  a:R --> L:b")), Some(1));
        assert_eq!(text_edges(&graph("sequenceDiagram\n  a ->> b: hi")), Some(0));
        assert_eq!(text_edges(&graph("pie\n  \"a\" : 1")), None);
    }

    #[test]
    fn parallel_labelled_edges_exhaust_the_budget_quickly() {
        let parallel = graph(&format!("graph TD\n{}", "  a -->|again| b\n".repeat(30)));

        assert_eq!(picture_load(&parallel), (Load::Links, 2 + 30 + 30 + (0..30).sum::<usize>()));
        assert_eq!(picture_cost(&parallel), Err(DiagramError::OverBudget(Load::Links)));
    }
}
