//! Edits to a roadmap file, as exact line changes.
//!
//! Every edit is a [`Change`]: a list of line changes (line, old text, new text) computed from the
//! current file text. [`apply`] checks each old line before replacing it, so an edit built on a
//! stale text, or an undo after the file changed, is refused instead of clobbering the file.
//! Only the app's own lines are touched: `%% ticket` lines, single-edge lines and `%% milestone`
//! lines, all inside the roadmap's diagram (see [`crate::mermaid::diagram_lines`]).

use std::ops::Range;

use crate::mermaid::{diagram_lines, directive, split_tags, unquote};
use crate::model::RelKind;
use crate::roadmap::{EdgeLine, TicketType};

/// One line replaced (`old` and `new`), inserted (`old: None`) or deleted (`new: None`). `line` is
/// 0-based and valid at the moment this line change applies (earlier ones may have shifted lines).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineChange {
    pub line: usize,
    pub old: Option<String>,
    pub new: Option<String>,
}

/// Line changes applied in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub lines: Vec<LineChange>,
}

impl Change {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// This change, then `other` (which must be built on the text this one produces).
    pub fn then(mut self, other: Change) -> Change {
        self.lines.extend(other.lines);
        self
    }

    pub(crate) fn replace(line: usize, old: &str, new: String) -> Change {
        if old == new {
            return Change::default();
        }
        Change {
            lines: vec![LineChange {
                line,
                old: Some(old.to_owned()),
                new: Some(new),
            }],
        }
    }

    pub(crate) fn insert(line: usize, new: String) -> Change {
        Change {
            lines: vec![LineChange {
                line,
                old: None,
                new: Some(new),
            }],
        }
    }

    pub(crate) fn delete(line: usize, old: &str) -> Change {
        Change {
            lines: vec![LineChange {
                line,
                old: Some(old.to_owned()),
                new: None,
            }],
        }
    }
}

/// Applies `c` to `text`. Fails without changing anything if a line to replace or delete is not
/// what the change expects. Keeps the line endings and the final newline.
pub fn apply(text: &str, c: &Change) -> Result<String, String> {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let changed = |n: usize| format!("the file changed on line {}", n + 1);
    for lc in &c.lines {
        if let Some(old) = &lc.old
            && lines.get(lc.line) != Some(old)
        {
            return Err(changed(lc.line));
        }
        match (&lc.old, &lc.new) {
            (Some(_), Some(new)) => lines[lc.line] = new.clone(),
            (Some(_), None) => {
                lines.remove(lc.line);
            }
            (None, Some(new)) if lc.line <= lines.len() => lines.insert(lc.line, new.clone()),
            (None, Some(_)) => return Err(changed(lc.line)),
            (None, None) => {}
        }
    }
    let mut out = lines.join(nl);
    if text.ends_with('\n') || (text.is_empty() && !out.is_empty()) {
        out.push_str(nl);
    }
    Ok(out)
}

/// The change that undoes `c` (applied to the text `c` produced).
pub fn invert(c: &Change) -> Change {
    let lines = c.lines.iter().rev().map(|lc| LineChange {
        line: lc.line,
        old: lc.new.clone(),
        new: lc.old.clone(),
    });
    Change {
        lines: lines.collect(),
    }
}

/// The words of a `%% ticket` line, by kind. `None` / empty means not written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TicketAttrs {
    pub ty: Option<TicketType>,
    pub tags: Vec<String>,
    /// A milestone name, or `no` for won't do.
    pub plan: Option<String>,
    pub value: Option<String>,
    pub complexity: Option<String>,
    pub debt: Option<String>,
    /// Words the app does not know, kept at the end.
    pub other: Vec<String>,
}

impl TicketAttrs {
    fn parse(text: &str) -> Self {
        let (tags, rest) = split_tags(text);
        let mut t = TicketAttrs {
            tags,
            ..Default::default()
        };
        for word in rest.split_whitespace() {
            if let Some(ty) = TicketType::ALL.into_iter().find(|ty| ty.name() == word) {
                t.ty = Some(ty);
                continue;
            }
            let slot = match word.split_once('=') {
                Some(("plan", _)) => &mut t.plan,
                Some(("value", _)) => &mut t.value,
                Some(("complexity", _)) => &mut t.complexity,
                Some(("debt", _)) => &mut t.debt,
                _ => {
                    t.other.push(word.to_owned());
                    continue;
                }
            };
            *slot = word.split_once('=').map(|(_, v)| v.to_owned());
        }
        t
    }

