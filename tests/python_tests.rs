use std::path::Path;

use codeatlas::{
    analyzer::{Analysis, Language, analyze_with_language},
    graph::build,
    models::{CallTarget, Confidence, FlowKind, FunctionKind, ReturnKind},
};

fn analyze(source: &str) -> Analysis {
    analyze_with_language(source, Language::Python).unwrap()
}

fn id(analysis: &Analysis, name: &str) -> usize {
    analysis
        .functions
        .iter()
        .find(|f| f.name == name)
        .unwrap()
        .id
}

#[test]
fn detects_python_functions_methods_lambdas_and_signatures() {
    let result = analyze(include_str!("fixtures/example.py"));
    assert!(result.syntax_issues.is_empty());
    let names: Vec<_> = result.functions.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "fetch",
            "calculate",
            "show",
            "Worker.run",
            "Worker.process",
            "Worker.create",
            "Worker.build",
            "double",
            "main"
        ]
    );
    let calculate = &result.functions[id(&result, "calculate")];
    assert_eq!(
        calculate.parameters,
        ["value: int", "scale=2", "*args", "**kwargs"]
    );
    assert_eq!(calculate.returns[0].kind, ReturnKind::Binary);
    assert_eq!(
        result.functions[id(&result, "double")].kind,
        FunctionKind::Lambda
    );
    assert_eq!(
        result.functions[id(&result, "Worker.run")].kind,
        FunctionKind::ClassMethod
    );
    assert!(build(&result).node_count() > result.functions.len());
}

#[test]
fn resolves_calls_and_tracks_values() {
    let result = analyze(include_str!("fixtures/example.py"));
    let main = id(&result, "main");
    let fetch = id(&result, "fetch");
    let calculate = id(&result, "calculate");
    let show = id(&result, "show");
    let calls: Vec<_> = result
        .calls
        .iter()
        .enumerate()
        .filter(|(_, c)| c.caller == Some(main))
        .collect();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0].1.target, CallTarget::Local(fetch));
    assert_eq!(calls[1].1.target, CallTarget::Local(calculate));
    assert_eq!(calls[2].1.target, CallTarget::Local(show));
    assert!(result.flows.iter().any(|f| f.kind
        == FlowKind::Value {
            producer: calls[0].0,
            consumer: calls[1].0
        }
        && f.confidence == Confidence::Resolved));
    assert!(result.flows.iter().any(|f| f.kind
        == FlowKind::Value {
            producer: calls[1].0,
            consumer: calls[2].0
        }));
    let run = id(&result, "Worker.run");
    let process = id(&result, "Worker.process");
    let method = result.calls.iter().find(|c| c.caller == Some(run)).unwrap();
    assert_eq!(method.target, CallTarget::Local(process));
    assert_eq!(method.confidence, Confidence::Partial);
    let create = id(&result, "Worker.create");
    let build = id(&result, "Worker.build");
    assert!(
        result
            .calls
            .iter()
            .any(|c| c.caller == Some(create) && c.target == CallTarget::Local(build))
    );
}

#[test]
fn python_scopes_shadow_names_and_do_not_capture_class_namespace() {
    let result = analyze(
        "def f():\n    return 1\nclass C:\n    def f(self):\n        return 2\n    def g(self):\n        f()\n        self.f()\ndef h(f):\n    f()\ndef k():\n    f()\n    f = 1\n",
    );
    assert!(result.syntax_issues.is_empty());
    let g = id(&result, "C.g");
    let calls: Vec<_> = result
        .calls
        .iter()
        .filter(|c| c.caller == Some(g))
        .collect();
    assert_eq!(calls[0].target, CallTarget::Local(id(&result, "f")));
    assert_eq!(calls[1].target, CallTarget::Local(id(&result, "C.f")));
    for name in ["h", "k"] {
        let call = result
            .calls
            .iter()
            .find(|c| c.caller == Some(id(&result, name)))
            .unwrap();
        assert!(matches!(call.target, CallTarget::Unknown(_)));
    }
}

#[test]
fn handles_imports_nested_functions_async_and_keyword_arguments() {
    let result = analyze(
        "from pkg import external as ext\nasync def get():\n    return 1\nasync def main(x):\n    def inner(y):\n        return y\n    v = await get()\n    ext(value=inner(v))\n    return x\n",
    );
    assert!(result.syntax_issues.is_empty());
    assert!(
        result
            .calls
            .iter()
            .any(|c| c.target == CallTarget::External("ext".into()))
    );
    assert!(
        result
            .calls
            .iter()
            .any(|c| c.target == CallTarget::Local(id(&result, "inner")))
    );
    assert!(
        result
            .flows
            .iter()
            .any(|f| matches!(f.kind, FlowKind::Value { .. }))
    );
    assert_eq!(
        result.functions[id(&result, "main")].parameter_uses[0].name,
        "x"
    );
}

