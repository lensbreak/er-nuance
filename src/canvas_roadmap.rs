//! Painting roadmaps: milestone columns, epic rows, tickets and their dependencies and conflicts.
//! See the approved mockup: planned tickets look engraved in their cell, open ones float with a
//! dashed border, won't-do ones are muted; focus mode highlights the open ones.

use egui::{Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};

use super::{Canvas, EdgeHit, exit_point};
use crate::model::RelKind;
use crate::roadmap::{FlagKind, Plan, TicketType, lit};
use crate::scene::{Font, PAD, Scene, TICKET_BADGE, VisEdge, Which};
use crate::timeline::COL_W;

/// How a ticket is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketLook {
    /// Planned: flat, inset, in its cell; `lit` when planned up to the selected milestone.
    Engraved { lit: bool },
    /// Open: raised, dashed border; `highlight` in focus mode.
    Floating { highlight: bool },
    /// Won't do, or needing something that won't be done.
    Muted,
}

pub fn ticket_look(plan: Plan, muted: bool, lit: bool, focus_open: bool) -> TicketLook {
    match plan {
        _ if muted => TicketLook::Muted,
        Plan::In(_) => TicketLook::Engraved { lit },
        Plan::Undecided | Plan::WontDo => TicketLook::Floating { highlight: focus_open },
    }
}

/// Which colour an edge gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeTone {
    /// A flag: red for later or double-planned work, amber for undecided prerequisites.
    Flag(FlagKind),
    Selected,
    Conflict,
    Plain,
}

pub fn edge_tone(kind: RelKind, flag: Option<FlagKind>, lit: bool) -> EdgeTone {
    // A flag keeps its colour when selected: that is exactly when someone looks at it.
    match (kind, flag, lit) {
        (_, Some(f), _) => EdgeTone::Flag(f),
        (_, None, true) => EdgeTone::Selected,
        (RelKind::Conflict, None, false) => EdgeTone::Conflict,
        _ => EdgeTone::Plain,
    }
}

fn type_color(ty: TicketType) -> Color32 {
    match ty {
        TicketType::Story => Color32::from_rgb(0x7f, 0xb6, 0xff),
        TicketType::Spike => Color32::from_rgb(0xff, 0xb7, 0x4d),
        TicketType::Bug => Color32::from_rgb(0xe5, 0x73, 0x73),
        TicketType::Task => Color32::from_rgb(0x4d, 0xb6, 0xac),
        TicketType::Chore => Color32::from_rgb(0xa0, 0xa4, 0xad),
    }
}