    fn words(&self) -> String {
        let mut w: Vec<String> = Vec::new();
        w.extend(self.ty.map(|t| t.name().to_owned()));
        w.extend(self.tags.iter().map(|t| format!("#{t}")));
        for (key, v) in [
            ("plan", &self.plan),
            ("value", &self.value),
            ("complexity", &self.complexity),
            ("debt", &self.debt),
        ] {
            w.extend(v.as_ref().map(|v| format!("{key}={v}")));
        }
        w.extend(self.other.iter().cloned());
        w.join(" ")
    }
}

/// The text as lines, and the range of the roadmap's diagram in it.
fn lines_of(text: &str) -> (Vec<&str>, Range<usize>) {
    (text.lines().collect(), diagram_lines(text))
}

pub(crate) fn indent(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

/// The body after `%% <keyword>` on a comment line.
fn directive_body<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    directive(line.trim().strip_prefix("%%")?.trim(), keyword).map(str::trim)
}

/// The `%% ticket` line of `id`: its index and the text after the `:`.
fn ticket_line<'a>(lines: &[&'a str], range: &Range<usize>, id: &str) -> Option<(usize, &'a str)> {
    range.clone().find_map(|i| {
        let (who, text) = directive_body(lines[i], "ticket")?.split_once(':')?;
        (unquote(who.trim()) == id).then_some((i, text.trim()))
    })
}

/// Where a new line goes at the end of the diagram: before trailing blank lines.
fn diagram_end(lines: &[&str], range: &Range<usize>) -> usize {
    let mut end = range.end;
    while end > range.start + 1 && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    end
}

/// Rewrites (or adds) the `%% ticket` line of `id` with `edit` applied, in the canonical order
/// `%% ticket <id>: <type> #tags plan=… value=… complexity=… debt=… <other words>`.
pub fn ticket_change(
    text: &str,
    id: &str,
    edit: impl FnOnce(&mut TicketAttrs),
) -> Result<Change, String> {
    let (lines, range) = lines_of(text);
    let render = |indent: &str, attrs: &TicketAttrs| {
        let words = attrs.words();
        if words.is_empty() {
            format!("{indent}%% ticket {id}:")
        } else {
            format!("{indent}%% ticket {id}: {words}")
        }
    };
    if let Some((i, body)) = ticket_line(&lines, &range, id) {
        let mut attrs = TicketAttrs::parse(body);
        edit(&mut attrs);
        return Ok(Change::replace(
            i,
            lines[i],
            render(indent(lines[i]), &attrs),
        ));
    }
    let mut attrs = TicketAttrs::default();
    edit(&mut attrs);
    if attrs == TicketAttrs::default() {
        return Ok(Change::default());
    }
    let last = range
        .clone()
        .rev()
        .find(|&i| directive_body(lines[i], "ticket").is_some());
    let (at, ind) = match last {
        Some(i) => (i + 1, indent(lines[i])),
        None => (diagram_end(&lines, &range), "  "),
    };
    Ok(Change::insert(at, render(ind, &attrs)))
}

/// Sets the plan of several tickets (id, milestone name or `no`, `None` = undecided) as one change,
/// each step built on the text the previous one produced.
pub fn set_plans(text: &str, plans: &[(String, Option<String>)]) -> Result<Change, String> {
    let (mut text, mut all) = (text.to_owned(), Change::default());
    for (id, plan) in plans {
        let c = ticket_change(&text, id, |t| t.plan = plan.clone())?;
        text = apply(&text, &c)?;
        all = all.then(c);
    }
    Ok(all)
}

fn arrow(kind: RelKind) -> Result<&'static str, String> {
    match kind {
        RelKind::Dependency => Ok("-->"),
        RelKind::Conflict => Ok("-.-"),
        RelKind::Er => Err("not a roadmap edge".to_owned()),
    }
}

fn check_label(label: &str) -> Result<&str, String> {
    let label = label.trim();
    // `;` would end the Mermaid statement in the middle of the label.
    if label.contains(['|', '\n', '"', ';']) {
        return Err("a label cannot contain `|`, `;` or `\"`".to_owned());
    }
    Ok(label)
}

