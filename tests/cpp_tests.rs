use std::path::Path;

use codeatlas::{
    analyzer::{Analysis, Language, analyze_with_language},
    graph::{NodeCategory, build},
    models::{CallTarget, Confidence, FlowKind, FunctionKind, ReturnKind},
};

fn analyze(source: &str) -> Analysis {
    analyze_with_language(source, Language::Cpp).unwrap()
}

fn example() -> Analysis {
    analyze(include_str!("fixtures/example.cpp"))
}

fn names(analysis: &Analysis) -> Vec<&str> {
    analysis.functions.iter().map(|f| f.name.as_str()).collect()
}

fn id(analysis: &Analysis, name: &str) -> usize {
    analysis
        .functions
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("{name}: {:?}", names(analysis)))
        .id
}

/// The target and confidence of every call on a line.
fn on_line(analysis: &Analysis, line: usize) -> Vec<(CallTarget, Confidence)> {
    analysis
        .calls
        .iter()
        .filter(|c| c.location.start_line == line)
        .map(|c| (c.target.clone(), c.confidence))
        .collect()
}

/// The outcome of the last call in the source.
fn last(source: &str) -> (CallTarget, Confidence) {
    let analysis = analyze(source);
    assert!(analysis.syntax_issues.is_empty(), "{source}");
    let call = analysis.calls.last().expect("a call");
    (call.target.clone(), call.confidence)
}

const LOCAL: fn(usize) -> (CallTarget, Confidence) =
    |id| (CallTarget::Local(id), Confidence::Resolved);
const PARTIAL: fn(usize) -> (CallTarget, Confidence) =
    |id| (CallTarget::Local(id), Confidence::Partial);

fn unknown(name: &str) -> (CallTarget, Confidence) {
    (
        CallTarget::Unknown(Some(name.to_owned())),
        Confidence::Unresolved,
    )
}

fn external(name: &str) -> (CallTarget, Confidence) {
    (
        CallTarget::External(name.to_owned()),
        Confidence::Unresolved,
    )
}

#[test]
fn detects_functions_methods_constructors_templates_and_lambdas() {
    let analysis = example();
    assert!(analysis.syntax_issues.is_empty());
    assert_eq!(
        names(&analysis),
        [
            "shop::Basket::Basket",
            "shop::Basket::report",
            "shop::Basket::add",
            "shop::Basket::total",
            "shop::make_order",
            "shop::parse",
            "twice",
            "main",
            "show",
        ]
    );
    let make = &analysis.functions[id(&analysis, "shop::make_order")];
    assert_eq!(
        make.parameters,
        ["const std::string& item", "int units = 1"]
    );
    assert_eq!(make.kind, FunctionKind::Declaration);
    assert_eq!(make.location.start_line, 44);
    assert_eq!(
        analysis.functions[id(&analysis, "shop::Basket::add")].kind,
        FunctionKind::ClassMethod
    );
    assert_eq!(
        analysis.functions[id(&analysis, "show")].kind,
        FunctionKind::Lambda
    );
    assert_eq!(
        analysis.functions[id(&analysis, "twice")].returns[0].kind,
        ReturnKind::Binary
    );
    assert_eq!(
        analysis.functions[id(&analysis, "main")].returns[0].kind,
        ReturnKind::Conditional
    );
}

#[test]
fn resolves_calls_in_the_example() {
    let analysis = example();
    let of = |name| id(&analysis, name);
    assert_eq!(on_line(&analysis, 29), [LOCAL(of("shop::Basket::total"))]);
    assert_eq!(on_line(&analysis, 61), [LOCAL(of("shop::parse"))]);
    assert_eq!(on_line(&analysis, 62), [LOCAL(of("twice"))]);
    assert_eq!(on_line(&analysis, 63), [LOCAL(of("shop::make_order"))]);
    assert_eq!(on_line(&analysis, 64), [LOCAL(of("shop::Basket::add"))]);
    // A virtual method called on a value object cannot be another one.
    assert_eq!(on_line(&analysis, 65), [LOCAL(of("shop::Basket::report"))]);
    assert_eq!(on_line(&analysis, 66), [LOCAL(of("show"))]);
    assert_eq!(on_line(&analysis, 49), [external("std::stoi")]);
    assert_eq!(on_line(&analysis, 32), [external("orders_.push_back")]);
}

