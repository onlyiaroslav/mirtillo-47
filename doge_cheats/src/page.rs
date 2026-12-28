//! The cheats' page over the pause menu: the shelves at the left, and at the right what the shelf
//! switches. The trackers have a table of their own, and a preview that shows what is chosen the
//! way the world will.
use super::hud::{Side, gui};
use super::trackers::{From, INKS, RANGES, Shape, Target, Tracker, Trackers, strokes};
use super::{Act, Cheat, Cheats, Kept, LEVELS, Part, Place, Shelf, art, tr};
use crate::game::client_side::panel::{kit, lines};
use sunrise_client::ui_theme::{Face, Ui, color};

type Drawn = kit::Drawn<Act>;

const TRACK_ROW: f32 = 55.0;
/// The table's columns for a box, a line and a dot, and its colour.
const TICK: f32 = 84.0;

impl Cheats {
    pub(super) fn draw_page(
        &self,
        ui: &mut Ui<'_>,
        drawn: &mut Drawn,
        place: Place,
        server: Option<&str>,
    ) -> [f32; 4] {
        let whole = [0.0, 0.0, ui.w, ui.h];
        self.motion.frame();
        let default = Kept::default();
        let kept = self.kept.as_ref().unwrap_or(&default);
        let asks = place == Place::Server;
        let entries = if asks {
            Vec::new()
        } else {
            Shelf::ALL
                .map(|shelf| kit::Entry {
                    name: tr(shelf.key()),
                    count: match shelf {
                        Shelf::Quick => 0,
                        Shelf::Track => kept.trackers.how_many_on(),
                        _ => kept.on.iter().filter(|c| c.shelf() == shelf).count(),
                    },
                    lit: shelf == self.shelf,
                    act: Act::Shelf(shelf),
                })
                .into()
        };
        let mut foot = Vec::new();
        if place == Place::Allowed {
            foot.push((tr("forbid"), Act::Forbid));
        }
        if !asks {
            foot.push((tr("all_off"), Act::AllOff));
        }
        let here = match (place, server) {
            (Place::Single, _) | (_, None) => tr("place.single"),
            (_, Some(server)) => server.to_owned(),
        };
        let at = kit::rail(ui, drawn, &tr("title"), (&here, !asks), entries, foot);
        if asks {
            ask(ui, drawn, at, &here);
            return whole;
        }
        let about = tr(&format!("{}.about", self.shelf.key()));
        let y = kit::title(ui, drawn, at, &tr(self.shelf.key()), &about, Act::Close);
        let [x, _, w, _] = at;
        if self.shelf == Shelf::Track {
            self.draw_trackers(ui, drawn, [x, y, w], &kept.trackers);
        } else {
            self.draw_cards(ui, drawn, [x, y, w], kept);
        }
        whole
    }

    /// The shelf's cheats, a card each.
    fn draw_cards(&self, ui: &mut Ui<'_>, drawn: &mut Drawn, at: [f32; 3], kept: &Kept) {
        let cheats: Vec<Cheat> = if self.shelf == Shelf::Quick {
            // The stars first, then whatever else is on.
            let others = Cheat::ALL.into_iter().filter(|c| kept.on.contains(c));
            let others = others.filter(|c| !kept.stars.contains(c));
            (kept.stars.iter().copied()).chain(others).collect()
        } else {
            (Cheat::ALL.into_iter())
                .filter(|c| c.shelf() == self.shelf)
                .collect()
        };
        if cheats.is_empty() {
            let [x, mut y, w] = at;
            for line in lines(ui, 18.0, &tr("quick.none"), w.min(760.0)) {
                ui.text(Face::Regular, 18.0, x, y, kit::SOFT, &line);
                y += 28.0;
            }
            return;
        }
        let choices: Vec<_> = cheats.iter().map(|c| choices(*c, kept)).collect();
        let tall: Vec<bool> = choices.iter().map(|c| !c.is_empty()).collect();
        let (places, _) = kit::grid(at, &tall);
        for ((cheat, choices), rect) in cheats.into_iter().zip(choices).zip(places) {
            // The stars always fit: only the others that are on may be too many for the page.
            if rect[1] + rect[3] > ui.h {
                break;
            }
            let on = f32::from(u8::from(kept.on.contains(&cheat)));
            let (name, about) = (tr(cheat.key()), tr(&format!("{}.about", cheat.key())));
            let card = kit::Card {
                name: &name,
                about: &about,
                act: Act::Toggle(cheat),
                knob: self.motion.to(cheat.key(), on),
                star: Some((Act::Star(cheat), kept.stars.contains(&cheat))),
                choices,
            };
            kit::card(ui, drawn, rect, card);
        }
    }

