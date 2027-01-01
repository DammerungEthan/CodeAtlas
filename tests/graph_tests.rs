use codeatlas::{
    analyzer::analyze,
    graph::{CodeGraph, EdgeKind, NodeCategory, build, layout, petgraph::visit::EdgeRef},
    models::Confidence::{self, Partial, Resolved, Unresolved},
};

fn graph(source: &str) -> CodeGraph {
    let analysis = analyze(source).unwrap();
    assert!(analysis.syntax_issues.is_empty(), "invalid test source");
    build(&analysis)
}

/// Call edges as `(caller, callee, confidence)` in source order.
fn edges(graph: &CodeGraph) -> Vec<(&str, &str, Confidence)> {
    graph
        .edge_references()
        .filter(|e| e.weight().kind == EdgeKind::Call)
        .map(|e| {
            (
                graph[e.source()].name.as_str(),
                graph[e.target()].name.as_str(),
                e.weight().confidence,
            )
        })
        .collect()
}

fn category(graph: &CodeGraph, name: &str) -> NodeCategory {
    graph
        .node_weights()
        .find(|n| n.name == name)
        .unwrap()
        .category
}

#[test]
fn direct_and_nested_calls() {
    let g = graph(
        "function a() {}\nconst b = (x) => x;\nfunction main() { b(a()); }\nmain();\nmain();",
    );
    assert_eq!(
        edges(&g),
        [
            ("main", "b", Resolved),
            ("main", "a", Resolved),
            ("(top level)", "main", Resolved),
            ("(top level)", "main", Resolved),
        ]
    );
    assert_eq!(category(&g, "(top level)"), NodeCategory::EntryPoint);
    assert_eq!(g.node_count(), 4);
}

#[test]
fn hoisting_recursion_and_immediate_calls() {
    let g = graph(
        "run();\nfunction run() { run(); }\nconst f = function self() { self(); };\n(() => {})();",
    );
    assert_eq!(
        edges(&g),
        [
            ("(top level)", "run", Resolved),
            ("run", "run", Resolved),
            ("f", "f", Resolved),
            ("(top level)", "anonymous@4:2", Resolved),
        ]
    );
}

#[test]
fn shadowed_names_are_not_connected() {
    let g = graph(
        "function save() {}\n\
         function a(save) { save(); }\n\
         function b() { const save = pick(); save(); }\n\
         function c({ save }) { save(); }\n\
         function d() { for (const save of list) save(); }\n\
         function e() { try {} catch (save) { save(); } }",
    );
    for (_, callee, confidence) in edges(&g) {
        assert_eq!(confidence, Unresolved, "{callee}");
    }
    assert!(g.edge_references().all(|e| e.target().index() != 0));
    // Each unknown local gets its own node; `pick` is external.
    assert_eq!(g.node_count(), 6 + 5 + 1);
}

#[test]
fn inner_functions_are_not_visible_outside() {
    let g = graph("function outer() { function inner() {} inner(); }\ninner();");
    assert_eq!(
        edges(&g),
        [
            ("outer", "inner", Resolved),
            ("(top level)", "inner", Unresolved),
        ]
    );
    assert_eq!(g.node_count(), 4);
}

#[test]
fn reassigned_and_late_bound_functions_are_partial() {
    let g = graph(
        "let a = () => {};\na = other;\na();\n\
         let b;\nb = function () {};\nb();\n\
         let c = () => {};\nc();",
    );
    let confidences: Vec<_> = edges(&g).iter().map(|e| e.2).collect();
    assert_eq!(confidences, [Partial, Partial, Resolved]);
}

#[test]
fn unknown_and_external_calls() {
    let g = graph(
        "import { load } from 'x';\nfunction log() {}\n\
         load(); console.log(1); items.log(); a.b.log(); table[key](); make().log();",
    );
    let found: Vec<_> = edges(&g).iter().map(|e| (e.1, e.2)).collect();
    assert_eq!(
        found,
        [
            ("load", Unresolved),
            ("console.log", Unresolved),
            ("items.log", Unresolved),
            ("a.b.log", Unresolved),
            ("make", Unresolved),
        ]
    );
    assert_eq!(category(&g, "console.log"), NodeCategory::External);
}

#[test]
fn class_and_object_methods() {
    let g = graph(
        "class C {\n\
           run() { this.step(); [1].map(() => this.step()); this.missing(); }\n\
           step() {}\n\
           static make() {}\n\
         }\n\
         const api = { get() { this.put(); }, put() {} };\n\
         C.make(); C.step(); api.get();",
    );
    let found = edges(&g);
    assert_eq!(
        found,
        [
            ("C.run", "C.step", Partial),
            ("anonymous@2:30", "C.step", Partial),
            ("C.run", "this.missing", Unresolved),
            ("api.get", "api.put", Partial),
            ("(top level)", "C.make", Partial),
            ("(top level)", "C.step", Unresolved),
            ("(top level)", "api.get", Partial),
        ]
    );
}

#[test]
fn calls_near_syntax_errors_are_not_resolved_as_certain() {
    let analysis = analyze("function a() {}\nfunction b() { a(); const = ; }").unwrap();
    assert!(!analysis.syntax_issues.is_empty());
    let g = build(&analysis);
    assert!(edges(&g).iter().all(|e| e.2 != Resolved));
}

#[test]
fn deeply_nested_calls() {
    let source = format!(
        "function f() {{}}\n{}{};",
        "f(".repeat(20_000),
        ")".repeat(20_000)
    );
    assert_eq!(edges(&graph(&source)).len(), 20_000);
}

#[test]
fn layout_is_deterministic_and_places_callees_to_the_right() {
    let source = "function a() { b(); c(); }\nfunction b() { c(); }\nfunction c() { a(); }\na();";
    let g = graph(source);
    let positions = layout(&g);
    assert_eq!(positions, layout(&graph(source)));
    let x = |name: &str| {
        let index = g.node_indices().find(|&n| g[n].name == name).unwrap();
        positions[index.index()].0
    };
    assert!(x("(top level)") < x("a") && x("a") < x("b") && x("b") < x("c"));
    for (i, a) in positions.iter().enumerate() {
        assert!(
            positions[i + 1..].iter().all(|b| a != b),
            "overlapping nodes"
        );
    }
}