fn edge_text(a: &str, arrow: &str, label: &str, b: &str) -> String {
    if label.is_empty() {
        format!("{a} {arrow} {b}")
    } else {
        format!("{a} {arrow}|{label}| {b}")
    }
}

/// A new edge line at the end of the diagram: `a --> b`, `a -.-|label| b`.
pub fn add_edge(
    text: &str,
    a: &str,
    b: &str,
    kind: RelKind,
    label: &str,
) -> Result<Change, String> {
    let (lines, range) = lines_of(text);
    let line = format!("  {}", edge_text(a, arrow(kind)?, check_label(label)?, b));
    Ok(Change::insert(diagram_end(&lines, &range), line))
}

/// The file line of an edge, if the app may rewrite it: the line must still hold exactly this
/// edge (a to b, of this kind) and nothing else, or the file changed since it was read.
fn own_edge_line<'a>(
    lines: &[&'a str],
    range: &Range<usize>,
    at: EdgeLine,
    (a, b, kind): (&str, &str, RelKind),
) -> Result<(usize, &'a str), String> {
    let i = range.start + at.line;
    if at.shared {
        return Err(format!(
            "this edge is written together with others on line {}; edit it in the file",
            i + 1
        ));
    }
    let only_this_edge = |line: &str| {
        let d = crate::flowchart::parse(&format!("flowchart LR\n{line}"));
        let alone = d
            .roadmap
            .as_ref()
            .is_some_and(|rm| rm.edge_lines.len() == 1 && !rm.edge_lines[0].shared);
        alone
            && d.relationships.first().is_some_and(|r| {
                r.kind == kind && d.entities[r.a].id == a && d.entities[r.b].id == b
            })
    };
    match lines.get(i) {
        Some(line) if i < range.end && only_this_edge(line) => Ok((i, line)),
        _ => Err(format!("the file changed on line {}", i + 1)),
    }
}

/// Deletes the edge's line (only when the line holds just this edge).
pub fn remove_edge(
    text: &str,
    at: EdgeLine,
    a: &str,
    b: &str,
    kind: RelKind,
) -> Result<Change, String> {
    let (lines, range) = lines_of(text);
    let (i, line) = own_edge_line(&lines, &range, at, (a, b, kind))?;
    Ok(Change::delete(i, line))
}

/// Rewrites the edge's line with a new label (empty: no label), keeping its arrow style.
pub fn set_edge_label(
    text: &str,
    at: EdgeLine,
    a: &str,
    b: &str,
    kind: RelKind,
    label: &str,
) -> Result<Change, String> {
    let (lines, range) = lines_of(text);
    let (i, line) = own_edge_line(&lines, &range, at, (a, b, kind))?;
    let label = check_label(label)?;
    let rest = line.trim_start().strip_prefix(a).unwrap_or("").trim_start();
    let style: String = rest
        .chars()
        .take_while(|c| matches!(c, '-' | '=' | '.' | '>'))
        .collect();
    let style = if style.chars().count() >= 3 {
        style
    } else {
        arrow(kind)?.to_owned()
    };
    Ok(Change::replace(
        i,
        line,
        format!("{}{}", indent(line), edge_text(a, &style, label, b)),
    ))
}

/// The `%% milestone` lines: (line index, name).
fn milestone_lines<'a>(lines: &[&'a str], range: &Range<usize>) -> Vec<(usize, &'a str)> {
    range
        .clone()
        .filter_map(|i| directive_body(lines[i], "milestone").map(|n| (i, n)))
        .collect()
}

fn check_name(name: &str, existing: &[(usize, &str)]) -> Result<(), String> {
    if name.is_empty() || name.contains(char::is_whitespace) {
        return Err("a milestone name cannot be empty or contain spaces".to_owned());
    }
    if name == "no" {
        return Err("`no` means won't do; choose another name".to_owned());
    }
    if existing.iter().any(|(_, n)| *n == name) {
        return Err(format!("there is already a milestone `{name}`"));
    }
    Ok(())
}

fn find_milestone(ms: &[(usize, &str)], name: &str) -> Result<usize, String> {
    ms.iter()
        .position(|(_, n)| *n == name)
        .ok_or_else(|| format!("no milestone `{name}`"))
}

