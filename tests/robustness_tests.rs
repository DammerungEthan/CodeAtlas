//! Arbitrary and damaged input must never crash the analyzers or produce
//! results that point outside themselves. Pseudo-random but repeatable.

use std::fs;

use codeatlas::{
    analyzer::{Analysis, Language, analyze_with_headers},
    graph,
    models::{CallTarget, FlowKind},
};

/// Xorshift: enough to scramble text, and the same on every run.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit.max(1) as u64) as usize
    }
}

const PIECES: &[&str] = &[
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    "<",
    ">",
    "::",
    ".",
    "->",
    "=>",
    "=",
    ",",
    ";",
    ":",
    "\n",
    "\n    ",
    " ",
    "\"",
    "'",
    "`",
    "/*",
    "//",
    "#",
    "@",
    "\\",
    "*",
    "&",
    "?",
    "...",
    "é",
    "日",
    "\0",
    "function ",
    "class ",
    "def ",
    "lambda ",
    "return ",
    "new ",
    "this",
    "self",
    "super",
    "if ",
    "for ",
    "import ",
    "from ",
    "global ",
    "template",
    "namespace ",
    "struct ",
    "#define ",
    "#include ",
    "operator",
    "auto ",
    "const ",
    "x",
    "f",
];

/// Cuts, repeats and inserts at character boundaries.
fn damage(source: &str, random: &mut Random) -> String {
    let mut text: Vec<char> = source.chars().collect();
    for _ in 0..1 + random.below(12) {
        let at = random.below(text.len() + 1);
        let end = (at + random.below(60)).min(text.len());
        match random.below(4) {
            0 => {
                text.drain(at..end);
            }
            1 => {
                let copy: Vec<char> = text[at..end].to_vec();
                let to = random.below(text.len() + 1);
                text.splice(to..to, copy);
            }
            2 => text.truncate(at),
            _ => {
                let piece = PIECES[random.below(PIECES.len())];
                text.splice(at..at, piece.chars());
            }
        }
    }
    text.into_iter().collect()
}

fn check(source: &str, language: Language, headers: &[String]) {
    let analysis: Analysis = analyze_with_headers(source, language, headers).unwrap();
    let functions = analysis.functions.len();
    let lines = source.split('\n').count();
    for (index, function) in analysis.functions.iter().enumerate() {
        assert_eq!(function.id, index);
        assert!(function.location.start_line <= function.location.end_line);
        assert!(function.location.end_line <= lines);
    }
    for call in &analysis.calls {
        assert!(call.caller.is_none_or(|id| id < functions));
        assert!(!matches!(call.target, CallTarget::Local(id) if id >= functions));
        assert!(call.location.start_line <= lines);
    }
    let calls = analysis.calls.len();
    for flow in &analysis.flows {
        match flow.kind {
            FlowKind::Value { producer, consumer } => assert!(producer < calls && consumer < calls),
            FlowKind::Parameter { function, consumer } => {
                assert!(function < functions && consumer < calls)
            }
            FlowKind::Return { call } => assert!(call < calls),
        }
    }
    let graph = graph::build(&analysis);
    // Building the view runs the layout.
    graph::GraphView::new(&graph);
}

#[test]
fn damaged_sources_are_analyzed_without_crashing() {
    let mut samples = Vec::new();
    for folder in ["tests/corpus", "tests/fixtures", "examples"] {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if let Ok(source) = fs::read_to_string(&path) {
                samples.push((path, source));
            }
        }
    }
    samples.sort();
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for (path, source) in &samples {
        for round in 0..150 {
            let broken = damage(source, &mut random);
            // Any grammar must cope with any text.
            let language = match round % 5 {
                0 => Language::JavaScript,
                1 => Language::Python,
                2 => Language::Cpp,
                _ => Language::from_path(path),
            };
            let headers = match language {
                Language::Cpp => vec![damage(source, &mut random)],
                _ => Vec::new(),
            };
            let result = std::panic::catch_unwind(|| check(&broken, language, &headers));
            assert!(
                result.is_ok(),
                "{} round {round} as {language:?}:\n{broken}",
                path.display()
            );
        }
    }
}