    fn draw_trackers(
        &self,
        ui: &mut Ui<'_>,
        drawn: &mut Drawn,
        [x, y, w]: [f32; 3],
        trackers: &Trackers,
    ) {
        let table = (w - 330.0).min(760.0);
        let first = x + table - 4.0 * TICK;
        for (i, key) in ["col.box", "col.line", "col.radar", "col.ink"]
            .iter()
            .enumerate()
        {
            let cx = first + (i as f32 + 0.5) * TICK;
            ui.text_centered(Face::Semibold, 14.0, cx, y, kit::SOFT, &tr(key));
        }
        let mut ry = y + 24.0;
        let top = ry;
        for target in Target::ALL {
            let how = trackers.of(target);
            let looked = target == self.looked;
            if looked {
                ui.fill(x - 12.0, ry, table + 12.0, TRACK_ROW - 1.0, kit::RAIL);
            }
            drawn.push(([x - 12.0, ry, table + 12.0, TRACK_ROW], Act::Look(target)));
            let pic = [x, ry + (TRACK_ROW - 28.0) / 2.0, 28.0];
            kit::pixels(ui, pic, art::target(target), art::ink);
            let ink = if how.on() { kit::INK } else { kit::SOFT };
            let ty = ry + (TRACK_ROW - 25.0) / 2.0;
            let near = self.near.get()[target as usize];
            let mut name = tr(target.key());
            if how.on() && near > 0 {
                name = format!("{name} ({near})");
            }
            ui.text(Face::Semibold, 17.0, x + 44.0, ty, ink, &name);
            for (i, part) in Part::ALL.into_iter().enumerate() {
                let cx = first + (i as f32 + 0.5) * TICK;
                tick(ui, [cx, ry + TRACK_ROW / 2.0], part.of(how));
                let rect = [cx - TICK / 2.0, ry, TICK, TRACK_ROW];
                drawn.push((rect, Act::Track(target, part)));
            }
            let cx = first + 3.5 * TICK;
            let (sx, sy) = (cx - 15.0, ry + TRACK_ROW / 2.0 - 15.0);
            if usize::from(how.ink) < INKS.len() {
                ui.rounded(sx, sy, 30.0, 30.0, 6.0, gui(how.colour(None)));
            } else {
                // An ore's own: the colours it finds.
                for (i, ink) in super::ORE_INKS.iter().take(4).enumerate() {
                    let (cx, cy) = ((i % 2) as f32 * 15.0, (i / 2) as f32 * 15.0);
                    ui.fill(sx + cx, sy + cy, 15.0, 15.0, gui(*ink));
                }
            }
            drawn.push(([cx - TICK / 2.0, ry, TICK, TRACK_ROW], Act::Ink(target)));
            ry += TRACK_ROW;
            ui.fill(x, ry - 1.0, table, 1.0, kit::RULE);
        }
        let left = x + table + 26.0;
        let view = [left, top, x + w - left, ry - top];
        self.draw_preview(ui, view, trackers);
        // How all of them look.
        let half = (w - 28.0) / 2.0;
        let label = 128.0;
        let rows: [(&str, Vec<(String, Act, bool)>); 4] = [
            (
                "set.shape",
                Shape::ALL
                    .map(|s| (tr(s.key()), Act::Shape(s), s == trackers.shape))
                    .into(),
            ),
            (
                "set.from",
                From::ALL
                    .map(|f| (tr(f.key()), Act::From(f), f == trackers.from))
                    .into(),
            ),
            (
                "set.range",
                RANGES
                    .map(|r| {
                        let name = if r == u16::MAX {
                            tr("range.all")
                        } else {
                            r.to_string()
                        };
                        (name, Act::Range(r), r == trackers.range)
                    })
                    .into(),
            ),
            (
                "set.labels",
                [true, false]
                    .map(|on| {
                        let name = tr(if on { "labels.on" } else { "labels.off" });
                        (name, Act::Labels(on), on == trackers.labels)
                    })
                    .into(),
            ),
        ];
        for (i, (key, choices)) in rows.into_iter().enumerate() {
            let sx = x + (i % 2) as f32 * (half + 28.0);
            let sy = ry + 16.0 + (i / 2) as f32 * 52.0;
            ui.text(Face::Semibold, 15.0, sx, sy + 11.0, kit::SOFT, &tr(key));
            kit::segments(ui, drawn, [sx + label, sy, half - label, 44.0], choices);
        }
    }

