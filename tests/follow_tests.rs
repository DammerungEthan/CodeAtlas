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

#[test]
fn a_method_replaced_by_something_else_is_not_linked() {
    let python = [
        "class A:\n    def __init__(self, cb):\n        self.go = cb\n    def go(self): pass\n    def run(self):\n        self.go()",
        "class A:\n    def go(self): pass\nclass B(A):\n    go = print\n    def run(self):\n        self.go()",
        "class A:\n    def go(self): pass\nclass B(A):\n    @property\n    def go(self): return print\n    def run(self):\n        self.go()",
    ];
    for source in python {
        assert_eq!(last(source, Language::Python), None, "{source}");
    }
    for source in [
        "class A { constructor(cb) { this.go = cb; } go() {} run() { this.go(); } }",
        "class A { go() {} }\nclass B extends A { go = other; run() { this.go(); } }",
        "class A { go() {} }\nclass B extends A { get go() { return x; } run() { this.go(); } }",
    ] {
        assert_eq!(last(source, Language::JavaScript), None, "{source}");
    }
}

#[test]
fn wrapping_a_method_keeps_the_link() {
    for source in [
        "class A { constructor() { this.go = this.go.bind(this); } go() {} run() { this.go(); } }",
        "class A { go = this.go.bind(this); go() {} run() { this.go(); } }",
    ] {
        assert_eq!(
            last(source, Language::JavaScript),
            partial("A.go"),
            "{source}"
        );
    }
    let python = "class A:\n    def go(self): pass\n    go = traced(go)\n    def run(self):\n        self.go()";
    assert_eq!(last(python, Language::Python), partial("A.go"));
}
