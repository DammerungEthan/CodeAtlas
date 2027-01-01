use codeatlas::{
    analyzer::{Analysis, analyze},
    graph::{EdgeKind, build, petgraph::visit::EdgeRef},
    models::{
        Confidence::{self, Partial, Resolved},
        ReturnKind,
    },
};

fn analysis(source: &str) -> Analysis {
    let analysis = analyze(source).unwrap();
    assert!(analysis.syntax_issues.is_empty(), "invalid test source");
    analysis
}

type Row = (String, String, Option<String>, Confidence);

/// Edges of one kind as `(from, to, variable, confidence)`.
fn edges(source: &str, kind: EdgeKind) -> Vec<Row> {
    let graph = build(&analysis(source));
    graph
        .edge_references()
        .filter(|e| e.weight().kind == kind)
        .map(|e| {
            (
                graph[e.source()].name.clone(),
                graph[e.target()].name.clone(),
                e.weight().variable.clone(),
                e.weight().confidence,
            )
        })
        .collect()
}

fn row(from: &str, to: &str, variable: Option<&str>, confidence: Confidence) -> Row {
    (
        from.into(),
        to.into(),
        variable.map(str::to_owned),
        confidence,
    )
}

const DEFS: &str = "function get() { return 1; }\n\
    function other() { return 2; }\n\
    function calc(v) { return v; }\n\
    function show(v) {}\n";

fn with_defs(body: &str) -> String {
    format!("{DEFS}{body}")
}

#[test]
fn results_passed_through_variables() {
    let source = with_defs(
        "function main() { const data = get(); const result = calc(data); show(result); }",
    );
    assert_eq!(
        edges(&source, EdgeKind::DataFlow),
        [
            row("get", "calc", Some("data"), Resolved),
            row("calc", "show", Some("result"), Resolved),
        ]
    );
    assert_eq!(
        edges(&source, EdgeKind::Return),
        [
            row("get", "main", Some("data"), Resolved),
            row("calc", "main", Some("result"), Resolved),
        ]
    );
}

#[test]
fn nested_calls_aliases_await_and_return() {
    let source = with_defs(
        "function a() { return calc(get()); }\n\
         async function b() { const x = await get(); const y = x; show(y); }",
    );
    assert_eq!(
        edges(&source, EdgeKind::DataFlow),
        [
            row("get", "calc", None, Resolved),
            row("get", "show", Some("y"), Resolved),
        ]
    );
    let returns = edges(&source, EdgeKind::Return);
    assert!(returns.contains(&row("calc", "a", None, Resolved)));
    assert!(returns.contains(&row("get", "a", None, Resolved)));
}

#[test]
fn several_possible_values_are_partial() {
    let source = with_defs(
        "let x = get(); x = other(); show(x);\n\
         const y = flag ? get() : other(); show(y);",
    );
    let mut flows = edges(&source, EdgeKind::DataFlow);
    flows.sort_by(|a, b| (&a.2, &a.0).cmp(&(&b.2, &b.0)));
    assert_eq!(
        flows,
        [
            row("get", "show", Some("x"), Partial),
            row("other", "show", Some("x"), Partial),
            row("get", "show", Some("y"), Partial),
            row("other", "show", Some("y"), Partial),
        ]
    );
}

#[test]
fn no_flow_from_later_writes_other_scopes_or_transformed_values() {
    let source = with_defs(
        "function a() { let x; show(x); x = get(); }\n\
         function b() { const y = get(); }\n\
         function c() { let y; show(y); show(y + 1); }\n\
         const z = get(); show(z.items);",
    );
    assert!(edges(&source, EdgeKind::DataFlow).is_empty());
}

#[test]
fn parameters_are_forwarded() {
    let source = with_defs("function pass(input, unused) { show(input); }");
    assert_eq!(
        edges(&source, EdgeKind::DataFlow),
        [row("pass", "show", Some("input"), Resolved)]
    );
    let result = analysis(&source);
    let pass = result.functions.iter().find(|f| f.name == "pass").unwrap();
    let uses: Vec<_> = pass
        .parameter_uses
        .iter()
        .map(|u| (u.name.as_str(), u.lines.clone()))
        .collect();
    assert_eq!(uses, [("input", vec![5]), ("unused", vec![])]);
}

#[test]
fn unused_results_and_valueless_functions_do_not_return() {
    let source = with_defs("get(); const a = show(1); function n() { return; } const b = n();");
    assert!(edges(&source, EdgeKind::Return).is_empty());
}

#[test]
fn summarizes_return_expressions() {
    let result = analysis(
        "function f(a) { if (a) return 'x'; if (a > 1) return a; return a ? g() : null; }\n\
         const h = (a, b) => a + b;\n\
         const i = () => g();\n\
         const j = () => { h(); };",
    );
    let returns = |name: &str| -> Vec<(&str, ReturnKind)> {
        result
            .functions
            .iter()
            .find(|f| f.name == name)
            .unwrap()
            .returns
            .iter()
            .map(|r| (r.summary.as_str(), r.kind))
            .collect()
    };
    assert_eq!(
        returns("f"),
        [
            ("'x'", ReturnKind::Literal),
            ("a", ReturnKind::Identifier),
            ("a ? g() : null", ReturnKind::Conditional),
        ]
    );
    assert_eq!(returns("h"), [("a + b", ReturnKind::Binary)]);
    assert_eq!(returns("i"), [("g()", ReturnKind::Call)]);
    assert!(returns("j").is_empty());
}
