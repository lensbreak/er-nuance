//! Roadmaps: tickets (boxes) in epics (groups), with dependencies and conflicts between them,
//! planned into milestones. Tickets reuse [`crate::model::Entity`] for id, title, description and
//! tags; what only tickets have lives here, parallel to the diagram's entities.

use std::collections::BTreeMap;

use crate::model::{Diagram, RelKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TicketType {
    #[default]
    Story,
    Spike,
    Bug,
    Task,
    Chore,
}

impl TicketType {
    pub const ALL: [Self; 5] = [Self::Story, Self::Spike, Self::Bug, Self::Task, Self::Chore];

    pub fn name(self) -> &'static str {
        match self {
            Self::Story => "story",
            Self::Spike => "spike",
            Self::Bug => "bug",
            Self::Task => "task",
            Self::Chore => "chore",
        }
    }

    /// The badge letter: S, K, B, T, C.
    pub fn letter(self) -> char {
        match self {
            Self::Story => 'S',
            Self::Spike => 'K',
            Self::Bug => 'B',
            Self::Task => 'T',
            Self::Chore => 'C',
        }
    }
}

/// Value, build complexity or technical debt: unknown until someone says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rating {
    #[default]
    Unknown,
    Low,
    High,
}

impl Rating {
    pub fn mark(self) -> char {
        match self {
            Self::Unknown => '○',
            Self::Low => '◐',
            Self::High => '●',
        }
    }
}

/// Which of a ticket's three ratings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RatingKind {
    Value,
    Complexity,
    Debt,
}

