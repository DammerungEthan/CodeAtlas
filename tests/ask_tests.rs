//! Questions asked to the graph: why a link is not resolved, and what reaches
//! a function.

use codeatlas::{
    analyzer::{Analysis, Language, analyze_with_language},
    graph::{
        self, CodeGraph, Journey, Start, StepKind, follow, impact, path,
        petgraph::graph::NodeIndex, reading_order,
    },
    models::{Confidence, Reason, Why},
};

fn analyze(source: &str, language: Language) -> Analysis {
    analyze_with_language(source, language).unwrap()
}

/// The reason of the call on a line.
fn reason(analysis: &Analysis, line: usize) -> Option<(Why, Option<usize>)> {
    analysis
        .calls
        .iter()
        .find(|c| c.location.start_line == line)
        .unwrap()
        .reason
        .map(|Reason { why, line }| (why, line))
}

#[test]
fn javascript_reasons_point_at_their_evidence() {
    let a = analyze(
        "function a() {}
function b() {}
a();
a = other;
const h = b;
h();
missing();
function c(f) { f(); }
",
        Language::JavaScript,
    );
    assert_eq!(reason(&a, 3), Some((Why::Reassigned, Some(4))));
    assert_eq!(reason(&a, 6), Some((Why::ThroughVariable, Some(5))));
    assert_eq!(reason(&a, 7), Some((Why::NotDefinedHere, None)));
    assert_eq!(reason(&a, 8), Some((Why::ValueCall, None)));
}

#[test]
fn python_reasons() {
    let a = analyze(
        "@wrap
def a():
    pass

class Store:
    def add(self):
        pass

a()
store = Store()
store.add()
",
        Language::Python,
    );
    assert_eq!(reason(&a, 9), Some((Why::Decorated, Some(2))));
    assert_eq!(reason(&a, 11), Some((Why::BuiltObject, Some(10))));
}

#[test]
fn cpp_reasons() {
    let a = analyze(
        "struct Shape { virtual void draw() {} };
void paint(Shape& s) { s.draw(); }
void f(int) {}
void f(double) {}
void g() { f(1); }
",
        Language::Cpp,
    );
    assert_eq!(reason(&a, 2), Some((Why::Virtual, None)));
    assert_eq!(reason(&a, 5).map(|r| r.0), Some(Why::Overload));
}

#[test]
fn a_syntax_error_is_the_reason_for_doubting_a_plain_call() {
    let a = analyze("function a() {}\na();\n)(\n", Language::JavaScript);
    assert_eq!(reason(&a, 2), Some((Why::SyntaxErrors, Some(3))));
}

#[test]
fn only_what_is_not_resolved_has_a_reason() {
    for (language, source) in [
        (Language::JavaScript, include_str!("../examples/library.js")),
        (Language::Python, include_str!("fixtures/example.py")),
        (Language::Cpp, include_str!("fixtures/example.cpp")),
    ] {
        let a = analyze(source, language);
        for call in &a.calls {
            assert_eq!(
                call.reason.is_none(),
                call.confidence == Confidence::Resolved,
                "{call:?}"
            );
        }
        for flow in &a.flows {
            assert_eq!(
                flow.reason.is_none(),
                flow.confidence == Confidence::Resolved,
                "{flow:?}"
            );
        }
    }
}

#[test]
fn impact_separates_certain_callers_from_possible_ones() {
    let a = analyze(
        "function target() { target(); }
function direct() { target(); }
function far() { direct(); }
const alias = target;
function maybe() { alias(); }
function above() { maybe(); }
function apart() {}
",
        Language::JavaScript,
    );
    let g = graph::build(&a);
    let found = impact(&g, NodeIndex::new(0));
    let names = |list: &[codeatlas::graph::Reached]| {
        list.iter()
            .map(|r| (g[r.node].name.clone(), r.distance))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&found.certain),
        [("direct".to_owned(), 1), ("far".to_owned(), 2)]
    );
    assert_eq!(
        names(&found.uncertain),
        [("maybe".to_owned(), 1), ("above".to_owned(), 2)]
    );
    assert_eq!(impact(&g, NodeIndex::new(5)), Default::default());
}

fn built(source: &str, language: Language) -> (Analysis, CodeGraph) {
    let analysis = analyze(source, language);
    let graph = graph::build(&analysis);
    (analysis, graph)
}

fn node(graph: &CodeGraph, name: &str) -> NodeIndex {
    graph
        .node_indices()
        .find(|&n| graph[n].name == name)
        .unwrap()
}

#[test]
fn a_path_is_the_shortest_chain_of_calls_and_prefers_resolved_ones() {
    let (_, g) = built(
        "function a() { b(); const h = d; h(); }
function b() { c(); }
function c() { d(); }
function d() {}
",
        Language::JavaScript,
    );
    let found = path(&g, node(&g, "a"), node(&g, "d")).unwrap();
    assert!(found.certain);
    assert_eq!(found.calls.len(), 3);
    assert_eq!(found.trail(&g).nodes.len(), 4);
    assert!(path(&g, node(&g, "d"), node(&g, "a")).is_none());

    let (_, g) = built(
        "function a() { const h = d; h(); }\nfunction d() {}\n",
        Language::JavaScript,
    );
    let found = path(&g, node(&g, "a"), node(&g, "d")).unwrap();
    assert!(!found.certain);
    assert_eq!(found.calls.len(), 1);
}