#[test]
fn syntax_errors_are_reported_and_calls_are_not_fully_resolved() {
    let result = analyze("def f():\n    return 1\ndef g():\n    f()\n    x = (\n");
    assert!(!result.syntax_issues.is_empty());
    assert!(
        result
            .calls
            .iter()
            .all(|c| c.confidence != Confidence::Resolved)
    );
}

#[test]
fn recognizes_supported_extensions() {
    assert_eq!(
        Language::from_path(Path::new("example.PY")),
        Language::Python
    );
    for name in ["example.js", "example.mjs", "example.cjs"] {
        assert_eq!(Language::from_path(Path::new(name)), Language::JavaScript);
    }
    for name in ["node-script", "example.txt", "example.JS"] {
        assert_eq!(Language::from_path(Path::new(name)), Language::JavaScript);
    }
}

#[test]
fn lambdas_conditionals_and_parameter_forwarding() {
    let result = analyze(
        "def a():\n    return 1\ndef b():\n    return 2\ndef consume(x):\n    return x\ndef main(flag):\n    f = lambda x: consume(x)\n    v = a() if flag else b()\n    consume(v)\n    f(v)\n",
    );
    assert!(result.syntax_issues.is_empty());
    assert!(
        result
            .calls
            .iter()
            .any(|c| c.target == CallTarget::Local(id(&result, "f")))
    );
    assert!(
        result
            .flows
            .iter()
            .any(|f| matches!(f.kind, FlowKind::Parameter { .. }))
    );
    assert!(
        result.flows.iter().any(
            |f| matches!(f.kind, FlowKind::Value { .. }) && f.confidence == Confidence::Partial
        )
    );
}

#[test]
fn evaluates_defaults_in_the_enclosing_scope() {
    let result = analyze("def value():\n    return 1\ndef f(x=value()):\n    return x\n");
    let call = result
        .calls
        .iter()
        .find(|c| c.target == CallTarget::Local(id(&result, "value")))
        .unwrap();
    assert_eq!(call.caller, None);
}

#[test]
fn class_names_are_not_captured_by_lambdas() {
    let result = analyze(
        "def f():\n    return 1\nclass C:\n    def f(self):\n        return 2\n    callback = lambda: f()\n",
    );
    let callback = id(&result, "callback");
    let call = result
        .calls
        .iter()
        .find(|c| c.caller == Some(callback))
        .unwrap();
    assert_eq!(call.target, CallTarget::Local(id(&result, "f")));
}

#[test]
fn comprehension_targets_do_not_leak() {
    let result = analyze(
        "def f():\n    return 1\ndef main(items):\n    values = [f for f in items]\n    return f()\n",
    );
    let call = result
        .calls
        .iter()
        .find(|c| c.caller == Some(id(&result, "main")))
        .unwrap();
    assert_eq!(call.target, CallTarget::Local(id(&result, "f")));
}

#[test]
fn parenthesized_lambdas_and_decorators_are_conservative() {
    let result = analyze("f = (lambda x: x)\n@wrap\ndef g():\n    return 1\nf(1)\ng()\n");
    assert!(result.syntax_issues.is_empty());
    assert!(
        result
            .calls
            .iter()
            .any(|c| c.target == CallTarget::Local(id(&result, "f"))
                && c.confidence == Confidence::Resolved)
    );
    assert!(
        result
            .calls
            .iter()
            .any(|c| c.target == CallTarget::Local(id(&result, "g"))
                && c.confidence == Confidence::Partial)
    );
}

#[test]
fn variadic_parameters_and_deleted_names_are_not_resolved_as_receivers() {
    let result = analyze(
        "def f():\n    return 1\nclass C:\n    def m(*args):\n        args.m()\ndef g():\n    del f\n    f()\n",
    );
    let method = id(&result, "C.m");
    assert!(
        result
            .calls
            .iter()
            .filter(|c| c.caller == Some(method))
            .all(|c| !matches!(c.target, CallTarget::Local(_)))
    );
    let g = id(&result, "g");
    assert!(
        result
            .calls
            .iter()
            .filter(|c| c.caller == Some(g))
            .all(|c| !matches!(c.target, CallTarget::Local(_)))
    );
}

#[test]
fn match_captures_shadow_outer_functions() {
    let result = analyze(
        "def save(): pass\ndef a(x):\n    match x:\n        case save: save()\ndef b(x):\n    match x:\n        case [save, *rest]: save()\ndef c(x):\n    match x:\n        case {'x': save, **rest}: save()\n",
    );
    assert!(result.syntax_issues.is_empty());
    for name in ["a", "b", "c"] {
        let call = result
            .calls
            .iter()
            .find(|c| c.caller == Some(id(&result, name)))
            .unwrap();
        assert!(matches!(call.target, CallTarget::Unknown(_)));
        assert_eq!(call.confidence, Confidence::Unresolved);
    }
}