    /// The kind looked at, as the world will show it: what walks sways a little.
    fn draw_preview(&self, ui: &mut Ui<'_>, [x, y, w, h]: [f32; 4], trackers: &Trackers) {
        let target = self.looked;
        let how = trackers.of(target);
        ui.rounded(x, y, w, h, 8.0, kit::RAIL);
        ui.border(x, y, w, h, 8.0, kit::RULE);
        let ink = gui(how.colour(Some(super::ORE_INKS[0])));
        let sway = self.born.elapsed().as_secs_f32();
        let walks = matches!(target, Target::Players | Target::Hostile | Target::Peaceful);
        // Beside the middle, where the lines may start.
        let step = if walks {
            (sway * 0.9).sin() * 0.06
        } else {
            0.0
        };
        let cx = x + w * (0.66 + step);
        let floor = y + h * 0.80;
        ui.fill(x + 1.0, floor, w - 2.0, 1.0, kit::RULE);
        // The body: how wide and how tall, in the picture's own dots.
        let dot = (w / 44.0).min(h / 52.0);
        let (bw, bh) = body(ui, target, [cx, floor], dot);
        let from = match trackers.from {
            From::Middle => [x + w / 2.0, y + h * 0.46],
            From::Bottom => [x + w / 2.0, y + h - 3.0],
            From::Top => [x + w / 2.0, y + 3.0],
        };
        if how.line {
            ui.stroke(from, [cx, floor - bh / 2.0], 2.4, ink);
        }
        if how.boxed {
            shape(ui, trackers.shape, target, [cx, floor], [bw, bh], ink);
        }
        if how.boxed && trackers.labels {
            let name = match target {
                Target::Players => "Doge 12m",
                Target::Death => "12m",
                _ => "8m",
            };
            letters(ui, [cx, floor - bh - 26.0], name, 2.1, ink);
            if walks {
                let (bx, by) = (cx - 34.0, floor - bh - 18.0);
                ui.fill(bx, by, 68.0, 5.0, kit::RAIL);
                ui.fill(bx, by, 48.0, 5.0, kit::GREEN);
            }
        }
        if !how.on() {
            let text = tr("preview.off");
            ui.text_centered(
                Face::Regular,
                15.0,
                x + w / 2.0,
                y + h - 34.0,
                kit::SOFT,
                &text,
            );
        }
    }
}

/// What a cheat lets the player choose besides on and off.
fn choices(cheat: Cheat, kept: &Kept) -> Vec<(String, Act, bool)> {
    match cheat {
        Cheat::Fly | Cheat::Speed => {
            let now = if cheat == Cheat::Fly {
                kept.fly
            } else {
                kept.speed
            };
            (1..=LEVELS)
                .map(|l| (l.to_string(), Act::Level(cheat, l), l == now))
                .collect()
        }
        Cheat::Radar => [(Side::Left, "side.left"), (Side::Right, "side.right")]
            .map(|(side, key)| (tr(key), Act::Side(side), side == kept.side))
            .into(),
        _ => Vec::new(),
    }
}

/// Nothing to switch before the player has said the server allows it.
fn ask(ui: &mut Ui<'_>, drawn: &mut Drawn, at: [f32; 4], server: &str) {
    let mut y = kit::title(ui, drawn, at, &tr("ask"), server, Act::Close) + 6.0;
    let [x, _, w, _] = at;
    let w = w.min(760.0);
    for line in lines(ui, 18.0, &tr("warn"), w) {
        ui.text(Face::Regular, 18.0, x, y, kit::INK, &line);
        y += 28.0;
    }
    y += 22.0;
    let half = (w - 14.0) / 2.0;
    kit::plate(ui, drawn, [x, y, half, 56.0], &tr("no"), Act::Close, true);
    let yes = [x + half + 14.0, y, half, 56.0];
    kit::plate(ui, drawn, yes, &tr("allow"), Act::Allow, false);
}

/// A tick box around `c`.
fn tick(ui: &mut Ui<'_>, [cx, cy]: [f32; 2], on: bool) {
    let (x, y) = (cx - 15.0, cy - 15.0);
    if !on {
        ui.border(x, y, 30.0, 30.0, 6.0, kit::SOFT);
        return;
    }
    ui.rounded(x, y, 30.0, 30.0, 6.0, kit::GOLD);
    ui.stroke([x + 7.5, y + 15.5], [x + 13.0, y + 21.0], 3.2, kit::ON_GOLD);
    ui.stroke([x + 12.0, y + 21.0], [x + 23.0, y + 9.5], 3.2, kit::ON_GOLD);
}