/// Adds `%% milestone <name>` after the last milestone line, else after the header line.
pub fn add_milestone(text: &str, name: &str) -> Result<Change, String> {
    let (lines, range) = lines_of(text);
    let ms = milestone_lines(&lines, &range);
    check_name(name, &ms)?;
    let (at, ind) = match ms.last() {
        Some(&(i, _)) => (i + 1, indent(lines[i])),
        None => {
            let header = range.clone().find(|&i| {
                matches!(
                    lines[i].split_whitespace().next(),
                    Some("flowchart" | "graph")
                )
            });
            (
                header.ok_or("the diagram has no `flowchart` line")? + 1,
                "  ",
            )
        }
    };
    Ok(Change::insert(at, format!("{ind}%% milestone {name}")))
}

/// Every `plan=<old>` word on the diagram's ticket lines replaced by `new` (`None`: removed).
fn replan(lines: &[&str], range: &Range<usize>, old: &str, new: Option<&str>) -> Change {
    let word = format!("plan={old}");
    let mut c = Change::default();
    for i in range.clone() {
        if directive_body(lines[i], "ticket").is_none()
            || !lines[i].split_whitespace().any(|w| w == word)
        {
            continue;
        }
        let rewritten: Vec<String> = lines[i]
            .split(' ')
            .filter(|w| new.is_some() || *w != word)
            .map(|w| {
                if w == word {
                    format!("plan={}", new.unwrap_or_default())
                } else {
                    w.to_owned()
                }
            })
            .collect();
        c = c.then(Change::replace(i, lines[i], rewritten.join(" ")));
    }
    c
}

/// Renames a milestone and every `plan=` that refers to it, inside the diagram only.
pub fn rename_milestone(text: &str, old: &str, new: &str) -> Result<Change, String> {
    let (lines, range) = lines_of(text);
    let ms = milestone_lines(&lines, &range);
    let k = find_milestone(&ms, old)?;
    if old == new {
        return Ok(Change::default());
    }
    check_name(new, &ms)?;
    let i = ms[k].0;
    let head = Change::replace(
        i,
        lines[i],
        format!("{}%% milestone {new}", indent(lines[i])),
    );
    Ok(head.then(replan(&lines, &range, old, Some(new))))
}

/// Moves a milestone one place earlier (`up`) or later.
pub fn move_milestone(text: &str, name: &str, up: bool) -> Result<Change, String> {
    let (lines, range) = lines_of(text);
    let ms = milestone_lines(&lines, &range);
    let k = find_milestone(&ms, name)?;
    let other = if up {
        k.checked_sub(1)
    } else {
        Some(k + 1).filter(|&o| o < ms.len())
    };
    let Some(o) = other else {
        return Err(format!(
            "`{name}` is already {}",
            if up { "first" } else { "last" }
        ));
    };
    let ((i, _), (j, _)) = (ms[k], ms[o]);
    Ok(
        Change::replace(i, lines[i], lines[j].to_owned()).then(Change::replace(
            j,
            lines[j],
            lines[i].to_owned(),
        )),
    )
}

