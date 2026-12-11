use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::DiagramError;
#[cfg(feature = "images")]
use super::graph::{self, Graph};
use super::header::header;
use super::label;

/// Mermaid blocks above this size are shown as source.
pub const MAX_SOURCE_BYTES: usize = 64 * 1024;
/// The limits below keep the slowest diagram measured within them under the times `specs/02-security.md` rule 4 gives.
const MAX_LINKS: usize = 150;
const MAX_MESSAGES: usize = 400;
const MAX_ELEMENTS: usize = 600;
/// vt-mermaid refuses more, after reading the source up to the first edge over.
const MAX_EDGES: usize = vt_mermaid::MAX_EDGES;
/// Every row of a sequence crosses all its participants, of a git graph all its branches: a picture of more than this
/// many would be shrunk past reading, and vt-mermaid draws at most 50 participants.
const MAX_LANES: usize = 200;
/// What a document's diagrams may cost together, in milliseconds of layout at the slowest rate measured for what
/// each one counts; a diagram that does not fit what is left shows as source.
pub const MAX_DOCUMENT_COST_MS: usize = 12_000;
/// What any diagram costs at least, its fixed work aside from the layout: at most this many diagrams fit a document.
const MIN_COST_MS: usize = 5;
/// The most diagrams a document lays out.
pub const MAX_DOCUMENT_DIAGRAMS: usize = MAX_DOCUMENT_COST_MS / MIN_COST_MS;
/// What a picture costs on top of its layout: fitting and drawing it.
#[cfg(feature = "images")]
const PICTURE_COST_MS: usize = 20;
/// What vt-mermaid's text costs on top of a graph's edges, and what a sequence costs: 990 messages across 50
/// participants took 33 ms.
const TEXT_COST_MS: usize = 60;
/// What a graph as text costs at most: vt-mermaid's layout and routing budget of 6 million steps took at most 0.5 s.
const MAX_TEXT_COST_MS: usize = 500;
/// An edge walled in is searched for over the whole grid, so few edges may take long: 8 took 113 ms, 24 took 240 ms.
const TEXT_EDGE_COST_MS: usize = 8;

/// What a diagram's layout time grows with, counted before an engine lays it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(feature = "images"), expect(dead_code, reason = "only the picture engine counts links, messages and elements"))]
pub enum Load {
    /// Nodes, edges, edge labels, subgraphs, state notes, and every edge doubling another between the same two nodes,
    /// once per earlier one: what the layered layout routes around.
    Links,
    /// Participants, messages, notes and frame parts of a sequence diagram.
    Messages,
    /// Nodes, edges, subgraphs, commits, C4 shapes and relations, and chart marks, for the diagrams laid out in rows or
    /// rings.
    Elements,
    /// Edges of a flowchart, class, state, ER, block or architecture diagram, which vt-mermaid routes on a grid:
    /// `a & b --> c & d` is four.
    Edges,
    /// Participants of a sequence diagram or branches of a git graph, the columns every row crosses.
    Lanes,
}

impl Load {
    pub fn limit(self) -> usize {
        match self {
            Self::Links => MAX_LINKS,
            Self::Messages => MAX_MESSAGES,
            Self::Elements => MAX_ELEMENTS,
            Self::Edges => MAX_EDGES,
            Self::Lanes => MAX_LANES,
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::Links => "links",
            Self::Messages => "messages",
            Self::Elements => "elements",
            Self::Edges => "edges",
            Self::Lanes => "participants or branches",
        }
    }

    /// The slowest layout measured for that many, in milliseconds: the layered engines slow down per unit as the
    /// diagram grows (145 links between random nodes took 3.1 s, 51 took 0.27 s), the row-by-row ones do not.
    fn cost_ms(self, count: usize) -> usize {
        match self {
            Self::Links => count * count / 7,
            Self::Edges => (TEXT_COST_MS + count * TEXT_EDGE_COST_MS).min(MAX_TEXT_COST_MS),
            Self::Messages | Self::Elements | Self::Lanes => count,
        }
    }

    pub(super) fn within(self, count: usize) -> Result<usize, DiagramError> {
        if count > self.limit() { Err(DiagramError::OverBudget(self)) } else { Ok(self.cost_ms(count)) }
    }
}