/// The kind's body standing at `[cx, floor]`; how wide and tall it is.
fn body(ui: &mut Ui<'_>, target: Target, [cx, floor]: [f32; 2], dot: f32) -> (f32, f32) {
    let mut part = |x: f32, y: f32, w: f32, h: f32, rgb: u32| {
        let ink = color::hex(rgb, 255);
        ui.fill(cx + x * dot, floor - y * dot, w * dot, h * dot, ink);
    };
    // `y` is a part's top, from the floor.
    let (wide, tall, head) = match target {
        Target::Players => {
            part(-4.0, 12.0, 4.0, 12.0, 0x3a3f8f);
            part(0.0, 12.0, 4.0, 12.0, 0x33387f);
            part(-4.0, 24.0, 8.0, 12.0, 0x1fa3a0);
            part(-8.0, 24.0, 4.0, 12.0, 0xc58c69);
            part(4.0, 24.0, 4.0, 12.0, 0xb87f5e);
            (16.0, 32.0, Some(32.0))
        }
        Target::Hostile => {
            part(-5.0, 6.0, 4.0, 6.0, 0x4c8d3a);
            part(1.0, 6.0, 4.0, 6.0, 0x447f34);
            part(-4.0, 18.0, 8.0, 12.0, 0x5aa646);
            (10.0, 26.0, Some(26.0))
        }
        Target::Peaceful => {
            part(-5.0, 6.0, 3.0, 6.0, 0xd98d8a);
            part(2.0, 6.0, 3.0, 6.0, 0xcf8380);
            part(-5.0, 14.0, 10.0, 8.0, 0xe59794);
            (12.0, 17.0, Some(17.0))
        }
        _ => (16.0, 16.0, None),
    };
    let picture = art::target(target);
    let place = match head {
        Some(top) => [cx - 4.0 * dot, floor - top * dot, 8.0 * dot],
        None => [cx - 8.0 * dot, floor - 16.0 * dot, 16.0 * dot],
    };
    kit::pixels(ui, place, picture, art::ink);
    (wide * dot, tall * dot)
}

/// The box, its corners or the rings round a body, seen a little from above and from the side.
fn shape(
    ui: &mut Ui<'_>,
    shape: Shape,
    target: Target,
    [cx, floor]: [f32; 2],
    [w, h]: [f32; 2],
    ink: u32,
) {
    let deep = [w * 0.22, -w * 0.16];
    let half = w / 2.0 + 4.0;
    let tall = h + 6.0;
    let walks = matches!(target, Target::Players | Target::Hostile | Target::Peaceful);
    if shape == Shape::Ring && walks {
        for (y, width) in [(floor, 3.4), (floor - tall, 1.8)] {
            let point = |i: usize| {
                let turn = i as f32 / 28.0 * std::f32::consts::TAU;
                [cx + turn.cos() * half * 1.15, y + turn.sin() * half * 0.34]
            };
            (0..28).for_each(|i| ui.stroke(point(i), point(i + 1), width, ink));
        }
        return;
    }
    let point = |corner: usize| {
        let side = |i: usize| corner >> i & 1 == 1;
        let mut p = [
            cx + if side(0) { half } else { -half } - deep[0] / 2.0,
            floor + 3.0 - if side(1) { tall } else { 0.0 } - deep[1] / 2.0,
        ];
        if side(2) {
            p[0] += deep[0];
            p[1] += deep[1];
        }
        p
    };
    for corner in 0..8 {
        for i in 0..3 {
            let other = corner ^ 1 << i;
            let (a, b) = (point(corner), point(other));
            if shape == Shape::Box {
                if corner < other {
                    ui.stroke(a, b, 2.4, ink);
                }
            } else {
                let to = [a[0] + (b[0] - a[0]) * 0.25, a[1] + (b[1] - a[1]) * 0.25];
                ui.stroke(a, to, 3.0, ink);
            }
        }
    }
}

/// `text` in the letters the world has, its middle over `[cx, foot]`.
fn letters(ui: &mut Ui<'_>, [cx, foot]: [f32; 2], text: &str, unit: f32, ink: u32) {
    let wide = text.chars().count() as f32 * 6.0 - 2.0;
    for (i, letter) in text.chars().enumerate() {
        let pen = i as f32 * 6.0 - wide / 2.0;
        for [x0, y0, x1, y1] in strokes(letter) {
            let at = |x: f64, y: f64| [cx + (pen + x as f32) * unit, foot - y as f32 * unit];
            ui.stroke(at(x0, y0), at(x1, y1), 1.9, ink);
        }
    }
}

impl Part {
    pub const ALL: [Self; 3] = [Self::Box, Self::Line, Self::Dot];

    fn of(self, how: Tracker) -> bool {
        match self {
            Self::Box => how.boxed,
            Self::Line => how.line,
            Self::Dot => how.radar,
        }
    }

    pub fn flip(self, how: &mut Tracker) {
        let flag = match self {
            Self::Box => &mut how.boxed,
            Self::Line => &mut how.line,
            Self::Dot => &mut how.radar,
        };
        *flag ^= true;
    }
}
