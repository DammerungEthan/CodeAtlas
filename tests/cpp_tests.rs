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
fn overloads_are_told_apart_by_arguments() {
    let two = "void f(int a) {}\nvoid f(int a, int b) {}\n";
    assert_eq!(last(&format!("{two}void g() {{ f(1, 2); }}")), PARTIAL(1));
    let same = "void f(int a) {}\nvoid f(double a) {}\nvoid g() { f(1); }";
    assert_eq!(last(same), PARTIAL(0));
    let converted = "void f(int a) {}\nvoid f(double a) {}\nvoid g() { f('c'); }";
    assert_eq!(last(converted), unknown("f"));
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

#[test]
fn building_an_object_calls_its_constructor() {
    let class = "struct A { A() {} A(int x) {} };\n";
    for body in [
        "A a;",
        "A a(1);",
        "A a{1};",
        "int n = 1; A a(n);",
        "auto* a = new A(1);",
        "A* a = new A;",
        "use(A{1});",
        "auto a = std::make_unique<A>(1);",
        "auto a = A(1);",
    ] {
        let analysis = analyze(&format!("{class}void g() {{ {body} }}"));
        assert!(
            analysis
                .calls
                .iter()
                .any(|c| matches!(c.target, CallTarget::Local(_))),
            "{body}: {:?}",
            analysis.calls
        );
    }
    for body in [
        "A* a;",
        "A& r = other();",
        "extern A a;",
        "A f(int);",
        "int x(1);",
    ] {
        let analysis = analyze(&format!("{class}void g() {{ {body} }}"));
        assert!(
            !analysis
                .calls
                .iter()
                .any(|c| matches!(c.target, CallTarget::Local(_))),
            "{body}"
        );
    }
}

#[test]
fn constructors_call_bases_and_members() {
    let analysis = analyze(
        "struct B { B(int) {} };\nstruct M { M(int) {} };\n\
         struct D : B { D(int x) : B(x), m_(x) {} M m_; };",
    );
    assert_eq!(on_line(&analysis, 3), [LOCAL(0), LOCAL(1)]);
}

#[test]
fn inherited_methods_and_fields_are_found() {
    let base = "struct T { void hit() {} };\n\
                struct B { void f() {} virtual void v() {} T t_; };\n\
                struct D : public B { ";
    assert_eq!(last(&format!("{base}void g() {{ f(); }} }};")), LOCAL(1));
    assert_eq!(last(&format!("{base}void g() {{ v(); }} }};")), PARTIAL(2));
    assert_eq!(
        last(&format!("{base}void g() {{ t_.hit(); }} }};")),
        LOCAL(0)
    );
    assert_eq!(
        last(&format!("{base}}};\nvoid g(D& d) {{ d.f(); }}")),
        LOCAL(1)
    );
    assert_eq!(last(&format!("{base}void g() {{ B::f(); }} }};")), LOCAL(1));
    // Two bases with the same name: neither can be chosen.
    let two = "struct A { void f() {} };\nstruct B { void f() {} };\n\
               struct D : A, B { void g() { f(); } };";
    assert!(!matches!(last(two).0, CallTarget::Local(id) if id < 2));
}

#[test]
fn smart_pointers_and_chains_reach_the_method() {
    let types = "struct T { void f() {} };\n\
                 struct H { T t; T* get() { return &t; } };\n";
    let call = |body: &str| last(&format!("{types}void g(H& h) {{ {body} }}"));
    assert_eq!(call("h.t.f();"), LOCAL(0));
    let chain = analyze(&format!("{types}void g(H& h) {{ h.get()->f(); }}"));
    assert_eq!(on_line(&chain, 3), [LOCAL(0), LOCAL(1)]);
    assert_eq!(call("std::unique_ptr<T> p; p->f();"), LOCAL(0));
    assert_eq!(call("auto p = std::make_shared<T>(); p->f();"), LOCAL(0));
    assert_eq!(call("std::optional<T> p; (*p).f();"), LOCAL(0));
    assert_eq!(
        call("std::unique_ptr<T> p; p.reset();"),
        external("p.reset")
    );
    assert_eq!(call("h.missing.f();"), unknown("h.missing.f"));
}

#[test]
fn headers_declare_but_add_no_functions() {
    let header = "#pragma once\n#define API\nextern int total;\n\
                  struct API Base { virtual void v(); void p(); };\n\
                  class Shop : public Base { int n_ = count(); void run(); void step();\n\
                  inline void helper() { run(); } };\n";
    let source = "void Base::v() {}\nvoid Base::p() {}\nvoid Shop::step() {}\n\
                  void Shop::run() {\n  step();\n  p();\n  v();\n  helper();\n}\n";
    let analysis =
        codeatlas::analyzer::analyze_with_headers(source, Language::Cpp, &[header.to_owned()])
            .unwrap();
    assert_eq!(analysis.functions.len(), 4);
    assert_eq!(on_line(&analysis, 5), [LOCAL(2)]);
    assert_eq!(on_line(&analysis, 6), [LOCAL(1)]);
    assert_eq!(on_line(&analysis, 7), [PARTIAL(0)]);
    // Defined in the header.
    assert_eq!(on_line(&analysis, 8), [external("helper")]);
    assert_eq!(analysis.calls.len(), 4);
}

#[test]
fn macros_are_nodes_and_annotations_do_not_hide_code() {
    let analysis = analyze(
        "#define EXPORT\nvoid log(int) {}\n#define TRACE(x) \\\n  log(x)\n\
         struct EXPORT A { void f() { TRACE(1); } };\n",
    );
    assert!(analysis.syntax_issues.is_empty());
    assert_eq!(names(&analysis), ["log", "TRACE", "A::f"]);
    assert_eq!(analysis.functions[1].kind, FunctionKind::Macro);
    assert_eq!(on_line(&analysis, 3), [LOCAL(0)]);
    assert_eq!(on_line(&analysis, 5), [LOCAL(1)]);
}

#[test]
fn overloads_are_chosen_by_exact_argument_types() {
    let overloads = "struct A {};\nstruct B {};\n\
                     void f(int) {}\nvoid f(double) {}\nvoid f(const A&) {}\n\
                     void f(B*) {}\nvoid f(const char*) {}\n";
    let call = |body: &str| {
        last(&format!(
            "{overloads}void g(int n, A a, B b, B* p) {{ {body} }}"
        ))
    };
    for (argument, id) in [
        ("1", 0),
        ("n", 0),
        ("2.5", 1),
        ("a", 2),
        ("A{}", 2),
        ("p", 3),
        ("&b", 3),
        ("new B", 3),
        ("\"x\"", 4),
    ] {
        assert_eq!(call(&format!("f({argument});")), PARTIAL(id), "{argument}");
    }
    // Only a conversion could apply, or the type is not written.
    for argument in ["'c'", "1u", "n + 1", "b", "other"] {
        assert_eq!(call(&format!("f({argument});")), unknown("f"), "{argument}");
    }
}

#[test]
fn elements_of_containers_reach_the_method() {
    let types = "struct T { void f() {} };\nstruct V { void f() {} T at(int) { return {}; } };\n";
    let call = |body: &str| last(&format!("{types}void g() {{ {body} }}"));
    for body in [
        "std::vector<T> v; v[0].f();",
        "std::vector<T> v; v.at(0).f();",
        "std::vector<T> v; v.front().f();",
        "std::array<T, 3> v; v[1].f();",
        "std::map<int, T> v; v[1].f();",
        "std::vector<T*> v; v[0]->f();",
        "std::vector<std::unique_ptr<T>> v; v.back()->f();",
        "std::vector<std::vector<T>> v; v[0][1].f();",
        "T v[4]; v[2].f();",
        "std::vector<T> v; for (auto& x : v) { x.f(); }",
    ] {
        // The method is the first call written; `at` comes after it.
        let analysis = analyze(&format!("{types}void g() {{ {body} }}"));
        assert_eq!(on_line(&analysis, 3)[0], LOCAL(0), "{body}");
    }
    // A class of the file with its own `at` is followed by its result.
    let own = analyze(&format!("{types}void g(V v) {{ v.at(0).f(); }}"));
    assert_eq!(on_line(&own, 3), [LOCAL(0), LOCAL(2)]);
    assert_eq!(
        call("std::vector<T> v; v.push_back({});"),
        external("v.push_back")
    );
}