#[test]
fn match_values_and_class_names_are_not_captures() {
    let result =
        analyze("def save(): pass\ndef a(x):\n    match x:\n        case save(value): save()\n");
    let call = result
        .calls
        .iter()
        .find(|c| c.caller == Some(id(&result, "a")))
        .unwrap();
    assert_eq!(call.target, CallTarget::Local(id(&result, "save")));
}

#[test]
fn wildcard_import_can_replace_a_function() {
    let result = analyze(
        "def save(): pass\nsave()\nfrom other import *\nsave()\ndef later():\n    save()\n",
    );
    assert!(result.syntax_issues.is_empty());
    assert_eq!(result.calls[0].confidence, Confidence::Resolved);
    assert_ne!(result.calls[1].confidence, Confidence::Resolved);
    assert_ne!(result.calls[2].confidence, Confidence::Resolved);
}

#[test]
fn calls_before_a_definition_are_not_resolved() {
    let result = analyze("later()\ndef later(): pass\nlater()\n");
    assert!(result.syntax_issues.is_empty());
    assert_eq!(result.calls[0].confidence, Confidence::Unresolved);
    assert!(!matches!(result.calls[0].target, CallTarget::Local(_)));
    assert_eq!(
        result.calls[1].target,
        CallTarget::Local(id(&result, "later"))
    );
    assert_eq!(result.calls[1].confidence, Confidence::Resolved);
}

#[test]
fn nonlocal_reaches_the_nearest_enclosing_function_binding() {
    let result = analyze(
        "def outer():\n    def target(): pass\n    def middle():\n        def inner():\n            nonlocal target\n            target = replacement\n    target()\n",
    );
    assert!(result.syntax_issues.is_empty());
    let call = result
        .calls
        .iter()
        .find(|c| c.caller == Some(id(&result, "outer")))
        .unwrap();
    assert_ne!(call.confidence, Confidence::Resolved);
}

#[test]
fn nonlocal_does_not_invalidate_a_more_distant_binding() {
    let result = analyze(
        "def outer():\n    def target(): pass\n    def middle():\n        def target(): pass\n        def inner():\n            nonlocal target\n            target = replacement\n        target()\n    target()\n",
    );
    let outer = result
        .calls
        .iter()
        .find(|c| c.caller == Some(id(&result, "outer")))
        .unwrap();
    let middle = result
        .calls
        .iter()
        .find(|c| c.caller == Some(id(&result, "middle")))
        .unwrap();
    assert_eq!(outer.confidence, Confidence::Resolved);
    assert_ne!(middle.confidence, Confidence::Resolved);
}

#[test]
fn deeply_nested_python_identifiers_do_not_overflow() {
    let source = format!("value = {}x{}\n", "(".repeat(10_000), ")".repeat(10_000));
    let result = analyze(&source);
    assert!(result.syntax_issues.is_empty());
}

#[test]
fn nested_class_patterns_bind_only_capture_names() {
    let result = analyze(
        "def save(): pass\ndef Point(): pass\ndef a(x):\n    match x:\n        case Point(value=save): save()\n",
    );
    let call = result
        .calls
        .iter()
        .find(|c| c.caller == Some(id(&result, "a")))
        .unwrap();
    assert!(matches!(call.target, CallTarget::Unknown(_)));
}

#[test]
fn class_members_are_not_resolved_before_the_class_exists() {
    let result = analyze("C.m()\nclass C:\n    def m(self): pass\nC.m()\n");
    assert!(matches!(result.calls[0].target, CallTarget::Unknown(_)));
    assert_eq!(
        result.calls[1].target,
        CallTarget::Local(id(&result, "C.m"))
    );
}

#[test]
fn reading_through_global_does_not_reassign() {
    for source in [
        "def save(): pass\ndef a():\n    global save\n    save()\nsave()\n",
        "def save(): pass\nglobal save\nsave()\n",
    ] {
        let result = analyze(source);
        assert!(result.syntax_issues.is_empty());
        assert!(
            result
                .calls
                .iter()
                .all(|c| c.confidence == Confidence::Resolved),
            "{source}"
        );
    }
}

#[test]
fn writing_through_global_removes_certainty() {
    for write in [
        "save = other",
        "from other import save",
        "import save",
        "del save",
        "for save in items: pass",
    ] {
        let source = format!("def save(): pass\ndef a():\n    global save\n    {write}\nsave()\n");
        let result = analyze(&source);
        assert!(result.syntax_issues.is_empty(), "{write}");
        let call = result.calls.last().unwrap();
        assert_ne!(call.confidence, Confidence::Resolved, "{write}");
    }
}
