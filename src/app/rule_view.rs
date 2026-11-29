//! Showing business rules (see [`crate::rules`]): the rules that reach an entity, and a rule with
//! its details. View-only: rules are written in the file.

use egui::RichText;

use super::{Action, description_job};
use crate::canvas::Palette;
use crate::model::Diagram;
use crate::rules::{Severity, Target, Via};
use crate::scene::Scene;

/// The rules that reach entity `e`, by how they do.
pub(super) fn entity_rules(ui: &mut egui::Ui, scene: &Scene, e: usize, actions: &mut Vec<Action>) {
    let reaching = &scene.rules.of_entity[e];
    if reaching.is_empty() {
        return;
    }
    ui.separator();
    ui.label(RichText::new(format!("Rules ({})", reaching.len())).strong());
    let parts: [(&str, &[Via]); 4] = [
        ("On this entity", &[Via::Anchor]),
        ("Also affects it", &[Via::Target, Via::Mention]),
        ("Via a tag", &[Via::Tag]),
        ("Via its group", &[Via::Group]),
    ];
    for (title, ways) in parts {
        let rules: Vec<usize> = reaching.iter().filter(|(_, via)| ways.contains(via)).map(|(r, _)| *r).collect();
        if rules.is_empty() {
            continue;
        }
        ui.label(RichText::new(title).weak());
        for r in rules {
            rule_card(ui, scene, r, actions);
        }
    }
}

/// The lifecycles of the fields of entity `e`: where a status starts, and what can follow what.
pub(super) fn lifecycles(ui: &mut egui::Ui, scene: &Scene, e: usize) {
    let id = &scene.diagram.entities[e].id;
    for lc in scene.diagram.rules.lifecycles.iter().filter(|l| l.entity == *id) {
        ui.separator();
        ui.label(RichText::new(format!("Lifecycle of {}", lc.field)).strong());
        if !lc.initial.is_empty() {
            ui.label(RichText::new(format!("starts as {}", lc.initial.join(", "))).weak());
        }
        for state in lc.states() {
            let next: Vec<String> = lc
                .transitions
                .iter()
                .filter(|t| t.from == state)
                .map(|t| if t.label.is_empty() { t.to.clone() } else { format!("{} ({})", t.to, t.label) })
                .collect();
            if !next.is_empty() {
                ui.label(RichText::new(format!("{state} → {}", next.join(", "))).monospace());
            }
        }
        if !lc.ends.is_empty() {
            ui.label(RichText::new(format!("ends as {}", lc.ends.join(", "))).weak());
        }
    }
}

/// The rules about the whole model: those without targets.
pub(super) fn model_rules(ui: &mut egui::Ui, scene: &Scene, actions: &mut Vec<Action>) {
    let rules: Vec<usize> = (0..scene.diagram.rules.rules.len())
        .filter(|&r| scene.diagram.rules.rules[r].targets.is_empty())
        .collect();
    if rules.is_empty() {
        return;
    }
    ui.separator();
    ui.label(RichText::new(format!("Rules about the whole model ({})", rules.len())).strong());
    for r in rules {
        rule_card(ui, scene, r, actions);
    }
}

/// The entity a target leads to, if it names one.
fn target_entity(d: &Diagram, t: &Target) -> Option<usize> {
    match t {
        Target::Entity(e) | Target::Field(e, _) => d.entity_index(e),
        Target::Tag(_) | Target::Group(_) => None,
    }
}

/// One rule: id and kind, statement, what it is about, why, examples, and what is wrong with it.
fn rule_card(ui: &mut egui::Ui, scene: &Scene, r: usize, actions: &mut Vec<Action>) {
    let d = &scene.diagram;
    let rule = &d.rules.rules[r];
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&rule.id).monospace().strong());
        ui.label(RichText::new(rule.kind.name()).weak());
        for tag in &rule.tags {
            ui.label(RichText::new(format!("#{tag}")).weak());
        }
    });
    ui.label(description_job(ui, &rule.text, ui.available_width()));
    if !rule.targets.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("on").weak());
            for t in &rule.targets {
                match target_entity(d, t) {
                    Some(e) => {
                        if ui.link(t.to_string()).clicked() {
                            actions.push(Action::Reveal(e));
                        }
                    }
                    None => {
                        ui.label(t.to_string());
                    }
                }
            }
        });
    }
    for why in &rule.why {
        ui.label(RichText::new(format!("why: {why}")).weak());
    }
    for ex in &rule.examples {
        ui.label(RichText::new(format!("{}: {}", ex.verdict.word(), ex.text)).weak());
    }
    let pal = Palette::new(ui.visuals().dark_mode);
    for f in scene.findings.iter().filter(|f| f.rule.as_deref() == Some(rule.id.as_str())) {
        let color = match f.code.severity() {
            Severity::Error => pal.removed,
            Severity::Warning => pal.changed,
        };
        ui.label(RichText::new(format!("{}: {}", f.code.name(), f.message)).color(color));
    }
    ui.add_space(2.0);
}