/// A diagram cleaned and parsed once, with what each engine's count says of it: layout time grows much faster than
/// the source, which its 64 KiB cap alone does not bound.
pub struct Diagram {
    /// The source with its labels cleaned for vt-mermaid, which draws their emphasis.
    text_source: Arc<str>,
    /// mermaid-rs-renderer's graph and what it costs as a picture, or why the picture is refused.
    #[cfg(feature = "images")]
    picture: Result<(Arc<Graph>, usize), DiagramError>,
    /// What it costs as vt-mermaid's text, or why the text is refused.
    text: Result<usize, DiagramError>,
}

impl Diagram {
    /// Refuses, for both engines and before parsing, a block too large to read or naming too many lanes, counted on the
    /// cleaned labels.
    #[cfg(feature = "images")]
    pub fn new(source: &str) -> Result<Self, DiagramError> {
        let cleaned = cleaned(source)?;
        let graph = graph::parsed(&cleaned);
        let edges = graph.as_ref().map_or_else(|_| scanned_edges(&cleaned), graph::text_edges);
        let picture = graph.and_then(|graph| graph::picture_cost(&graph).map(|cost| (Arc::new(graph), cost)));
        Ok(Self { text_source: label::clean_for_text(source).into(), picture, text: text_cost(edges) })
    }

    /// Refuses a block too large to read or naming too many lanes, counted on the cleaned labels.
    #[cfg(not(feature = "images"))]
    pub fn new(source: &str) -> Result<Self, DiagramError> {
        let cleaned = cleaned(source)?;
        Ok(Self { text_source: label::clean_for_text(source).into(), text: text_cost(scanned_edges(&cleaned)) })
    }

    pub fn text_source(&self) -> Arc<str> {
        Arc::clone(&self.text_source)
    }

    /// The graph to lay out as a picture, unless its count refuses one.
    #[cfg(feature = "images")]
    pub fn picture_graph(&self) -> Result<Arc<Graph>, DiagramError> {
        self.picture.as_ref().map(|(graph, _)| Arc::clone(graph)).map_err(Clone::clone)
    }

    /// Refuses what vt-mermaid would take too long to lay out: counted on mermaid-rs-renderer's graph when it parses
    /// the diagram, else on a scan of the source, since vt-mermaid reads syntax mermaid-rs-renderer refuses.
    pub fn admit_text(&self) -> Result<(), DiagramError> {
        self.text.as_ref().map(|_| ()).map_err(Clone::clone)
    }

    /// What drawing it costs its document: as a picture when pictures are drawn and its count allows one, else as
    /// text; at least `MIN_COST_MS`, even when both counts refuse it, since parsing it took time.
    pub fn cost(&self, pictures: bool) -> usize {
        let picture = self.picture_cost().filter(|_| pictures);
        picture.or_else(|| self.text.as_ref().ok().copied()).map_or(MIN_COST_MS, |cost| cost.max(MIN_COST_MS))
    }

    #[cfg(feature = "images")]
    fn picture_cost(&self) -> Option<usize> {
        self.picture.as_ref().ok().map(|(_, cost)| cost + PICTURE_COST_MS)
    }

    #[cfg(not(feature = "images"))]
    #[expect(clippy::unused_self, reason = "a build without pictures draws none, whatever the diagram")]
    fn picture_cost(&self) -> Option<usize> {
        None
    }
}

/// The diagrams of one document its budget lets through, in reading order, each distinct source counted once since
/// the cache keeps what a repeated one costs: each that fits what is left of the budget, none read once nothing can
/// fit. A block refused before parsing costs nothing and keeps its refusal.
pub struct Allowance(HashMap<String, Result<Diagram, DiagramError>>);

impl Allowance {
    pub fn new(sources: impl IntoIterator<Item = String>, pictures: bool) -> Self {
        let mut diagrams = HashMap::new();
        let mut left = MAX_DOCUMENT_COST_MS;
        let mut sources = sources.into_iter();
        while left >= MIN_COST_MS
            && let Some(source) = sources.next()
        {
            if diagrams.contains_key(&source) {
                continue;
            }
            let diagram = Diagram::new(&source);
            let cost = diagram.as_ref().map_or(0, |diagram| diagram.cost(pictures));
            let admitted = if cost <= left {
                left -= cost;
                diagram
            } else {
                Err(DiagramError::OverDocumentBudget)
            };
            diagrams.insert(source, admitted);
        }
        Self(diagrams)
    }