/// Removes a milestone; tickets planned in it become undecided.
pub fn remove_milestone(text: &str, name: &str) -> Result<Change, String> {
    let (lines, range) = lines_of(text);
    let ms = milestone_lines(&lines, &range);
    let i = ms[find_milestone(&ms, name)?].0;
    // Rewrites first: they keep line numbers, the deletion comes last.
    Ok(replan(&lines, &range, name, None).then(Change::delete(i, lines[i])))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::RelKind;
    use crate::roadmap::EdgeLine;

    const SRC: &str = "flowchart LR\n  %% milestone m1\n  %% milestone m2\n  a --> b\n  c --> d --> e\n  %% ticket a: spike #x plan=m1 value=high\n";

    fn ok(c: Result<Change, String>, text: &str) -> String {
        apply(text, &c.unwrap()).unwrap()
    }

    #[test]
    fn apply_and_invert_round_trip_and_refuse_stale_lines() {
        let c = ticket_change(SRC, "a", |t| t.plan = Some("m2".into())).unwrap();
        let edited = apply(SRC, &c).unwrap();
        assert!(edited.contains("  %% ticket a: spike #x plan=m2 value=high\n"));
        assert_eq!(apply(&edited, &invert(&c)).unwrap(), SRC);
        let moved = edited.replace("plan=m2", "plan=m1");
        assert!(apply(&moved, &invert(&c)).unwrap_err().contains("line 6"));
    }

    #[test]
    fn missing_ticket_lines_are_added_inside_the_diagram() {
        let out = ok(
            ticket_change(SRC, "b", |t| t.value = Some("low".into())),
            SRC,
        );
        assert!(
            out.ends_with("  %% ticket a: spike #x plan=m1 value=high\n  %% ticket b: value=low\n"),
            "{out}"
        );
        let md = "# Plan\n```mermaid\nflowchart LR\na --> b\n```\nprose plan=m1\n";
        let out = ok(ticket_change(md, "a", |t| t.plan = Some("no".into())), md);
        assert_eq!(
            out,
            "# Plan\n```mermaid\nflowchart LR\na --> b\n  %% ticket a: plan=no\n```\nprose plan=m1\n"
        );
    }

    #[test]
    fn edges_are_added_removed_and_relabelled_only_on_their_own_line() {
        let out = ok(add_edge(SRC, "b", "c", RelKind::Conflict, "budget"), SRC);
        assert!(out.ends_with("  b -.-|budget| c\n"), "{out}");
        let own = EdgeLine {
            line: 3,
            shared: false,
        };
        assert!(!ok(remove_edge(SRC, own, "a", "b", RelKind::Dependency), SRC).contains("a --> b"));
        assert!(
            ok(
                set_edge_label(SRC, own, "a", "b", RelKind::Dependency, "layout"),
                SRC
            )
            .contains("  a -->|layout| b\n")
        );
        let shared = EdgeLine {
            line: 4,
            shared: true,
        };
        assert!(
            remove_edge(SRC, shared, "c", "d", RelKind::Dependency)
                .unwrap_err()
                .contains("line 5")
        );
    }

    #[test]
    fn milestones_rename_everywhere_in_the_diagram_only() {
        let md = "intro plan=m1\n```mermaid\nflowchart LR\n%% milestone m1\na\n%% ticket a: plan=m1\n```\n";
        let out = ok(rename_milestone(md, "m1", "v1.0"), md);
        assert_eq!(
            out,
            "intro plan=m1\n```mermaid\nflowchart LR\n%% milestone v1.0\na\n%% ticket a: plan=v1.0\n```\n"
        );
        assert!(rename_milestone(md, "m1", "has space").is_err());
        let out = ok(remove_milestone(SRC, "m1"), SRC);
        assert!(!out.contains("milestone m1") && out.contains("%% ticket a: spike #x value=high"));
        let out = ok(move_milestone(SRC, "m2", true), SRC);
        assert!(out.find("milestone m2").unwrap() < out.find("milestone m1").unwrap());
        let out = ok(add_milestone(SRC, "m3"), SRC);
        assert!(out.find("milestone m3").unwrap() > out.find("milestone m2").unwrap());
    }

    #[test]
    fn a_stale_edge_line_is_refused_not_rewritten() {
        // The parse said a --> b was on line 1; since then x --> y was inserted above it.
        let text = "flowchart LR\n  x --> y\n  a --> b\n";
        let stale = EdgeLine {
            line: 1,
            shared: false,
        };
        assert!(
            remove_edge(text, stale, "a", "b", RelKind::Dependency)
                .unwrap_err()
                .contains("changed")
        );
        assert!(
            set_edge_label(text, stale, "a", "b", RelKind::Dependency, "L")
                .unwrap_err()
                .contains("changed")
        );
        let titled = "flowchart LR\n  a[\"A\"] --> b\n";
        assert!(
            remove_edge(titled, stale, "a", "b", RelKind::Dependency).is_err(),
            "a line that declares a title is not the app's"
        );
    }

    #[test]
    fn labels_that_mermaid_would_split_are_refused() {
        let own = EdgeLine {
            line: 3,
            shared: false,
        };
        assert!(
            set_edge_label(
                SRC,
                own,
                "a",
                "b",
                RelKind::Dependency,
                "blocked; needs API"
            )
            .is_err()
        );
        assert!(add_edge(SRC, "a", "c", RelKind::Dependency, "x;y").is_err());
    }
}
