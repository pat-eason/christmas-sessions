//! Session details, shown beside the light the pointer is over.

use super::{dot, theme};
use crate::{core::{Core, Where}, sessions::{Session, State, TaskKind, launch, now_ms}};
use egui::{Color32, Context, Id, Order, RichText, Stroke, Ui, pos2, vec2};

const WIDTH: f32 = 330.0;

pub fn show(ctx: &Context, core: &mut Core) {
    let Some((index, at, pinned)) = core.popup_anchor(ctx) else { return };
    let Some(s) = core.sessions.get(index).cloned() else { return };
    let light = theme::swatch(core.settings.colors.color(&s.project).into());
    let screen = ctx.content_rect();
    // Flip sides near the edge, and stay clear of the dock.
    let side = if at.x + WIDTH + 60.0 > screen.right() { -(WIDTH + 24.0) } else { 24.0 };
    let id = Id::unique("session popup");
    let tall = ctx.memory(|m| m.area_rect(id)).map_or(240.0, |r| r.height());
    let y = (at.y - 50.0).min(screen.bottom() - 80.0 - tall).max(screen.top() + 14.0);
    if pinned {
        ctx.layer_painter(egui::LayerId::background()).circle_stroke(at, 15.0, Stroke::new(1.6, light));
    }
    egui::Area::new(id).fixed_pos(pos2(at.x + side, y)).order(Order::Tooltip).interactable(pinned).show(ctx, |ui| {
        theme::glass().show(ui, |ui| {
            ui.set_width(WIDTH - 32.0);
            body(ui, &s, light);
            if pinned {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    if let Some(label) = launch::orca_action(&s)
                        && theme::button(ui, label).clicked()
                    {
                        core.open_session(s.clone(), Where::Orca);
                    }
                    if let Some((label, why)) = launch::claude_action(&s)
                        && theme::button(ui, label).on_hover_text(why).clicked()
                    {
                        core.open_session(s.clone(), Where::Claude);
                    }
                    let (label, why) = launch::terminal_action(&s);
                    let b = theme::button(ui, label);
                    let b = match why { Some(w) => b.on_hover_text(w), None => b };
                    if b.clicked() {
                        core.open_session(s.clone(), Where::Terminal);
                    }
                    if theme::button(ui, "Close").clicked() {
                        core.pinned = None;
                    }
                });
            }
        });
    });
}

fn body(ui: &mut Ui, s: &Session, light: Color32) {
    ui.spacing_mut().item_spacing.y = 5.0;
    ui.horizontal(|ui| {
        dot(ui, light, 5.0);
        ui.label(RichText::new(&s.project).color(light));
        if let Some(b) = &s.branch {
            ui.add(egui::Label::new(RichText::new(b).color(theme::pal().dim).size(12.0)).truncate());
        }
    });
    ui.add(egui::Label::new(RichText::new(&s.title).font(egui::FontId::new(18.0, theme::heading()))).wrap());
    let ago = span(now_ms().saturating_sub(s.state_since));
    ui.horizontal(|ui| {
        ui.label(RichText::new(s.state.label()).color(theme::readable(state_color(s.state))).strong());
        ui.label(RichText::new(if s.state == State::Ended { format!("{ago} ago") } else { format!("for {ago}") }).color(theme::pal().dim));
    });
    if let Some(q) = &s.waiting_for {
        ui.add_space(2.0);
        egui::Frame::new().fill(state_color(State::Waiting).gamma_multiply(0.16)).corner_radius(8).inner_margin(8).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(q.as_str()).wrap());
        });
    }
    if let Some(p) = &s.last_prompt {
        field(ui, "You asked", p);
    }
    if let Some(a) = &s.last_action {
        field(ui, if s.state == State::Running { "Doing" } else { "Last did" }, a);
    }
    for t in s.background.iter().take(4) {
        let kind = match t.kind {
            TaskKind::Shell => "In background",
            TaskKind::Agent => "Agent",
            TaskKind::Monitor => "Watching",
        };
        field(ui, kind, &t.description);
    }
    if s.background.len() > 4 {
        theme::caption(ui, format!("and {} more", s.background.len() - 4));
    }
    ui.add_space(3.0);
    let mut facts = vec![];
    if let Some(m) = &s.model {
        facts.push(model_name(m));
    }
    facts.push(format!("{} {}", s.turns, if s.turns == 1 { "turn" } else { "turns" }));
    if s.context_tokens > 0 {
        facts.push(format!("{} context", thousands(s.context_tokens)));
    }
    if s.output_tokens > 0 {
        facts.push(format!("{} written", thousands(s.output_tokens)));
    }
    if s.entrypoint == "claude-desktop" {
        facts.push("desktop app".into());
    }
    facts.push(format!("opened {} ago", span(now_ms().saturating_sub(s.started_at))));
    ui.add(egui::Label::new(RichText::new(facts.join("  ·  ")).size(11.5).color(theme::pal().dim)).wrap());
    if let Some(url) = &s.pr_url {
        ui.hyperlink_to(RichText::new(url.trim_start_matches("https://github.com/")).size(11.5), url);
    }
}