/// `(kind, from, to, receiving parameter)` of every step.
fn steps(graph: &CodeGraph, journey: &Journey) -> Vec<(StepKind, String, String, String)> {
    journey
        .steps
        .iter()
        .map(|s| {
            (
                s.kind,
                graph[s.from].name.clone(),
                graph[s.to].name.clone(),
                s.parameter.clone().unwrap_or_default(),
            )
        })
        .collect()
}

fn step(kind: StepKind, from: &str, to: &str, name: &str) -> (StepKind, String, String, String) {
    (kind, from.to_owned(), to.to_owned(), name.to_owned())
}

#[test]
fn a_parameter_is_followed_into_calls_and_back_out() {
    let (a, g) = built(
        "function keep(first, value) { return value; }
function start(input) {
  const kept = keep(0, input);
  show(kept);
}
function other() { const x = keep(1, 2); show(x); }
",
        Language::JavaScript,
    );
    let journey = follow(
        &a,
        &g,
        &Start::Parameter {
            function: 1,
            name: "input".into(),
        },
    );
    assert_eq!(
        steps(&g, &journey),
        [
            step(StepKind::Into, "start", "keep", "value"),
            step(StepKind::Back, "keep", "start", ""),
            step(StepKind::Lost, "keep", "show", ""),
        ]
    );
    // The other caller of `keep` does not get this value.
    assert!(!journey.trail.nodes.contains(&node(&g, "other")));
}

#[test]
fn a_result_is_followed_through_the_functions_that_return_it() {
    let (a, g) = built(
        "function make() { return 1; }
function wrap() { return make(); }
function use_it(x) {}
function main() { const v = wrap(); use_it(v); }
",
        Language::JavaScript,
    );
    let journey = follow(&a, &g, &Start::Result { function: 0 });
    let found = steps(&g, &journey);
    assert!(found.contains(&step(StepKind::Back, "make", "wrap", "")));
    assert!(found.contains(&step(StepKind::Back, "wrap", "main", "")));
    assert!(found.contains(&step(StepKind::Into, "wrap", "use_it", "x")));
}

#[test]
fn python_arguments_skip_self_and_match_keywords() {
    let (a, g) = built(
        "class Store:
    def add(self, item, extra=None):
        pass

    def put(self, value):
        self.add(value)

def named(value):
    target(b=value)

def target(a, b: int = 0):
    pass
",
        Language::Python,
    );
    let from = |name: &str| {
        let function = a.functions.iter().position(|f| f.name.ends_with(name));
        let start = Start::Parameter {
            function: function.unwrap(),
            name: "value".into(),
        };
        follow(&a, &g, &start)
    };
    let received = |journey: &Journey| journey.steps[0].parameter.clone();
    assert_eq!(received(&from("put")).as_deref(), Some("item"));
    assert_eq!(received(&from("named")).as_deref(), Some("b"));
}

#[test]
fn cpp_arguments_reach_typed_parameters() {
    let (a, g) = built(
        "#include <string>
void sink(const std::string& text) {}
void f(std::string s) { sink(s); }
",
        Language::Cpp,
    );
    let start = Start::Parameter {
        function: 1,
        name: "s".into(),
    };
    let journey = follow(&a, &g, &start);
    assert_eq!(
        steps(&g, &journey),
        [step(StepKind::Into, "f", "sink", "text")]
    );
}

#[test]
fn a_value_stops_after_a_spread_argument() {
    let (a, g) = built(
        "function target(a, b) {}
function f(rest, value) { target(...rest, value); }
",
        Language::JavaScript,
    );
    let start = Start::Parameter {
        function: 1,
        name: "value".into(),
    };
    let journey = follow(&a, &g, &start);
    assert_eq!(
        steps(&g, &journey),
        [step(StepKind::Lost, "f", "target", "")]
    );
}

#[test]
fn reading_order_lists_every_function_once_even_with_recursion() {
    let (_, g) = built(
        "function main() { first(); second(); }
function first() { leaf(); }
function second() { second(); leaf(); }
function leaf() {}
main();
",
        Language::JavaScript,
    );
    let names = |callers_first| -> Vec<&str> {
        reading_order(&g, callers_first)
            .into_iter()
            .map(|n| g[n].name.as_str())
            .collect()
    };
    assert_eq!(names(false), ["leaf", "first", "second", "main"]);
    assert_eq!(names(true), ["main", "first", "second", "leaf"]);
}

#[test]
fn reading_order_starts_at_what_the_file_runs() {
    let (_, g) = built(
        "function unused() {}\nfunction main() {}\nfunction other() {}\nmain();\n",
        Language::JavaScript,
    );
    let first = reading_order(&g, true)[0];
    assert_eq!(g[first].name, "main");
}