    pub fn admit(&self, source: &str) -> Result<&Diagram, DiagramError> {
        self.0.get(source).ok_or(DiagramError::OverDocumentBudget)?.as_ref().map_err(Clone::clone)
    }
}

fn cleaned(source: &str) -> Result<String, DiagramError> {
    sized(source)?;
    let cleaned = label::clean(source);
    readable(&cleaned)?;
    Ok(cleaned)
}

fn sized(source: &str) -> Result<(), DiagramError> {
    if source.len() > MAX_SOURCE_BYTES { Err(DiagramError::Oversized) } else { Ok(()) }
}

fn readable(source: &str) -> Result<(), DiagramError> {
    Load::Lanes.within(scanned_lanes(source)).map(|_| ())
}

/// vt-mermaid spends nearly all its time routing the edges of a graph kind, draws a sequence row after row, and refuses
/// any other kind at once.
fn text_cost(edges: Option<usize>) -> Result<usize, DiagramError> {
    edges.map_or(Ok(MIN_COST_MS), |edges| Load::Edges.within(edges))
}

/// The edges vt-mermaid routes as `graph::text_edges` counts them, the keyword read by prefix with case ignored, so the
/// count covers every source vt-mermaid reads as that kind.
fn scanned_edges(source: &str) -> Option<usize> {
    let keyword = header(source)?.to_ascii_lowercase();
    let opens_on = |kinds: &[&str]| kinds.iter().any(|kind| keyword.starts_with(kind));
    if opens_on(&["sequencediagram"]) {
        return Some(0);
    }
    let arrows: &[&str] = if opens_on(&["classdiagram", "erdiagram"]) {
        &DOTTED_ARROWS
    } else if opens_on(&["graph", "flowchart", "statediagram", "block", "architecture"]) {
        &ARROWS
    } else {
        return None;
    };
    Some(statements(source).skip(1).map(|statement| edges_in(&statement, arrows)).sum())
}

/// mermaid-rs-renderer's parser looks each participant or branch up among those already met, so its time grows with
/// the square of the lanes: a scan counts the names first, those a message or a declaration gives, `participant A as Alice` being `A`
/// and a git graph starting on `main`.
fn scanned_lanes(source: &str) -> usize {
    let keyword = header(source).and_then(|header| header.split_whitespace().next()).unwrap_or_default().to_ascii_lowercase();
    let names: HashSet<String> = if keyword.starts_with("sequencediagram") {
        statements(source).skip(1).flat_map(|statement| participants(&statement)).collect()
    } else if keyword.starts_with("gitgraph") {
        statements(source).filter_map(|statement| declared(&statement, &["branch"])).chain(["main".to_owned()]).collect()
    } else {
        HashSet::new()
    };
    names.len()
}

/// The participants a sequence statement names: the one it declares, or those either side of a message's arrows.
fn participants(statement: &str) -> Vec<String> {
    if let Some(name) = declared(statement.trim_start_matches("create "), &["participant", "actor"]) {
        return vec![name];
    }
    let before_text = statement.split_once(':').map_or(statement, |(before, _)| before);
    let sides = sides(before_text, &SEQUENCE_ARROWS);
    if sides.len() < 2 {
        return Vec::new();
    }
    sides.iter().map(|side| side.trim().trim_start_matches(['+', '-']).to_owned()).filter(|name| !name.is_empty()).collect()
}

/// The word after the keyword a statement opens on, when it is one of `keywords`.
fn declared(statement: &str, keywords: &[&str]) -> Option<String> {
    let mut words = statement.split_whitespace();
    let keyword = words.next()?;
    if keywords.iter().any(|candidate| candidate.eq_ignore_ascii_case(keyword)) { words.next().map(str::to_owned) } else { None }
}

/// Longest first, so a shorter arrow never splits a longer one.
const SEQUENCE_ARROWS: [&str; 10] = ["<<-->>", "<<->>", "-->>", "->>", "-->", "->", "--x", "-x", "--)", "-)"];
const ARROWS: [&str; 3] = ["--", "==", "-."];
const DOTTED_ARROWS: [&str; 2] = ["--", ".."];
const ARROW_MARK: char = '\u{0}';

