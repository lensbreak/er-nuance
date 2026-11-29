//! What the commands without a window print (see [`crate::cli`]): the check report of a diagram.
//! Text is for people and for the terminal of a coding agent; JSON is for scripts.

use std::fmt::Write as _;

use serde::Serialize;

use crate::model::Diagram;
use crate::rules::{self, Severity};

/// The reference for authors, as `ernuance guide` prints it.
pub const GUIDE: &str = include_str!("../docs/rules.md");

/// The version of the JSON printed here. It goes up when a field goes away or changes its
/// meaning, not when one is added.
const VERSION: u32 = 1;

/// The code of a warning of the parser, which is about the diagram and not about a rule.
const DIAGRAM: &str = "diagram";

/// One line of a check report.
#[derive(Debug, Serialize)]
struct Issue {
    /// 1-based. None when it is about the file as a whole.
    line: Option<usize>,
    severity: &'static str,
    code: &'static str,
    rule: Option<String>,
    entity: Option<String>,
    message: String,
}

/// What `ernuance check` says about one file: the findings about its rules, and the warnings of
/// the parser about the diagram itself.
#[derive(Debug)]
pub struct Report {
    file: String,
    issues: Vec<Issue>,
    rules: usize,
    lifecycles: usize,
    roadmap: bool,
}

impl Report {
    /// `file` is the path as it is printed.
    pub fn new(file: &str, d: &Diagram) -> Self {
        let warnings = d.warnings.iter().map(|w| {
            // Most parser warnings start with `line 12: `.
            let numbered = w.strip_prefix("line ").and_then(|rest| rest.split_once(": "));
            let (line, message) = match numbered.and_then(|(n, text)| Some((n.parse().ok()?, text))) {
                Some((n, text)) => (Some(n), text),
                None => (None, w.as_str()),
            };
            Issue { line, severity: Severity::Warning.name(), code: DIAGRAM, rule: None, entity: None, message: message.to_owned() }
        });
        let findings = rules::check(d).into_iter().map(|f| Issue {
            line: Some(f.line + 1),
            severity: f.code.severity().name(),
            code: f.code.name(),
            rule: f.rule,
            entity: f.entity,
            message: f.message,
        });
        let mut issues: Vec<Issue> = warnings.chain(findings).collect();
        issues.sort_by_key(|i| i.line);
        Self {
            file: file.to_owned(),
            issues,
            rules: d.rules.rules.len(),
            lifecycles: d.rules.lifecycles.len(),
            roadmap: d.is_roadmap(),
        }
    }

    fn count(&self, severity: Severity) -> usize {
        self.issues.iter().filter(|i| i.severity == severity.name()).count()
    }

    pub fn errors(&self) -> usize {
        self.count(Severity::Error)
    }

    pub fn warnings(&self) -> usize {
        self.count(Severity::Warning)
    }

    /// `FILE:LINE: severity[code]: message` per issue, then a line that sums up.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for i in &self.issues {
            let at = i.line.map(|l| format!(":{l}")).unwrap_or_default();
            let _ = writeln!(out, "{}{at}: {}[{}]: {}", self.file, i.severity, i.code, i.message);
        }
        let found: Vec<String> = [Severity::Error, Severity::Warning, Severity::Note]
            .into_iter()
            .map(|s| (self.count(s), s.name()))
            .filter(|(n, _)| *n > 0)
            .map(|(n, name)| counted(n, name))
            .collect();
        let found = if found.is_empty() { "no findings".to_owned() } else { found.join(", ") };
        let _ = if self.roadmap && self.issues.is_empty() {
            writeln!(out, "{}: a roadmap has no business rules; they belong in ER diagrams", self.file)
        } else {
            writeln!(out, "{}: {found} in {} and {}", self.file, counted(self.rules, "rule"), counted(self.lifecycles, "lifecycle"))
        };
        out
    }

    pub fn json(&self) -> String {
        #[derive(Serialize)]
        struct Json<'a> {
            version: u32,
            file: &'a str,
            rules: usize,
            lifecycles: usize,
            errors: usize,
            warnings: usize,
            notes: usize,
            findings: &'a [Issue],
        }
        to_json(&Json {
            version: VERSION,
            file: &self.file,
            rules: self.rules,
            lifecycles: self.lifecycles,
            errors: self.errors(),
            warnings: self.warnings(),
            notes: self.count(Severity::Note),
            findings: &self.issues,
        })
    }
}

