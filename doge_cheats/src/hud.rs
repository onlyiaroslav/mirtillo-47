//! What the cheats keep on the screen while playing: the radar, the list of what is on, where the
//! player is, and whom they are fighting.
use super::trackers::{Mark, Target};
use super::{Act, Cheat, Cheats, tr};
use crate::game::ClientGame;
use crate::game::client_side::panel::{fit, kit};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use sunrise_client::ui_theme::{Face, Ui, color};

/// The radar's corner; the list takes the other side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Left,
    Right,
}

/// How far the radar sees, in blocks, and its radius on the screen.
const SEES: f64 = 48.0;
const RADIUS: f32 = 78.0;
/// Under the touch menu's button and the pause one.
const TOP: f32 = 70.0;
const EDGE: f32 = 18.0;
/// How high the stars' buttons are, for a thumb, and how far apart.
const STAR: f32 = 46.0;
const STAR_GAP: f32 = 8.0;
const GROUND: u32 = color::hex(0x0c0c0e, 178);
/// The card of a fight stays this long after the last hit.
const FIGHT: Duration = Duration::from_secs(6);

/// Where something `dx` east and `dz` south of the player is on the radar, with what they look at
/// up: across and down, 1 at its edge, and whether it is inside.
pub fn on_radar(yaw: f32, dx: f64, dz: f64) -> ([f32; 2], bool) {
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    let across = (-dx * cos - dz * sin) / SEES;
    let ahead = (-dx * sin + dz * cos) / SEES;
    let far = across.hypot(ahead);
    let k = if far > 1.0 { 1.0 / far } else { 1.0 };
    ([(across * k) as f32, (-ahead * k) as f32], far <= 1.0)
}

impl Cheats {
    pub(super) fn draw_screen(
        &self,
        game: &ClientGame<'_>,
        ui: &mut Ui<'_>,
        drawn: &mut kit::Drawn<Act>,
    ) {
        let Some(player) = game.common.player.as_ref() else {
            return;
        };
        let at = [player.position.x, player.position.y, player.position.z];
        let side = self.kept.as_ref().map(|k| k.side).unwrap_or_default();
        let left = side == Side::Left;
        let mut y = TOP;
        if self.draw_stars(ui, drawn, left) {
            y += STAR + 12.0;
        }
        let x = if left {
            EDGE
        } else {
            ui.w - EDGE - 2.0 * RADIUS
        };
        if self.runs(Cheat::Radar) {
            let marks = self.marks(game, 1.0, at);
            self.draw_radar(ui, [x + RADIUS, y + RADIUS], game.common.yaw, at, &marks);
            y += 2.0 * RADIUS + 12.0;
        }
        if self.runs(Cheat::Info) {
            let [px, py, pz] = at.map(|v| v.floor() as i64);
            let speed = player.velocity.x.hypot(player.velocity.z) * 20.0;
            let mut lines = vec![format!("{px} {py} {pz}")];
            // The same place on the other side of a portal.
            match game.common.dim {
                sunrise_gameplay_common::game::Dim::Overworld => {
                    let there = format!("{} {}", px.div_euclid(8), pz.div_euclid(8));
                    lines.push(tr("info.nether").replace("%s", &there));
                }
                sunrise_gameplay_common::game::Dim::Nether => {
                    lines.push(tr("info.over").replace("%s", &format!("{} {}", px * 8, pz * 8)));
                }
                _ => {}
            }
            lines.push(tr("info.speed").replace("%s", &format!("{speed:.1}")));
            let w = (lines.iter())
                .map(|l| ui.measure(Face::Semibold, 15.0, l))
                .fold(0.0, f32::max)
                + 20.0;
            let h = lines.len() as f32 * 22.0 + 12.0;
            let x = if left { EDGE } else { ui.w - EDGE - w };
            ui.rounded(x, y, w, h, 6.0, GROUND);
            for (i, line) in lines.iter().enumerate() {
                let ink = if i == 0 { kit::INK } else { kit::SOFT };
                ui.text(
                    Face::Semibold,
                    15.0,
                    x + 10.0,
                    y + 6.0 + i as f32 * 22.0,
                    ink,
                    line,
                );
            }
        }
        if self.runs(Cheat::List) {
            self.draw_list(ui, !left);
        }
        if self.runs(Cheat::TargetCard) {
            self.draw_fight(game, ui);
        }
    }