fn field(ui: &mut Ui, name: &str, text: &str) {
    ui.add_space(1.0);
    theme::caption(ui, name);
    ui.spacing_mut().item_spacing = vec2(8.0, 3.0);
    ui.add(egui::Label::new(RichText::new(text).size(12.5)).wrap());
}

pub fn state_color(s: State) -> Color32 {
    match s {
        State::Waiting => Color32::from_rgb(255, 190, 84),
        State::Running => Color32::from_rgb(126, 214, 140),
        State::Monitoring => Color32::from_rgb(124, 186, 240),
        State::Background => Color32::from_rgb(190, 160, 240),
        State::Error => Color32::from_rgb(240, 110, 92),
        State::Done => Color32::from_rgb(230, 214, 190),
        State::Ended => Color32::from_rgb(140, 126, 112),
    }
}

/// `claude-opus-5-5` becomes `Opus 5.5`.
fn model_name(id: &str) -> String {
    let parts: Vec<&str> = id.trim_start_matches("claude-").split('-').collect();
    let (words, numbers): (Vec<&str>, Vec<&str>) = parts.into_iter().partition(|p| !p.starts_with(|c: char| c.is_ascii_digit()));
    let name: Vec<String> = words
        .iter()
        .map(|w| w.chars().next().map(|c| c.to_uppercase().collect::<String>() + &w[c.len_utf8()..]).unwrap_or_default())
        .collect();
    // Dated ids end in an eight-digit stamp that means nothing here.
    let version: Vec<&str> = numbers.into_iter().filter(|n| n.len() < 4).collect();
    format!("{} {}", name.join(" "), version.join(".")).trim().to_owned()
}

fn thousands(n: u64) -> String {
    if n >= 1_000_000 { format!("{:.1}M", n as f64 / 1e6) } else if n >= 1000 { format!("{}k", n / 1000) } else { n.to_string() }
}

pub fn span(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0..=59 => format!("{s}s"),
        60..=3599 => format!("{}m", s / 60),
        3600..=86_399 => format!("{}h {}m", s / 3600, s % 3600 / 60),
        _ => format!("{}d {}h", s / 86_400, s % 86_400 / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_ids_read_like_names() {
        assert_eq!(model_name("claude-opus-5-5"), "Opus 5.5");
        assert_eq!(model_name("claude-haiku-4-5-20251001"), "Haiku 4.5");
        assert_eq!(model_name("mystery"), "Mystery");
    }

    #[test]
    fn durations_stay_short() {
        assert_eq!(span(59_000), "59s");
        assert_eq!(span(3_700_000), "1h 1m");
        assert_eq!(span(90_000_000), "1d 1h");
    }
}