/// `1 rule`, `3 rules`.
fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// Indented JSON that ends in a newline, with every character outside ASCII written as `\uXXXX`.
/// Such characters occur inside strings only, where the escape means the same; a shell that
/// re-encodes what a program prints (Windows PowerShell does) cannot damage the output then.
fn to_json(value: &impl Serialize) -> String {
    let json = serde_json::to_string_pretty(value).expect("plain data");
    let mut out = String::with_capacity(json.len() + 1);
    for c in json.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                let _ = write!(out, "\\u{unit:04x}");
            }
        }
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mermaid::parse_any;

    const MODEL: &str = "erDiagram
    A ||--o{ B : x
    A {
        int id PK
        text name
    }
    %% rule name_set invariant on A.name: Every `A` has a name.
    %% rule name_set why: Lists show it.
";

    #[test]
    fn a_clean_file_reports_no_findings() {
        let r = Report::new("m.mmd", &parse_any(MODEL));
        assert_eq!((r.errors(), r.warnings()), (0, 0));
        assert_eq!(r.text(), "m.mmd: no findings in 1 rule and 0 lifecycles\n");
    }

    #[test]
    fn findings_are_printed_as_file_line_severity_code_message_in_file_order() {
        let broken = MODEL.replace("on A.name", "on A.nam").replace("has a name.", "has a name")
            + "    A {\n        oops\n    }\n    %% lifecycle A.name: draft --> final\n";
        let r = Report::new("docs/m.mmd", &parse_any(&broken));
        assert_eq!(
            r.text(),
            "docs/m.mmd:7: warning[wrapped-line]: the statement of `name_set` does not end in `.`, `!` or `?`: a statement stays on one line, a second line is lost\n\
             docs/m.mmd:7: error[unknown-field]: rule `name_set`: `A` has no field `nam`; did you mean `name`?\n\
             docs/m.mmd:10: warning[diagram]: cannot parse attribute `oops`\n\
             docs/m.mmd:12: warning[no-initial-state]: the lifecycle of `A.name` does not say where it starts: add `[*] --> <state>`\n\
             docs/m.mmd: 1 error, 3 warnings in 1 rule and 1 lifecycle\n"
        );
        assert_eq!((r.errors(), r.warnings()), (1, 3));
    }

    #[test]
    fn json_is_versioned_ascii_and_says_which_rule_and_entity() {
        let odd = MODEL.replace("on A.name", "on A.nam").replace("Every `A` has a name.", "Größe → “fest”, 😀.");
        let json = Report::new("m.mmd", &parse_any(&odd)).json();
        assert!(json.is_ascii() && json.ends_with("}\n"), "{json}");
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!((v["version"].as_u64(), v["file"].as_str()), (Some(1), Some("m.mmd")));
        assert_eq!((v["rules"].as_u64(), v["errors"].as_u64(), v["warnings"].as_u64(), v["notes"].as_u64()), (Some(1), Some(1), Some(0), Some(0)));
        let f = &v["findings"][0];
        assert_eq!((f["line"].as_u64(), f["severity"].as_str(), f["code"].as_str()), (Some(7), Some("error"), Some("unknown-field")));
        assert_eq!((f["rule"].as_str(), f["entity"].as_str()), (Some("name_set"), Some("A")));
        assert!(f["message"].as_str().unwrap().contains("did you mean `name`"));
        // What is not ASCII comes back unchanged from its escapes, also beyond the basic plane.
        let text = "Größe → “fest”, 😀.";
        let escaped = to_json(&text);
        assert!(escaped.is_ascii() && escaped.contains("\\ud83d\\ude00"), "{escaped}");
        assert_eq!(serde_json::from_str::<String>(&escaped).unwrap(), text);
    }

    #[test]
    fn a_warning_about_the_whole_file_has_no_line_and_a_roadmap_has_no_rules() {
        let grouped = format!("{MODEL}    %% group Gone: NOPE\n");
        let r = Report::new("m.mmd", &parse_any(&grouped));
        assert_eq!(
            r.text(),
            "m.mmd: warning[diagram]: group `Gone`: unknown entity `NOPE`\nm.mmd: 1 warning in 1 rule and 0 lifecycles\n"
        );
        let v: serde_json::Value = serde_json::from_str(&r.json()).unwrap();
        assert!(v["findings"][0]["line"].is_null() && v["findings"][0]["rule"].is_null());
        let roadmap = Report::new("plan.mmd", &parse_any("flowchart LR\n  a --> b\n"));
        assert_eq!(roadmap.text(), "plan.mmd: a roadmap has no business rules; they belong in ER diagrams\n");
        assert_eq!(roadmap.errors(), 0);
    }

    #[test]
    fn the_guide_is_the_reference() {
        assert!(GUIDE.starts_with("# Business rules in ER Nuance\n") && GUIDE.contains("## For coding agents"));
        assert!(GUIDE.is_ascii(), "a shell that re-encodes output cannot damage it");
    }
}