impl Canvas<'_> {
    fn conflict_color(&self) -> Color32 {
        if self.pal.dark { Color32::from_rgb(0xc7, 0x7d, 0xff) } else { Color32::from_rgb(0x8e, 0x44, 0xad) }
    }

    fn dashed_rect(&self, r: Rect, stroke: Stroke) {
        let z = self.z().max(0.3);
        let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        self.painter.extend(Shape::dashed_line(&pts, stroke, 5.0 * z, 3.5 * z));
    }

    /// Milestone columns with their headers, behind everything.
    pub fn timeline(&self, scene: &Scene) {
        let Some(t) = &scene.timeline else { return };
        let Some(rm) = &scene.diagram.roadmap else { return };
        let bounds = scene.bounds(Which::Shown);
        let (top, bottom) = (bounds.min.y - 40.0, bounds.max.y + 20.0);
        for (c, &x) in t.columns.iter().enumerate() {
            let x1 = t.columns.get(c + 1).copied().unwrap_or(t.width.max(x + COL_W));
            let col = self.screen(Rect::from_min_max(pos2(x, top), pos2(x1, bottom)));
            let selected = self.hl.milestone == Some(c);
            if selected {
                self.painter.rect_filled(col, 0.0, self.pal.accent.gamma_multiply(0.07));
            }
            let dash = Stroke::new(1.0, self.pal.ent_stroke.gamma_multiply(0.6));
            self.painter.extend(Shape::dashed_line(&[col.left_top(), col.left_bottom()], dash, 4.0, 4.0));
            let name = rm.milestones.get(c).map_or("Open", String::as_str);
            let color = if selected { self.pal.accent } else { self.pal.muted };
            self.text(col.left_top() + vec2(8.0, 6.0) * self.z().max(0.5), Align2::LEFT_TOP, name, Font::Title, color);
        }
    }

    /// An open epic: a row band with its title.
    pub fn epic_row(&self, scene: &Scene, g: usize) {
        let r = self.screen(scene.group_rect(g, Which::Shown));
        if !self.visible(r) {
            return;
        }
        let st = &scene.grps[g];
        let color = self.pal.group(st.hue);
        self.painter.rect_filled(r, self.radius(6.0), self.pal.group_tint(st.hue).gamma_multiply(0.5));
        let line = Stroke::new(1.0, color.gamma_multiply(0.5));
        self.painter.hline(r.x_range(), r.min.y, line);
        let z = self.z();
        self.triangle(pos2(r.min.x + (PAD + 5.0) * z, r.min.y + 14.0 * z), true, color);
        self.text(pos2(r.min.x + (PAD + 16.0) * z, r.min.y + 14.0 * z), Align2::LEFT_CENTER, &scene.grouping.groups[g].name, Font::Title, color);
        let stroke = self.outline(crate::scene::NodeRef::Group(g), Stroke::NONE, false);
        if stroke != Stroke::NONE {
            self.painter.rect_stroke(r, self.radius(6.0), stroke, StrokeKind::Inside);
        }
    }

    /// A collapsed epic: its title and how many tickets sit in each column.
    pub fn epic_summary(&self, scene: &Scene, g: usize) {
        let (Some(t), Some(rm)) = (&scene.timeline, &scene.diagram.roadmap) else { return };
        let r = self.screen(scene.group_rect(g, Which::Shown));
        if !self.visible(r) {
            return;
        }
        let z = self.z();
        let st = &scene.grps[g];
        let color = self.pal.group(st.hue);
        let stroke = self.outline(crate::scene::NodeRef::Group(g), Stroke::new(1.2, color.gamma_multiply(0.6)), false);
        self.painter.rect(r, self.radius(6.0), self.pal.group_tint(st.hue), stroke, StrokeKind::Inside);
        self.triangle(pos2(r.min.x + (PAD + 5.0) * z, r.center().y), false, color);
        self.text(pos2(r.min.x + (PAD + 16.0) * z, r.center().y), Align2::LEFT_CENTER, &scene.grouping.groups[g].name, Font::Title, color);
        let members = &scene.grouping.groups[g].members;
        for (c, &x) in t.columns.iter().enumerate() {
            let n = members
                .iter()
                .filter(|&&e| match rm.tickets[e].plan {
                    Plan::In(m) => m == c,
                    _ => c == rm.milestones.len(),
                })
                .count();
            if n > 0 {
                let at = self.cam.to_screen(self.rect, pos2(x + COL_W * 0.5, 0.0));
                self.text(pos2(at.x, r.center().y), Align2::CENTER_CENTER, &if n == 1 { "1 ticket".to_owned() } else { format!("{n} tickets") }, Font::Small, self.pal.text);
            }
        }
    }

    pub fn ticket(&self, scene: &Scene, e: usize) {
        let r = self.screen(scene.entity_rect(e, Which::Shown));
        if !self.visible(r) {
            return;
        }
        let Some(rm) = &scene.diagram.roadmap else { return };
        let t = &rm.tickets[e];
        let muted = scene.analysis.muted.get(e).copied().flatten().is_some();
        let lit = self.hl.milestone.is_some_and(|m| lit(rm, e, m));
        let look = ticket_look(t.plan, muted, lit, self.hl.focus_open);
        let fade = match look {
            TicketLook::Muted => 0.45,
            TicketLook::Engraved { .. } if self.hl.focus_open => 0.62,
            _ => 1.0,
        };
        if fade < 1.0 {
            let mut faded = self.painter.clone();
            faded.multiply_opacity(fade);
            return Canvas { painter: &faded, ..*self }.ticket_box(scene, e, r, look);
        }
        self.ticket_box(scene, e, r, look);
    }

    fn ticket_box(&self, scene: &Scene, e: usize, r: Rect, look: TicketLook) {
        let z = self.z();
        let rm = scene.diagram.roadmap.as_ref().expect("a roadmap");
        let t = &rm.tickets[e];
        let ent = &scene.diagram.entities[e];
        let radius = self.radius(5.0);
        let selected = self.outline(crate::scene::NodeRef::Entity(e), Stroke::NONE, self.hl.search.contains(&e));
        match look {
            TicketLook::Engraved { lit } => {
                let fill = self.pal.ent_fill.lerp_to_gamma(self.pal.bg, 0.45);
                self.painter.rect_filled(r, radius, fill);
                // Inset: a shadow along the top edge inside the box.
                let shade = Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + 3.0 * z));
                self.painter.rect_filled(shade, radius, Color32::from_black_alpha(if self.pal.dark { 90 } else { 30 }));
                let border = if lit { Stroke::new(1.8, self.pal.accent) } else { Stroke::new(1.0, self.pal.ent_stroke) };
                self.painter.rect_stroke(r, radius, border, StrokeKind::Inside);
            }
            TicketLook::Floating { highlight } => {
                // Raised: a soft shadow below and to the right.
                let shadow = r.translate(vec2(3.0, 5.0) * z).expand(1.0 * z);
                self.painter.rect_filled(shadow, radius, Color32::from_black_alpha(if self.pal.dark { 110 } else { 40 }));
                let fill = self.pal.ent_fill.lerp_to_gamma(Color32::WHITE, if self.pal.dark { 0.06 } else { 0.0 });
                self.painter.rect_filled(r, radius, fill);
                if highlight {
                    self.painter.rect_stroke(r.expand(3.0 * z), self.radius(7.0), Stroke::new(4.0 * z, self.pal.search.gamma_multiply(0.25)), StrokeKind::Outside);
                    self.dashed_rect(r, Stroke::new(2.0, self.pal.search));
                    let badge = Rect::from_min_size(pos2(r.max.x - 34.0 * z, r.min.y - 7.0 * z), vec2(28.0, 13.0) * z);
                    self.painter.rect_filled(badge, self.radius(6.0), self.pal.search);
                    self.text(badge.center(), Align2::CENTER_CENTER, "open", Font::Options, self.pal.bg);
                } else {
                    self.dashed_rect(r, Stroke::new(1.3, self.pal.edge));
                }
            }
            TicketLook::Muted => {
                self.painter.rect_filled(r, radius, self.pal.ent_fill.lerp_to_gamma(self.pal.bg, 0.5));
                self.dashed_rect(r, Stroke::new(1.0, self.pal.edge_dim));
            }
        }
        if selected != Stroke::NONE {
            self.painter.rect_stroke(r, radius, selected, StrokeKind::Outside);
        }
        if Font::Small.size() * z < 4.0 {
            return;
        }
        // Type badge.
        let badge = Rect::from_min_size(r.min + vec2(PAD, PAD) * z, vec2(14.0, 14.0) * z);
        self.painter.rect_filled(badge, self.radius(3.0), type_color(t.ty));
        self.text(badge.center(), Align2::CENTER_CENTER, &t.ty.letter().to_string(), Font::Options, Color32::from_rgb(0x1c, 0x1d, 0x21));
        // Title, wrapped.
        let wrap = r.width() - (2.0 * PAD + TICKET_BADGE) * z;
        let title_color = if look == TicketLook::Muted { self.pal.muted } else { self.pal.text };
        let galley = self.painter.layout(ent.display_name().to_owned(), FontId::proportional(Font::Name.size() * z), title_color, wrap.max(10.0));
        let title_pos = pos2(r.min.x + (PAD + TICKET_BADGE) * z, r.min.y + PAD * z - 1.0 * z);
        let title_rect = Rect::from_min_size(title_pos, galley.size());
        self.painter.galley(title_pos, galley, title_color);
        if look == TicketLook::Muted {
            self.painter.hline(title_rect.x_range(), title_rect.center().y, Stroke::new(1.2, self.pal.muted));
        }
        // Chips line: tags left, rating marks right.
        let y = r.max.y - (PAD * 0.6 + 8.0) * z - scene.desc_block_h(e) * z;
        let mut x = r.min.x + PAD * z;
        for tag in &ent.tags {
            let Some(ti) = scene.diagram.tag_index(tag) else { continue };
            let c = self.pal.tag(ti);
            let w = self.text_width(tag, Font::Options) + 8.0 * z;
            let chip = Rect::from_center_size(pos2(x + w * 0.5, y), vec2(w, 13.0 * z));
            if self.hl.tags.contains(&ti) {
                self.painter.rect_filled(chip, self.radius(6.0), c);
                self.text(chip.center(), Align2::CENTER_CENTER, tag, Font::Options, self.pal.tag_text_on_fill());
            } else {
                self.painter.rect_stroke(chip, self.radius(6.0), Stroke::new(1.0, c), StrokeKind::Inside);
                self.text(chip.center(), Align2::CENTER_CENTER, tag, Font::Options, c);
            }
            x += w + 4.0 * z;
        }
        // Rating marks, right-aligned: letter, then ring (unknown), half (low) or full (high).
        let mut x = r.max.x - PAD * z;
        for (letter, rating) in [("D", t.debt), ("C", t.complexity), ("V", t.value)].into_iter() {
            let c = pos2(x - 4.0 * z, y);
            self.rating_dot(c, 4.0 * z, rating);
            x -= 11.0 * z;
            self.text(pos2(x, y), Align2::RIGHT_CENTER, letter, Font::Options, self.pal.muted);
            x -= self.text_width(letter, Font::Options) + 7.0 * z;
        }
        // Description, when shown.
        let desc_h = scene.desc_block_h(e);
        if desc_h > 0.0
            && let Some(text) = &ent.description
        {
            let block = Rect::from_min_max(pos2(r.min.x, r.max.y - desc_h * z), r.max);
            self.painter.hline(block.x_range(), block.min.y, Stroke::new(1.0, self.pal.ent_stroke.gamma_multiply(0.5)));
            let job = crate::richtext::job(text, Font::Small.size() * z, self.pal.muted, self.pal.text, block.width() - 2.0 * PAD * z);
            let galley = self.painter.layout_job(job);
            self.painter.with_clip_rect(block.intersect(self.painter.clip_rect())).galley(block.min + vec2(PAD, 6.0) * z, galley, self.pal.muted);
        }
    }

    /// One dependency (arrow) or conflict (dotted, no arrowhead) between two visible boxes.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn roadmap_edge(&self, scene: &Scene, ri: usize, ra: Rect, rb: Rect, edge: &VisEdge, off: Vec2, lit: bool, hits: &mut Vec<EdgeHit>, i: usize) {
        let rel = &scene.diagram.relationships[ri];
        let selected = self.hl.selected_edge == Some(ri);
        let lit = lit || selected;
        let flag = scene.analysis.flags.iter().find(|f| f.rel == ri).map(|f| f.kind);
        let dim = self.hl.selected.is_some() && !lit;
        let muted = |e: usize| scene.analysis.muted.get(e).copied().flatten().is_some();
        let tone = edge_tone(rel.kind, flag, lit);
        let base = match tone {
            EdgeTone::Flag(FlagKind::NeedsLater | FlagKind::ConflictBothPlanned) => self.pal.removed,
            EdgeTone::Flag(FlagKind::NeedsUndecided) => self.pal.changed,
            EdgeTone::Selected => self.pal.accent,
            EdgeTone::Conflict => self.conflict_color(),
            EdgeTone::Plain => self.pal.edge,
        };
        let faded = !lit && flag.is_none() && (dim || muted(rel.a) || muted(rel.b));
        let color = if faded { base.gamma_multiply(0.4) } else { base };
        // Draw from the prerequisite's box to the dependent's, whichever end of the edge it is.
        let (from, to) = if scene.visible_node(rel.a) == edge.a { (ra, rb) } else { (rb, ra) };
        let dir = (to.center() - from.center()).normalized();
        let (Some(pa), Some(pb)) = (exit_point(from, from.center() + off, dir), exit_point(to, to.center() + off, -dir)) else {
            return;
        };
        let width = match (lit, flag.is_some()) {
            _ if selected => 3.6,
            (true, true) => 3.2,
            (true, false) | (false, true) => 2.2,
            _ => 1.4,
        };
        let stroke = Stroke::new(width, color);
        match rel.kind {
            RelKind::Conflict => {
                let z = self.z().max(0.3);
                self.painter.extend(Shape::dashed_line(&[pa, pb], stroke, 2.0 * z, 4.0 * z));
            }
            _ => {
                self.line(pa, pb, stroke, true);
                self.arrowhead(pb, dir, color);
            }
        }
        if self.z() > 0.55 {
            let text = match (rel.kind, flag, rel.label.is_empty()) {
                (_, Some(FlagKind::NeedsLater), _) => Some("needs later work".to_owned()),
                (_, Some(FlagKind::NeedsUndecided), _) => Some("prerequisite undecided".to_owned()),
                (_, Some(FlagKind::ConflictBothPlanned), _) => Some("conflict: both planned".to_owned()),
                (_, None, false) => Some(rel.label.clone()),
                (RelKind::Conflict, None, true) => Some("conflicts".to_owned()),
                _ => None,
            };
            if let Some(text) = text {
                let at = pa + (pb - pa) * 0.5;
                if flag.is_some() {
                    // Drawn after the boxes, so a short edge between neighbouring columns still shows it.
                    self.late.borrow_mut().push((at, text, color));
                } else {
                    self.label(at, &text, color, lit);
                }
            }
        }
        hits.push(EdgeHit { a: pa, b: pb, edge: i });
    }

    fn rating_dot(&self, c: Pos2, radius: f32, rating: crate::roadmap::Rating) {
        use crate::roadmap::Rating;
        let color = self.pal.text;
        match rating {
            Rating::Unknown => {
                self.painter.circle_stroke(c, radius, Stroke::new(1.0, self.pal.muted));
            }
            Rating::High => {
                self.painter.circle_filled(c, radius, color);
            }
            Rating::Low => {
                self.painter.circle_stroke(c, radius, Stroke::new(1.0, color));
                // Left half filled.
                let pts: Vec<Pos2> = (0..=12)
                    .map(|k| {
                        let a = std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 12.0;
                        c + radius * vec2(a.cos(), a.sin())
                    })
                    .collect();
                self.painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            }
        };
    }

    /// Labels that must stay readable above everything (flag labels).
    /// The dependency (arrow), conflict (dashed) or ER relationship (plain) being drawn with
    /// Shift- / Alt-drag.
    pub fn rubber_line(&self) {
        let Some((from, to, kind)) = self.hl.link else { return };
        let stroke = Stroke::new(2.2, self.pal.accent);
        if kind == RelKind::Conflict {
            self.painter.extend(Shape::dashed_line(&[from, to], stroke, 4.0, 4.0));
        } else if kind == RelKind::Er {
            self.painter.line_segment([from, to], stroke);
        } else if (to - from).length() > 1.0 {
            self.painter.line_segment([from, to], stroke);
            self.arrowhead(to, (to - from).normalized(), self.pal.accent);
        }
    }

    pub fn paint_late(&self) {
        for (at, text, color) in self.late.take() {
            self.label(at, &text, color, true);
        }
    }

    fn arrowhead(&self, tip: Pos2, dir: Vec2, color: Color32) {
        let s = 8.0 * self.z().clamp(0.4, 1.5);
        let back = tip - dir * s;
        let side = dir.rot90() * s * 0.5;
        self.painter.add(Shape::convex_polygon(vec![tip, back + side, back - side], color, Stroke::NONE));
    }
}

