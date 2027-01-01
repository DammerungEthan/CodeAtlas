//! Syntax highlighting with `syntect`, computed once per file.

use codeatlas::analyzer::Language;
use eframe::egui::{Color32, FontId, TextFormat, text::LayoutJob};
use syntect::{easy::HighlightLines, highlighting::ThemeSet, parsing::SyntaxSet};

/// Larger files and longer lines are shown as plain text to stay responsive.
const MAX_HIGHLIGHTED_BYTES: usize = 1 << 20;
const MAX_HIGHLIGHTED_LINE: usize = 2_000;

/// One layout job per source line, prefixed with its line number.
pub fn highlight(source: &str, language: Language, light: bool, numbers: bool) -> Vec<LayoutJob> {
    let syntaxes = SyntaxSet::load_defaults_newlines();
    let themes = ThemeSet::load_defaults();
    let mut highlighter = syntaxes
        .find_syntax_by_extension(match language {
            Language::JavaScript => "js",
            Language::Python => "py",
            Language::Cpp => "cpp",
        })
        .zip(themes.themes.get(if light {
            "base16-ocean.light"
        } else {
            "base16-ocean.dark"
        }))
        .filter(|_| source.len() <= MAX_HIGHLIGHTED_BYTES)
        .map(|(syntax, theme)| HighlightLines::new(syntax, theme));

    let width = source.lines().count().to_string().len();
    let plain = Color32::from_gray(if light { 60 } else { 190 });
    source
        .split_inclusive('\n')
        .enumerate()
        .map(|(index, line)| {
            let mut job = LayoutJob::default();
            if numbers {
                let number = format!("{:>width$}  ", index + 1);
                let color = Color32::from_gray(if light { 140 } else { 100 });
                append(&mut job, &number, color);
            }

            let text = line.trim_end_matches(['\n', '\r']);
            // A skipped line would corrupt the parser state, so give up.
            if text.len() > MAX_HIGHLIGHTED_LINE {
                highlighter = None;
            }
            let spans = highlighter
                .as_mut()
                .and_then(|h| h.highlight_line(line, &syntaxes).ok());
            match spans {
                Some(spans) => {
                    for (style, span) in spans {
                        let color = style.foreground;
                        append(
                            &mut job,
                            span.trim_end_matches(['\n', '\r']),
                            Color32::from_rgb(color.r, color.g, color.b),
                        );
                    }
                }
                None => append(&mut job, text, plain),
            }
            job
        })
        .collect()
}

fn append(job: &mut LayoutJob, text: &str, color: Color32) {
    job.append(
        text,
        0.0,
        TextFormat::simple(FontId::monospace(13.0), color),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_one_numbered_job_per_line() {
        let jobs = highlight(
            "const a = 'x';\r\n\r\nf(a);",
            Language::JavaScript,
            false,
            true,
        );
        let text: Vec<_> = jobs.iter().map(|job| job.text.as_str()).collect();
        assert_eq!(text, ["1  const a = 'x';", "2  ", "3  f(a);"]);
        assert!(jobs[0].sections.len() > 2, "no colors applied");
    }

    #[test]
    fn highlights_python() {
        let jobs = highlight(
            "def greet(name):\n    return name\n",
            Language::Python,
            true,
            true,
        );
        assert_eq!(jobs.len(), 2);
        assert!(jobs[0].sections.len() > 2);
    }

    #[test]
    fn empty_source_has_no_lines() {
        assert!(highlight("", Language::JavaScript, false, true).is_empty());
    }
}