#[test]
fn follows_values_and_builds_the_graph() {
    let analysis = example();
    assert!(analysis.flows.iter().any(
        |f| matches!(f.kind, FlowKind::Value { .. }) && f.variable.as_deref() == Some("units")
    ));
    assert!(
        analysis
            .flows
            .iter()
            .any(|f| f.variable.as_deref() == Some("order"))
    );
    let graph = build(&analysis);
    let add = &graph
        [codeatlas::graph::petgraph::graph::NodeIndex::new(id(&analysis, "shop::Basket::add"))];
    assert_eq!(add.category, NodeCategory::Method);
    let main = &analysis.functions[id(&analysis, "main")];
    let argc = &main.parameter_uses[0];
    assert_eq!((argc.name.as_str(), argc.lines.clone()), ("argc", vec![66]));
}

#[test]
fn overloads_are_told_apart_only_by_argument_count() {
    let two = "void f(int a) {}\nvoid f(int a, int b) {}\n";
    assert_eq!(last(&format!("{two}void g() {{ f(1, 2); }}")), PARTIAL(1));
    let same = "void f(int a) {}\nvoid f(double a) {}\nvoid g() { f(1); }";
    assert_eq!(last(same), unknown("f"));
    // A count no signature takes means a declaration is elsewhere.
    assert_eq!(last("void f(int a) {}\nvoid g() { f(); }"), unknown("f"));
    // Defaults written on the prototype count.
    assert_eq!(
        last("void f(int a = 0);\nvoid f(int a) {}\nvoid g() { f(); }"),
        LOCAL(0)
    );
    assert_eq!(last("void f(int);\nvoid g() { f(1); }"), external("f"));
}

#[test]
fn virtual_and_inherited_methods_are_not_certain() {
    let class = "struct A { virtual void v() {} void p() {} };\n";
    let call = |body: &str| last(&format!("{class}void g(A& r, A o) {{ {body} }}"));
    assert_eq!(call("r.v();"), PARTIAL(0));
    assert_eq!(call("r.p();"), LOCAL(1));
    assert_eq!(call("o.v();"), LOCAL(0));
    assert_eq!(call("A* q = new A(); q->v();"), PARTIAL(0));
    assert_eq!(call("r.missing();"), unknown("r.missing"));
    assert_eq!(
        last("struct A { void f() { this->g(); } virtual void g() {} };"),
        PARTIAL(1)
    );
    // The base class could declare it virtual.
    assert_eq!(
        last("struct D : B { void g() {} void f() { g(); } };"),
        PARTIAL(0)
    );
}

#[test]
fn scopes_follow_cpp_rules() {
    // A member hides the function of the same name outside the class.
    assert_eq!(
        last("void f() {}\nstruct A { void f() {} void g() { f(); } };"),
        LOCAL(1)
    );
    assert_eq!(
        last("void f() {}\nstruct A { void f() {} void g() { ::f(); } };\n"),
        LOCAL(0)
    );
    // Variables hide functions.
    assert_eq!(
        last("void f() {}\nvoid g(void (*f)()) { f(); }"),
        unknown("f")
    );
    // The innermost namespace wins.
    assert_eq!(
        last("void f() {}\nnamespace n { void f() {} void g() { f(); } }"),
        LOCAL(1)
    );
    assert_eq!(
        last("namespace n { void f() {} }\nusing namespace n;\nvoid g() { f(); }"),
        LOCAL(0)
    );
    assert_eq!(
        last("struct A { static void make() {} };\nvoid g() { A::make(); }"),
        LOCAL(0)
    );
    // A lambda that is assigned again may not be the first one.
    assert_eq!(
        last("void g() { auto f = []{}; f = []{}; f(); }"),
        PARTIAL(1)
    );
}

#[test]
fn casts_are_not_calls() {
    let analysis = analyze("void g(double d) { int(d); static_cast<int>(d); }");
    assert!(analysis.calls.is_empty());
}

#[test]
fn syntax_errors_are_reported_and_calls_are_not_certain() {
    let analysis = analyze("void f() {}\nvoid g() { f(); }\nvoid h( {");
    assert!(!analysis.syntax_issues.is_empty());
    assert_eq!(on_line(&analysis, 2), [PARTIAL(0)]);
}

#[test]
fn detects_cpp_files_and_survives_deep_nesting() {
    for name in ["a.cpp", "a.CC", "a.cxx", "a.hpp", "a.h"] {
        assert_eq!(Language::from_path(Path::new(name)), Language::Cpp);
    }
    assert_eq!(Language::from_path(Path::new("a.js")), Language::JavaScript);
    assert!(analyze("").functions.is_empty());
    let deep = format!(
        "void f() {{ int x = {}a{}; }}",
        "(".repeat(5_000),
        ")".repeat(5_000)
    );
    assert_eq!(analyze(&deep).functions.len(), 1);
    let nested = format!("{}{}", "namespace n {".repeat(500), "}".repeat(500));
    assert!(analyze(&nested).functions.is_empty());
}