impl RatingKind {
    /// The attribute name in the file: `value=`, `complexity=`, `debt=`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Value => "value",
            Self::Complexity => "complexity",
            Self::Debt => "debt",
        }
    }

    /// The word written for a rating: low / high (debt: lower / higher); `None` when unknown.
    pub fn word(self, r: Rating) -> Option<&'static str> {
        match (self, r) {
            (_, Rating::Unknown) => None,
            (Self::Debt, Rating::Low) => Some("lower"),
            (Self::Debt, Rating::High) => Some("higher"),
            (_, Rating::Low) => Some("low"),
            (_, Rating::High) => Some("high"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Plan {
    #[default]
    Undecided,
    /// Will do, in this milestone (index into [`Roadmap::milestones`]).
    In(usize),
    WontDo,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ticket {
    pub ty: TicketType,
    pub plan: Plan,
    pub value: Rating,
    pub complexity: Rating,
    pub debt: Rating,
    pub risks: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Roadmap {
    /// In order: time runs left to right.
    pub milestones: Vec<String>,
    /// One per entity of the diagram.
    pub tickets: Vec<Ticket>,
    /// Risks of epics, by epic title.
    pub epic_risks: BTreeMap<String, Vec<String>>,
    /// Where each relationship is written, one per relationship of the diagram.
    pub edge_lines: Vec<EdgeLine>,
}

/// The source line of an edge: 0-based, relative to the diagram source. `shared` when the line
/// also writes other edges or declares nodes, so the app must not rewrite it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EdgeLine {
    pub line: usize,
    pub shared: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagKind {
    /// The prerequisite is planned in a later milestone than the ticket that needs it.
    NeedsLater,
    /// A planned ticket needs something that is still undecided.
    NeedsUndecided,
    /// Both sides of a conflict are planned (only possible by editing the file by hand).
    ConflictBothPlanned,
}

/// Something in the plan that needs a decision, on one relationship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flag {
    pub kind: FlagKind,
    pub rel: usize,
}

/// What follows from the plan: which tickets are muted, and what is flagged.
#[derive(Clone, Debug, Default)]
pub struct Analysis {
    /// Per entity: the won't-do ticket that mutes it (itself, or a prerequisite, transitively).
    pub muted: Vec<Option<usize>>,
    pub flags: Vec<Flag>,
}

/// Muting and flags for a roadmap; empty for ER diagrams.
pub fn analyze(d: &Diagram) -> Analysis {
    let Some(rm) = &d.roadmap else { return Analysis::default() };
    let n = d.entities.len();
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); n];
    for r in d.relationships.iter().filter(|r| r.kind == RelKind::Dependency) {
        dependents[r.a].push(r.b);
    }
    let mut muted = vec![None; n];
    for cause in (0..n).filter(|&e| rm.tickets[e].plan == Plan::WontDo) {
        let mut todo = vec![cause];
        while let Some(e) = todo.pop() {
            if muted[e].is_some() {
                continue;
            }
            muted[e] = Some(cause);
            todo.extend(dependents[e].iter().copied());
        }
    }
    let plan = |e: usize| rm.tickets[e].plan;
    let flags = d
        .relationships
        .iter()
        .enumerate()
        .filter_map(|(rel, r)| {
            let kind = match (r.kind, plan(r.a), plan(r.b)) {
                (RelKind::Dependency, Plan::In(pre), Plan::In(dep)) if pre > dep => FlagKind::NeedsLater,
                (RelKind::Dependency, Plan::Undecided, Plan::In(_)) => FlagKind::NeedsUndecided,
                (RelKind::Conflict, Plan::In(_), Plan::In(_)) => FlagKind::ConflictBothPlanned,
                _ => return None,
            };
            Some(Flag { kind, rel })
        })
        .collect();
    Analysis { muted, flags }
}

/// Whether ticket `e` is planned in `milestone` or an earlier one.
/// What planning `tickets` as `plan` changes: the tickets themselves and, when they are planned
/// into a milestone, every other ticket they conflict with switches to won't do. Only tickets whose
/// plan actually changes are listed; the given ones first, in order.
pub fn plan_changes(d: &Diagram, tickets: &[usize], plan: Plan) -> Vec<(usize, Plan)> {
    let Some(rm) = &d.roadmap else { return Vec::new() };
    let current = |e: usize| rm.tickets.get(e).map(|t| t.plan).unwrap_or_default();
    let mut out: Vec<(usize, Plan)> = Vec::new();
    for &e in tickets {
        if current(e) != plan && !out.iter().any(|&(x, _)| x == e) {
            out.push((e, plan));
        }
    }
    if matches!(plan, Plan::In(_)) {
        for r in d.relationships.iter().filter(|r| r.kind == RelKind::Conflict) {
            for (me, other) in [(r.a, r.b), (r.b, r.a)] {
                if tickets.contains(&me)
                    && !tickets.contains(&other)
                    && current(other) != Plan::WontDo
                    && !out.iter().any(|&(x, _)| x == other)
                {
                    out.push((other, Plan::WontDo));
                }
            }
        }
    }
    out
}

pub fn lit(rm: &Roadmap, e: usize, milestone: usize) -> bool {
    matches!(rm.tickets[e].plan, Plan::In(m) if m <= milestone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flowchart::parse;

    #[test]
    fn planning_switches_conflicting_tickets_off() {
        let d = parse("flowchart LR\n%% milestone m1\na -.- b\na -.- c\nd\n%% ticket c: plan=no\n");
        let i = |id: &str| d.entity_index(id).unwrap();
        assert_eq!(plan_changes(&d, &[i("a")], Plan::In(0)), [(i("a"), Plan::In(0)), (i("b"), Plan::WontDo)]);
        assert_eq!(plan_changes(&d, &[i("a")], Plan::WontDo), [(i("a"), Plan::WontDo)]);
        assert_eq!(plan_changes(&d, &[i("a"), i("b")], Plan::In(0)), [(i("a"), Plan::In(0)), (i("b"), Plan::In(0))], "both chosen: no cascade between them");
        assert!(plan_changes(&d, &[i("c")], Plan::WontDo).is_empty(), "no change, no entry");
    }

    #[test]
    fn wont_do_mutes_dependents_transitively_and_cycles_terminate() {
        let d = parse("flowchart LR\na --> b\nb --> c\nc --> b\nx --> y\n%% ticket a: plan=no\n");
        let an = analyze(&d);
        let i = |id: &str| d.entity_index(id).unwrap();
        assert_eq!(an.muted[i("a")], Some(i("a")));
        assert_eq!(an.muted[i("b")], Some(i("a")));
        assert_eq!(an.muted[i("c")], Some(i("a")), "through the b<->c cycle");
        assert_eq!(an.muted[i("x")], None);
        assert_eq!(an.muted[i("y")], None);
    }

    #[test]
    fn flags_backward_undecided_and_double_planned_conflicts() {
        let d = parse("flowchart LR\n%% milestone m1\n%% milestone m2\nlate --> early\nopen --> planned\np --- q\n\
%% ticket late: plan=m2\n%% ticket early: plan=m1\n%% ticket planned: plan=m1\n%% ticket p: plan=m1\n%% ticket q: plan=m2\n");
        let kinds: Vec<FlagKind> = analyze(&d).flags.iter().map(|f| f.kind).collect();
        assert_eq!(kinds, [FlagKind::NeedsLater, FlagKind::NeedsUndecided, FlagKind::ConflictBothPlanned]);
    }

    #[test]
    fn lit_is_cumulative_up_to_the_milestone() {
        let d = parse("flowchart LR\n%% milestone m1\n%% milestone m2\na\nb\nc\n%% ticket a: plan=m1\n%% ticket b: plan=m2\n");
        let rm = d.roadmap.as_ref().unwrap();
        let i = |id: &str| d.entity_index(id).unwrap();
        assert!(lit(rm, i("a"), 0) && !lit(rm, i("b"), 0));
        assert!(lit(rm, i("a"), 1) && lit(rm, i("b"), 1));
        assert!(!lit(rm, i("c"), 1), "undecided is never lit");
    }
}
