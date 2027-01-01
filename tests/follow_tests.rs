//! Aliases, instances and inherited methods: what is followed, and what is not.

use codeatlas::{
    analyzer::{Language, analyze_with_language},
    models::{CallTarget, Confidence},
};

/// The function name and confidence of the last call, if it reaches one.
fn last(source: &str, language: Language) -> Option<(String, Confidence)> {
    let analysis = analyze_with_language(source, language).unwrap();
    let call = analysis.calls.last().expect("a call");
    match call.target {
        CallTarget::Local(id) => Some((analysis.functions[id].name.clone(), call.confidence)),
        _ => None,
    }
}

fn partial(name: &str) -> Option<(String, Confidence)> {
    Some((name.to_owned(), Confidence::Partial))
}

#[test]
fn a_variable_holding_a_function_is_followed_once_it_is_set() {
    let js = Language::JavaScript;
    assert_eq!(
        last("function f() {}\nconst a = f;\nconst b = a;\nb();", js),
        partial("f")
    );
    for source in [
        "function f() {}\nfunction g() {}\nlet h = f;\nh = g;\nh();",
        "function f() {}\nh();\nvar h = f;",
        "const a = b;\nconst b = a;\na();",
        "function f() {}\nconst h = f;\nfunction use(h) { h(); }",
        "const log = console.log;\nlog();",
    ] {
        assert_eq!(last(source, js), None, "{source}");
    }
    let python = "from os import *\ndef _f():\n    pass\nf = _f\nf()";
    assert_eq!(last(python, Language::Python), None);
}

#[test]
fn methods_of_built_objects_and_base_classes_are_probable() {
    let js = "class A { go() {} }\nclass B extends A {}\nconst b = new B();\nb.go();";
    assert_eq!(last(js, Language::JavaScript), partial("A.go"));
    let python = "class A:\n    def go(self):\n        pass\nclass B(A):\n    def run(self):\n        self.go()";
    assert_eq!(last(python, Language::Python), partial("A.go"));
}

#[test]
fn unclear_classes_are_not_guessed() {
    for source in [
        // Two bases: the order of lookup is not followed.
        "class A:\n    def go(self): pass\nclass B:\n    pass\nclass C(A, B):\n    pass\nC().x\nc = C()\nc.go()",
        // The base comes from elsewhere.
        "from lib import A\nclass B(A):\n    def run(self):\n        super().go()",
        // The name no longer means the class.
        "class A:\n    def go(self): pass\nA = make()\na = A()\na.go()",
        // Circular bases must end.
        "class A(A):\n    def run(self):\n        self.go()",
    ] {
        assert_eq!(last(source, Language::Python), None, "{source}");
    }
    let shadowed = "class A { go() {} }\nfunction use(A) { const a = new A(); a.go(); }";
    assert_eq!(last(shadowed, Language::JavaScript), None);
}