/// One edge per pair of nodes either side of each arrow: `a & b --> c & d --> e` is four then two.
fn edges_in(statement: &str, arrows: &[&str]) -> usize {
    let nodes: Vec<usize> = sides(statement, arrows).iter().map(|side| side.split('&').count()).collect();
    nodes.windows(2).map(|pair| pair[0] * pair[1]).sum()
}

/// The text between the arrows of a statement, `arrows` matched in their order.
fn sides(statement: &str, arrows: &[&str]) -> Vec<String> {
    let marked = arrows.iter().fold(statement.to_owned(), |marked, arrow| marked.replace(arrow, &ARROW_MARK.to_string()));
    marked.split(ARROW_MARK).map(str::to_owned).collect()
}

/// The statements of a diagram: split on newlines and semicolons, with every carriage return deleted.
fn statements(source: &str) -> impl Iterator<Item = String> {
    let statements: Vec<String> = source
        .replace('\r', "")
        .split(['\n', ';'])
        .map(str::trim)
        .filter(|statement| !statement.is_empty() && !statement.starts_with("%%"))
        .map(str::to_owned)
        .collect();
    statements.into_iter()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    fn edges(count: usize, edge: impl Fn(usize) -> String) -> String {
        format!("graph TD\n{}", (0..count).map(|index| format!("  {}\n", edge(index))).collect::<String>())
    }

    fn chain(count: usize, name: &str) -> String {
        edges(count, |index| format!("{name}{index} --> {name}{}", index + 1))
    }

    /// A sequence of `count` participants, each named by a message.
    fn messaged(count: usize) -> String {
        format!("sequenceDiagram\n{}", (1..count).map(|index| format!("  p{} ->> p{index}: m\n", index - 1)).collect::<String>())
    }

    fn boxed(count: usize) -> String {
        messaged(count).replace("sequenceDiagram\n", "sequenceDiagram\n  box Front\n    participant p0\n  end\n")
    }

    /// A git graph of `count` branches, `main` included.
    fn branched(count: usize) -> String {
        format!("gitGraph\n{}", (1..count).map(|index| format!("  branch b{index}\n  commit\n")).collect::<String>())
    }

    fn admit_text(source: &str) -> Result<(), DiagramError> {
        Diagram::new(source)?.admit_text()
    }

    fn cost(source: &str, pictures: bool) -> usize {
        Diagram::new(source).map_or(0, |diagram| diagram.cost(pictures))
    }

    fn admitted(allowance: &Allowance, sources: &[String]) -> Vec<bool> {
        sources.iter().map(|source| allowance.admit(source).is_ok()).collect()
    }

    #[test]
    fn a_diagram_costs_what_the_engine_that_draws_it_counts() {
        let flowchart = chain(40, "a");

        #[cfg(feature = "images")]
        assert_eq!(cost(&flowchart, true), Load::Links.cost_ms(41 + 40) + PICTURE_COST_MS);
        assert_eq!(cost(&flowchart, false), Load::Edges.cost_ms(40));
        assert_eq!(cost(&format!("sequenceDiagram\n{}", "  a ->> b: hi\n".repeat(1000)), false), TEXT_COST_MS);
        assert_eq!(cost("pie\n  \"a\" : 1", false), MIN_COST_MS);
    }

    #[test]
    fn a_graph_as_text_costs_what_its_walled_in_edges_may_take() {
        assert_eq!(cost(&chain(8, "a"), false), TEXT_COST_MS + 8 * TEXT_EDGE_COST_MS);
        assert_eq!(cost(&chain(MAX_EDGES, "a"), false), MAX_TEXT_COST_MS);
    }

    #[test]
    fn a_diagram_both_engines_refuse_costs_little() {
        assert_eq!(cost(&chain(200, "a"), true), MIN_COST_MS);
        assert_eq!(cost(&"%%\n".repeat(MAX_SOURCE_BYTES), true), 0);
    }

    #[test]
    fn each_diagram_that_fits_what_is_left_of_the_budget_is_let_through_in_reading_order() {
        let large = |name: &str| chain(40, name);
        let large_cost = cost(&large("a"), false);
        let fitting = MAX_DOCUMENT_COST_MS / large_cost;
        let sources: Vec<String> = (0..=fitting).map(|index| large(&format!("d{index}_"))).chain([chain(1, "small")]).collect();

        let allowance = Allowance::new(sources.clone(), false);

        let expected: Vec<bool> = (0..=fitting).map(|index| index < fitting).chain([true]).collect();
        assert_eq!(admitted(&allowance, &sources), expected);
        assert_eq!(allowance.admit(&large("z")).err(), Some(DiagramError::OverDocumentBudget));
    }

    #[test]
    fn a_repeated_diagram_costs_its_document_once() {
        let large = chain(MAX_EDGES, "a");
        let repeats = MAX_DOCUMENT_COST_MS / cost(&large, false) + 1;
        let last = chain(MAX_EDGES, "b");

        let allowance = Allowance::new(std::iter::repeat_n(large.clone(), repeats).chain([last.clone()]), false);

        assert_eq!(admitted(&allowance, &[large, last]), [true, true]);
    }

    #[test]
    fn a_document_lets_through_at_most_its_diagram_count() {
        let allowance = Allowance::new((0..2 * MAX_DOCUMENT_DIAGRAMS).map(|index| format!("pie\n  \"n{index}\" : 1")), false);

        assert_eq!(allowance.0.values().filter(|diagram| diagram.is_ok()).count(), MAX_DOCUMENT_DIAGRAMS);
    }

    #[test]
    fn a_spent_budget_reads_no_further_diagram() {
        let spending = (0..MAX_DOCUMENT_DIAGRAMS).map(|index| format!("pie\n  \"n{index}\" : 1"));
        let unread = std::iter::from_fn(|| -> Option<String> { panic!("a diagram read after the budget was spent") });

        let allowance = Allowance::new(spending.chain(unread), false);

        assert_eq!(allowance.0.values().filter(|diagram| diagram.is_ok()).count(), MAX_DOCUMENT_DIAGRAMS);
    }

    #[test]
    fn diagrams_parsed_then_refused_by_both_counts_still_spend_the_budget() {
        let refused = (0..MAX_DOCUMENT_DIAGRAMS).map(|index| chain(MAX_EDGES + 1, &format!("d{index}_")));
        let unread = std::iter::from_fn(|| -> Option<String> { panic!("a diagram read after the budget was spent") });

        let allowance = Allowance::new(refused.chain(unread), false);

        assert_eq!(allowance.0.len(), MAX_DOCUMENT_DIAGRAMS);
    }

    #[test]
    fn oversized_source_is_refused_before_parsing() {
        assert_eq!(sized(&"%%\n".repeat(MAX_SOURCE_BYTES)), Err(DiagramError::Oversized));
    }

    #[test]
    fn a_graph_at_the_edge_limit_passes_the_text_gate_and_one_more_is_refused() {
        assert_eq!(admit_text(&chain(MAX_EDGES, "n")), Ok(()));
        assert_eq!(admit_text(&chain(MAX_EDGES + 1, "n")), Err(DiagramError::OverBudget(Load::Edges)));
    }

    #[test]
    fn block_and_architecture_diagrams_at_the_edge_limit_pass_and_one_more_is_refused() {
        fn block(count: usize) -> String {
            format!("block-beta\n{}", (0..count).map(|index| format!("  n{index} --> n{}\n", index + 1)).collect::<String>())
        }
        fn architecture(count: usize) -> String {
            let services: String = (0..=count).map(|index| format!("  service n{index}(server)[N]\n")).collect();
            let edges: String = (0..count).map(|index| format!("  n{index}:R --> L:n{}\n", index + 1)).collect();
            format!("architecture-beta\n{services}{edges}")
        }

        for diagram in [block, architecture] {
            assert_eq!(admit_text(&diagram(MAX_EDGES)), Ok(()));
            assert_eq!(admit_text(&diagram(MAX_EDGES + 1)), Err(DiagramError::OverBudget(Load::Edges)));
        }
    }

    #[test]
    fn the_scan_for_syntax_mermaid_rs_renderer_refuses_counts_every_fanned_out_edge() {
        assert_eq!(scanned_edges("graph TD\n  a --> b --> c\n  %% a comment\n  d; e"), Some(2));
        assert_eq!(scanned_edges("graph TD\n  a & b & c --> d & e --> f"), Some(3 * 2 + 2));
        assert_eq!(scanned_edges(&format!("sequenceDiagram\n{}", "  a ->> b: hi\n".repeat(1000))), Some(0));
        assert_eq!(scanned_edges("pie\n  \"a--b\" : 1"), None);
        assert_eq!(scanned_edges("block-beta\n  a b\n  a --> b"), Some(1));
        assert_eq!(scanned_edges("architecture-beta\n  service a(server)[A]\n  a:L -- R:b\n  a:T --> B:c"), Some(2));
        assert_eq!(scanned_edges("%% why\nclassDiagram\n  class A {\n    +f() int\n  }\n  A & C --> B\n  B ..> C"), Some(3));
    }

    #[test]
    fn lanes_over_the_limit_are_refused_before_parsing() {
        fn declared(count: usize) -> String {
            format!("sequenceDiagram\n{}", (0..count).map(|index| format!("  actor p{index} as Person {index}\n")).collect::<String>())
        }
        fn fronted(count: usize) -> String {
            format!("---\ntitle: Lanes\n---\n{}", messaged(count))
        }

        for lanes in [messaged, boxed, branched, declared, fronted] {
            assert_eq!(readable(&lanes(MAX_LANES)), Ok(()));
            assert_eq!(readable(&lanes(MAX_LANES + 1)), Err(DiagramError::OverBudget(Load::Lanes)));
        }
    }

    #[test]
    fn the_lane_scan_counts_each_participant_once_whatever_names_it() {
        let source = "sequenceDiagram\n  autonumber\n  create participant A\n  actor U as User\n  U->>+A: hi\n  A-->>-U: ok\n  \
                      A-)B: async\n  B--xU: lost\n  U<<->>A: both\n  note over A,B: n\n  loop every minute\n  A->>A: tick\n  end";

        assert_eq!(scanned_lanes(source), 3);
        assert_eq!(scanned_lanes("gitGraph\n  commit\n  branch dev\n  checkout main\n  branch dev"), 2);
        assert_eq!(scanned_lanes(&chain(MAX_LANES + 1, "n")), 0);
    }

    #[test]
    fn syntax_mermaid_rs_renderer_refuses_passes_the_text_gate() {
        assert_eq!(admit_text("classDiagram\n  class Shape {\n    <<interface>>\n    +area() double\n  }"), Ok(()));
    }

    #[cfg(feature = "images")]
    mod pictures {
        use super::*;

        fn picture_graph(source: &str) -> Result<Arc<Graph>, DiagramError> {
            Diagram::new(source)?.picture_graph()
        }

        #[test]
        fn invalid_source_is_an_error() {
            assert!(matches!(picture_graph("graph TD\n  A -->"), Err(DiagramError::Invalid(_))));
        }

        #[test]
        fn a_kind_mrk_does_not_know_never_reaches_the_picture_parser() {
            assert_eq!(picture_graph("roadmap-beta\n  step one").err(), Some(DiagramError::UnknownKind));
            assert_eq!(picture_graph("hello").err(), Some(DiagramError::UnknownKind));
            assert_eq!(picture_graph("blocks-beta\n  a").err(), Some(DiagramError::UnknownKind));
        }

        #[test]
        fn a_parser_panic_is_a_crash_costing_what_the_text_counts() {
            let panicking = "architecture-beta\n group )g(cloud)[G]";

            assert_eq!(picture_graph(panicking).unwrap_err(), DiagramError::Crashed);
            assert_eq!(cost(panicking, true), Load::Edges.cost_ms(0));
        }

        #[test]
        fn a_chart_over_its_count_is_refused_as_a_picture() {
            let pie = format!("pie\n{}", (0..=MAX_ELEMENTS).map(|index| format!("  \"s{index}\" : 1\n")).collect::<String>());

            assert_eq!(picture_graph(&pie).err(), Some(DiagramError::OverBudget(Load::Elements)));
        }

        #[test]
        fn a_diagram_at_its_limit_passes_and_one_more_is_refused() {
            assert!(picture_graph(&chain(MAX_LINKS / 2 - 1, "n")).is_ok());
            assert_eq!(picture_graph(&chain(MAX_LINKS / 2 + 1, "n")).unwrap_err(), DiagramError::OverBudget(Load::Links));
        }

        #[test]
        fn fanned_out_edges_hidden_on_one_line_are_refused_by_both_engines() {
            let fanned = edges(17, |index| format!("a{index} & b{index} & c{index} --> d{index} & e{index} & f{index}"));

            assert_eq!(picture_graph(&fanned).unwrap_err(), DiagramError::OverBudget(Load::Links));
            assert_eq!(admit_text(&fanned), Err(DiagramError::OverBudget(Load::Edges)));
        }
    }
}