    /// A button for each cheat with a star, side by side; false without any.
    fn draw_stars(&self, ui: &mut Ui<'_>, drawn: &mut kit::Drawn<Act>, left: bool) -> bool {
        let Some(kept) = self.kept.as_ref().filter(|k| !k.stars.is_empty()) else {
            return false;
        };
        let names: Vec<(Cheat, String)> = kept.stars.iter().map(|c| (*c, tr(c.key()))).collect();
        let wide: Vec<f32> = (names.iter())
            .map(|(_, name)| ui.measure(Face::Semibold, 15.0, name) + 28.0)
            .collect();
        for ((cheat, name), rect) in names.iter().zip(stars(&wide, ui.w, left)) {
            let on = kept.on.contains(cheat);
            let [x, y, w, h] = rect;
            let (ground, ink) = if on {
                (kit::GOLD, kit::ON_GOLD)
            } else {
                (GROUND, kit::INK)
            };
            ui.rounded(x, y, w, h, 8.0, ground);
            if !on {
                ui.border(x, y, w, h, 8.0, kit::RULE);
            }
            let name = fit(ui, Face::Semibold, 15.0, name, w - 12.0);
            ui.text_centered(Face::Semibold, 15.0, x + w / 2.0, y + 12.0, ink, &name);
            drawn.push((rect, Act::Toggle(*cheat)));
        }
        true
    }

    fn draw_radar(
        &self,
        ui: &mut Ui<'_>,
        [cx, cy]: [f32; 2],
        yaw: f32,
        at: [f64; 3],
        marks: &[Mark],
    ) {
        let r = RADIUS;
        ui.rounded(cx - r, cy - r, 2.0 * r, 2.0 * r, r, GROUND);
        ui.border(cx - r, cy - r, 2.0 * r, 2.0 * r, r, kit::RULE);
        let half = r / 2.0;
        ui.border(cx - half, cy - half, r, r, half, kit::RULE);
        // North goes round the edge.
        let ([nx, ny], _) = on_radar(yaw, 0.0, -10.0 * SEES);
        let (tx, ty) = (cx + nx * (r - 12.0), cy + ny * (r - 12.0) - 10.0);
        ui.text_centered(Face::Semibold, 14.0, tx, ty, kit::GOLD, "N");
        let Some(trackers) = self.kept.as_ref().map(|k| &k.trackers) else {
            return;
        };
        // The nearest last, over the others.
        for mark in marks.iter().rev() {
            if !trackers.of(mark.target).radar {
                continue;
            }
            let m = mark.middle();
            let ([dx, dy], inside) = on_radar(yaw, m[0] - at[0], m[2] - at[2]);
            // Only a player or the place of a death is worth its direction from beyond the edge.
            if !inside && !matches!(mark.target, Target::Players | Target::Death) {
                continue;
            }
            let (x, y) = (cx + dx * (r - 6.0), cy + dy * (r - 6.0));
            let size = if inside { 7.0 } else { 5.0 };
            let ink = color::with_alpha(gui(mark.colour), if inside { 1.0 } else { 0.7 });
            ui.rounded(x - size / 2.0, y - size / 2.0, size, size, size / 2.0, ink);
            // Above or below the player: a tick on that side.
            let rise = m[1] - at[1];
            if inside && rise.abs() > 5.0 {
                let to = if rise > 0.0 { -8.0 } else { 8.0 };
                ui.stroke([x, y], [x, y + to], 2.0, ink);
            }
        }
        // The player, looking up.
        ui.stroke([cx, cy - 7.0], [cx - 5.0, cy + 5.0], 2.5, kit::INK);
        ui.stroke([cx, cy - 7.0], [cx + 5.0, cy + 5.0], 2.5, kit::INK);
    }

    /// What is on, the longest name first, against the edge.
    fn draw_list(&self, ui: &mut Ui<'_>, right: bool) {
        let Some(kept) = self.kept.as_ref() else {
            return;
        };
        let mut names: Vec<(String, f32)> = (kept.on.iter())
            .filter(|c| !c.on_screen())
            .map(|c| tr(c.key()))
            .chain(
                (Target::ALL.into_iter())
                    .filter(|t| kept.trackers.of(*t).on())
                    .map(|t| tr(t.key())),
            )
            .map(|name| {
                let w = ui.measure(Face::Semibold, 15.0, &name);
                (name, w)
            })
            .collect();
        names.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut y = TOP;
        for (name, w) in names {
            let x = if right { ui.w - w - 18.0 } else { 0.0 };
            ui.fill(x, y, w + 18.0, 23.0, GROUND);
            let edge = if right { ui.w - 3.0 } else { 0.0 };
            ui.fill(edge, y, 3.0, 23.0, kit::GOLD);
            ui.text(Face::Semibold, 15.0, x + 8.0, y + 0.5, kit::INK, &name);
            y += 23.0;
        }
    }

