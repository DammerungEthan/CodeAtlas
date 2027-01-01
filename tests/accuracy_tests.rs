//! Measures call resolution against annotated programs.
//!
//! A trailing `//>` (`#>` in Python) lists, for each call of the line in the
//! order the analyzer reports them, the function that really runs: `name`,
//! `name@line` when the name is repeated, `a|b` when either may run, or `-`
//! when it is not a function of the file. The truth is written down even where
//! static analysis cannot reach it. Lines without a mark must not produce a
//! relationship.
//!
//! `cargo test --test accuracy_tests -- --nocapture` prints the table.

use std::{collections::BTreeMap, fs, path::Path};

use codeatlas::{
    analyzer::{Language, analyze_with_language},
    models::{CallTarget, Confidence, FunctionInfo},
};

#[derive(Default)]
struct Score {
    /// Relationships drawn, and how many of them are right.
    drawn: usize,
    right: usize,
    /// Relationships that exist, and how many were found.
    real: usize,
    found: usize,
    wrong_resolved: Vec<String>,
    /// Every disagreement, for whoever improves the analyzer.
    notes: Vec<String>,
}

fn is(function: &FunctionInfo, expected: &str) -> bool {
    expected.split('|').any(|option| {
        let (name, line) = match option.split_once('@') {
            Some((name, line)) => (name, line.parse().ok()),
            None => (option, None),
        };
        let short = function.name.rsplit(['.', ':']).next().unwrap();
        short == name && line.is_none_or(|l| function.location.start_line == l)
    })
}

fn measure(path: &Path, score: &mut Score) {
    let source = fs::read_to_string(path).unwrap();
    let language = Language::from_path(path);
    let analysis = analyze_with_language(&source, language).unwrap();
    assert!(analysis.syntax_issues.is_empty(), "{}", path.display());
    let mark = if language == Language::Python {
        "#>"
    } else {
        "//>"
    };
    for (index, text) in source.lines().enumerate() {
        let line = index + 1;
        let expected: Vec<&str> = text.split_once(mark).map_or_else(Vec::new, |(_, list)| {
            list.split(',').map(str::trim).collect()
        });
        let calls: Vec<_> = analysis
            .calls
            .iter()
            .filter(|c| c.location.start_line == line)
            .collect();
        score.real += expected.iter().filter(|&&e| e != "-").count();
        for (position, expected) in expected.iter().enumerate() {
            let found = calls.get(position).is_some_and(|c| {
                matches!(c.target, CallTarget::Local(id) if is(&analysis.functions[id], expected))
            });
            if *expected != "-" && !found {
                score
                    .notes
                    .push(format!("missed {}:{line} {expected}", path.display()));
            }
        }
        for (position, call) in calls.iter().enumerate() {
            let CallTarget::Local(target) = call.target else {
                continue;
            };
            score.drawn += 1;
            let function = &analysis.functions[target];
            if expected.get(position).is_some_and(|e| is(function, e)) {
                score.right += 1;
                score.found += 1;
                continue;
            }
            score.notes.push(format!(
                "wrong  {}:{line} drew {} ({})",
                path.display(),
                function.name,
                call.confidence
            ));
            if call.confidence == Confidence::Resolved {
                score.wrong_resolved.push(format!(
                    "{}:{line} resolved to {}",
                    path.display(),
                    function.name
                ));
            }
        }
    }
}

#[test]
fn drawn_relationships_are_right_and_coverage_does_not_drop() {
    let mut paths: Vec<_> = fs::read_dir("tests/corpus")
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    let mut scores: BTreeMap<String, Score> = BTreeMap::new();
    for path in paths {
        let language = format!("{:?}", Language::from_path(&path));
        measure(&path, scores.entry(language).or_default());
    }
    let percent = |part: usize, whole: usize| 100.0 * part as f64 / whole.max(1) as f64;
    println!("language     precision      recall");
    let mut wrong = Vec::new();
    for (language, score) in &scores {
        println!(
            "{language:<12} {:>5.1}% {:>2}/{:<2} {:>5.1}% {:>2}/{:<2}",
            percent(score.right, score.drawn),
            score.right,
            score.drawn,
            percent(score.found, score.real),
            score.found,
            score.real,
        );
        wrong.extend(score.wrong_resolved.iter().cloned());
        for note in &score.notes {
            println!("  {note}");
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // What was reached when each line was written; raise it as it improves.
    for (language, right, found) in [("Cpp", 14, 14), ("JavaScript", 12, 12), ("Python", 11, 11)] {
        let score = &scores[language];
        assert_eq!(score.right, score.drawn, "{language}: wrong relationships");
        assert!(score.right >= right && score.found >= found, "{language}");
    }
}
