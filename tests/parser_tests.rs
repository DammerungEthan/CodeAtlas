use std::path::{Path, PathBuf};

use codeatlas::{
    analyzer::{Analysis, analyze},
    models::{FunctionInfo, FunctionKind},
    services::file_loader::{LoadError, load},
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn functions() -> Analysis {
    analyze(&load(&fixture("functions.js")).unwrap()).unwrap()
}

fn find<'a>(analysis: &'a Analysis, name: &str) -> &'a FunctionInfo {
    analysis
        .functions
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no function named {name}"))
}

#[test]
fn detects_every_supported_construct_in_source_order() {
    use FunctionKind::*;
    let analysis = functions();
    let found: Vec<_> = analysis
        .functions
        .iter()
        .map(|f| (f.name.as_str(), f.kind))
        .collect();
    assert_eq!(
        found,
        [
            ("add", Declaration),
            ("double", Arrow),
            ("square", Arrow),
            ("subtract", Expression),
            ("alias", Expression),
            ("Calculator.constructor", ClassMethod),
            ("Calculator.create", ClassMethod),
            ("Calculator.get value", ClassMethod),
            ("Calculator.reset", ClassMethod),
            ("api.load", ObjectMethod),
            ("api.save", ObjectMethod),
            ("anonymous@33:12", Arrow),
            ("ids", Declaration),
            ("outer", Declaration),
            ("nested", Declaration),
            ("module.exports.run", Expression),
        ]
    );
    assert!(analysis.syntax_issues.is_empty());
    assert!(
        analysis
            .functions
            .iter()
            .enumerate()
            .all(|(i, f)| f.id == i)
    );
}

#[test]
fn extracts_parameters_as_written() {
    let analysis = functions();
    assert_eq!(find(&analysis, "add").parameters, ["a", "b"]);
    assert_eq!(find(&analysis, "square").parameters, ["x"]);
    assert!(find(&analysis, "ids").parameters.is_empty());
    assert_eq!(
        find(&analysis, "Calculator.constructor").parameters,
        ["start = 0"]
    );
    assert_eq!(
        find(&analysis, "Calculator.create").parameters,
        ["{ start }", "...rest"]
    );
}

#[test]
fn records_source_locations() {
    let analysis = functions();
    let add = find(&analysis, "add").location;
    assert_eq!((add.start_line, add.start_column, add.end_line), (1, 1, 3));
    let subtract = find(&analysis, "subtract").location;
    assert_eq!((subtract.start_line, subtract.end_line), (8, 10));
}

#[test]
fn empty_source_has_no_functions_or_errors() {
    let analysis = analyze("").unwrap();
    assert!(analysis.functions.is_empty());
    assert!(analysis.syntax_issues.is_empty());
}

#[test]
fn invalid_javascript_reports_errors_and_keeps_safe_functions() {
    let analysis = analyze("function ok() {}\nconst = ;\nfunction broken( {\n").unwrap();
    assert!(!analysis.syntax_issues.is_empty());
    assert!(
        analysis
            .syntax_issues
            .iter()
            .all(|i| i.location.start_line >= 2)
    );
    assert!(analysis.functions.iter().any(|f| f.name == "ok"));
}

#[test]
fn deeply_nested_source_does_not_overflow() {
    let source = format!("const a = {}{};", "[".repeat(50_000), "]".repeat(50_000));
    assert!(analyze(&source).unwrap().functions.is_empty());
}

#[test]
fn loader_reports_failures() {
    assert!(matches!(
        load(&fixture("missing.js")),
        Err(LoadError::NotFound)
    ));
    assert!(matches!(load(&fixture("")), Err(LoadError::NotAFile)));
    assert!(matches!(
        load(&fixture("invalid_utf8.js")),
        Err(LoadError::InvalidUtf8 { offset: 3 })
    ));
}

#[test]
fn loader_strips_byte_order_mark() {
    assert_eq!(load(&fixture("bom.js")).unwrap(), "f();\n");
}

#[test]
fn empty_and_invalid_files_load_and_analyze() {
    let empty = analyze(&load(&fixture("empty.js")).unwrap()).unwrap();
    assert!(empty.functions.is_empty() && empty.calls.is_empty());

    let invalid = analyze(&load(&fixture("invalid.js")).unwrap()).unwrap();
    assert_eq!(invalid.syntax_issues[0].location.start_line, 7);
    assert!(find(&invalid, "main").partial);
    assert!(!find(&invalid, "ok").partial);
}