    /// Whom the player hit last: their name, health and distance, at the top.
    fn draw_fight(&self, game: &ClientGame<'_>, ui: &mut Ui<'_>) {
        let Some((id, _)) = self.fight.filter(|(_, since)| since.elapsed() < FIGHT) else {
            return;
        };
        let foe = (game.common.entities.mobs.iter()).find(|m| m.core.id as i32 == id && !m.removed);
        let (Some(foe), Some(eye)) = (foe, game.common.eye_position()) else {
            return;
        };
        let p = foe.core.position;
        let away = (p.x - eye[0]).hypot(p.z - eye[2]).hypot(p.y - eye[1]);
        let name = (game.players_near().into_iter())
            .find(|(near, _)| *near == foe.core.id)
            .map_or_else(
                || {
                    let kind = foe.kind.id.rsplit(':').next().unwrap_or_default();
                    kind.replace('_', " ")
                },
                |(_, name)| name,
            );
        let most = foe.attrs.max_health.max(1.0);
        fight(ui, &name, [foe.health, most], away);
    }
}

/// Where the buttons stand, as wide as they ask: a row from the edge at their side that leaves the
/// middle of the screen free, all narrower when they would not fit.
fn stars(wide: &[f32], screen: f32, left: bool) -> Vec<[f32; 4]> {
    let gaps = STAR_GAP * wide.len().saturating_sub(1) as f32;
    let room = screen * 0.42 - EDGE - gaps;
    let all: f32 = wide.iter().sum();
    let k = (room / all.max(1.0)).min(1.0);
    let whole = all * k + gaps;
    let mut x = if left { EDGE } else { screen - EDGE - whole };
    (wide.iter())
        .map(|w| {
            let at = [x, TOP, w * k, STAR];
            x += w * k + STAR_GAP;
            at
        })
        .collect()
}

/// The card of a fight.
pub fn fight(ui: &mut Ui<'_>, name: &str, [health, most]: [f32; 2], away: f64) {
    let (w, h) = (300.0, 66.0);
    let (x, y) = ((ui.w - w) / 2.0, TOP);
    ui.rounded(x, y, w, h, 8.0, GROUND);
    let far = format!("{away:.1} m");
    let fw = ui.measure(Face::Semibold, 15.0, &far);
    let name = fit(ui, Face::Semibold, 17.0, name, w - fw - 44.0);
    ui.text(Face::Semibold, 17.0, x + 14.0, y + 7.0, kit::INK, &name);
    ui.text(
        Face::Semibold,
        15.0,
        x + w - 14.0 - fw,
        y + 8.5,
        kit::SOFT,
        &far,
    );
    let part = (health / most).clamp(0.0, 1.0);
    let hearts = format!("{:.1}", health / 2.0);
    let hw = ui.measure(Face::Semibold, 15.0, &hearts);
    let bar = w - 38.0 - hw;
    ui.rounded(x + 14.0, y + 43.0, bar, 8.0, 4.0, kit::RULE);
    let ink = if part > 0.6 {
        kit::GREEN
    } else if part > 0.3 {
        kit::GOLD
    } else {
        kit::RED
    };
    if part > 0.0 {
        ui.rounded(x + 14.0, y + 43.0, (bar * part).max(8.0), 8.0, 4.0, ink);
    }
    ui.text(
        Face::Semibold,
        15.0,
        x + w - 14.0 - hw,
        y + 35.5,
        ink,
        &hearts,
    );
}

/// A world colour (ARGB) in the overlays' encoding.
pub fn gui(argb: u32) -> u32 {
    color::hex(argb & 0x00ff_ffff, 255)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stars_buttons_stay_at_their_side_and_apart() {
        for (left, wide) in [(true, vec![70.0; 3]), (false, vec![180.0; 5])] {
            let places = stars(&wide, 1300.0, left);
            assert_eq!(places.len(), wide.len());
            for p in places.windows(2) {
                assert!(p[0][0] + p[0][2] < p[1][0]);
            }
            let (first, last) = (places[0], places[places.len() - 1]);
            if left {
                assert!(first[0] == EDGE && last[0] + last[2] <= 1300.0 * 0.42);
            } else {
                assert!(first[0] >= 1300.0 * 0.58 - 1e-3);
                assert!((last[0] + last[2] - (1300.0 - EDGE)).abs() < 1e-3);
            }
        }
        assert!(stars(&[], 1300.0, true).is_empty());
    }

    #[test]
    fn what_is_ahead_is_up_and_what_is_far_is_on_the_edge() {
        // Looking south (yaw 0), south is up and west is at the right.
        let ([x, y], inside) = on_radar(0.0, 0.0, 24.0);
        assert!(inside && x.abs() < 1e-6 && (y + 0.5).abs() < 1e-6);
        assert!(on_radar(0.0, -24.0, 0.0).0[0] > 0.49);
        // Looking west (yaw 90), west is up.
        assert!(on_radar(90.0, -24.0, 0.0).0[1] < -0.49);
        let ([x, y], inside) = on_radar(0.0, 300.0, 400.0);
        assert!(!inside && (x.hypot(y) - 1.0).abs() < 1e-5);
    }
}
