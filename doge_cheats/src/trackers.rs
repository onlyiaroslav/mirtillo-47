//! What is tracked: players, mobs, containers, ores, things on the ground and where the player
//! last died. Each kind has its box, its line and its dot on the radar, one by one, in the
//! player's own colour. All of it is drawn with lines over the world, names and distances too, so
//! they sit exactly on what they name.
use super::{Cheats, tr};
use crate::game::ClientGame;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use sunrise_client::gizmos::{Gizmos, Line, view_vector};
use sunrise_sim::mobs::drops::is_monster;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    #[default]
    Players,
    Hostile,
    Peaceful,
    Chests,
    Ores,
    Items,
    Death,
}

impl Target {
    pub const ALL: [Self; 7] = [
        Self::Players,
        Self::Hostile,
        Self::Peaceful,
        Self::Chests,
        Self::Ores,
        Self::Items,
        Self::Death,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Players => "track.players",
            Self::Hostile => "track.hostile",
            Self::Peaceful => "track.peaceful",
            Self::Chests => "track.chests",
            Self::Ores => "track.ores",
            Self::Items => "track.items",
            Self::Death => "track.death",
        }
    }

    fn block(self) -> bool {
        matches!(self, Self::Chests | Self::Ores | Self::Death)
    }
}

/// The colours to choose from; an ore's own one comes after them.
pub const INKS: [u32; 8] = [
    0xFFFF_4F4F,
    0xFFFF_9B3D,
    0xFFF2_C53A,
    0xFF6B_E36F,
    0xFF45_DCE6,
    0xFF5B_8CFF,
    0xFFD9_6BFF,
    0xFFFF_FFFF,
];
pub const ITS_OWN: u8 = INKS.len() as u8;

/// How a kind is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tracker {
    #[serde(default)]
    pub boxed: bool,
    #[serde(default)]
    pub line: bool,
    #[serde(default)]
    pub radar: bool,
    pub ink: u8,
}

impl Tracker {
    pub fn on(self) -> bool {
        self.boxed || self.line || self.radar
    }

    pub fn colour(self, own: Option<u32>) -> u32 {
        INKS.get(usize::from(self.ink))
            .copied()
            .or(own)
            .unwrap_or(INKS[4])
    }
}

pub fn first(target: Target) -> Tracker {
    let ink = match target {
        Target::Players => 0,
        Target::Hostile => 1,
        Target::Peaceful => 3,
        Target::Chests => 2,
        Target::Ores => ITS_OWN,
        Target::Items => 4,
        Target::Death => 7,
    };
    Tracker {
        boxed: false,
        line: false,
        radar: false,
        ink,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Box,
    #[default]
    Corners,
    Ring,
}

impl Shape {
    pub const ALL: [Self; 3] = [Self::Corners, Self::Box, Self::Ring];

    pub fn key(self) -> &'static str {
        match self {
            Self::Box => "shape.box",
            Self::Corners => "shape.corners",
            Self::Ring => "shape.ring",
        }
    }
}

/// Where the lines start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum From {
    #[default]
    Middle,
    Bottom,
    Top,
}

impl From {
    pub const ALL: [Self; 3] = [Self::Middle, Self::Bottom, Self::Top];

    pub fn key(self) -> &'static str {
        match self {
            Self::Middle => "from.middle",
            Self::Bottom => "from.bottom",
            Self::Top => "from.top",
        }
    }
}

/// How far things are shown, in blocks; the last is as far as the server sends them.
pub const RANGES: [u16; 4] = [32, 64, 128, u16::MAX];

/// The trackers as they are kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trackers {
    pub kinds: BTreeMap<Target, Tracker>,
    pub shape: Shape,
    pub from: From,
    pub range: u16,
    /// Names, distances and health over what is boxed.
    pub labels: bool,
}

impl Default for Trackers {
    fn default() -> Self {
        Self {
            kinds: BTreeMap::new(),
            shape: Shape::default(),
            from: From::default(),
            range: RANGES[3],
            labels: true,
        }
    }
}

impl Trackers {
    pub fn of(&self, target: Target) -> Tracker {
        self.kinds.get(&target).copied().unwrap_or(first(target))
    }

    pub fn change(&mut self, target: Target, f: impl FnOnce(&mut Tracker)) {
        f(self.kinds.entry(target).or_insert(first(target)));
    }

    /// The next colour of `target`: an ore has its own one too.
    pub fn next_ink(&mut self, target: Target) {
        let all = ITS_OWN + u8::from(target == Target::Ores);
        self.change(target, |t| t.ink = (t.ink + 1) % all);
    }

    pub fn how_many_on(&self) -> usize {
        Target::ALL.iter().filter(|t| self.of(**t).on()).count()
    }

    pub fn all_off(&mut self) {
        for t in self.kinds.values_mut() {
            (t.boxed, t.line, t.radar) = (false, false, false);
        }
    }

    fn reaches(&self, distance: f64) -> bool {
        self.range == u16::MAX || distance <= f64::from(self.range)
    }
}

/// Something to show, where it is this frame.
pub struct Mark {
    pub target: Target,
    pub low: [f64; 3],
    pub high: [f64; 3],
    pub colour: u32,
    pub name: Option<String>,
    /// Its health of its most.
    pub health: Option<[f32; 2]>,
    pub distance: f64,
}

impl Mark {
    pub fn middle(&self) -> [f64; 3] {
        std::array::from_fn(|i| (self.low[i] + self.high[i]) / 2.0)
    }
}

/// The most things shown at once, the nearest first.
const MOST: usize = 260;
/// The most names among them.
const MOST_NAMES: usize = 40;

impl Cheats {
    /// What the trackers show, the nearest first, `alpha` of the way to this tick.
    pub(super) fn marks(&self, game: &ClientGame<'_>, alpha: f64, eye: [f64; 3]) -> Vec<Mark> {
        let Some(kept) = self.kept.as_ref().filter(|_| self.active) else {
            return Vec::new();
        };
        let trackers = &kept.trackers;
        let away = |p: [f64; 3]| {
            let d: [f64; 3] = std::array::from_fn(|i| p[i] - eye[i]);
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        };
        let mut found = Vec::new();
        let mut push = |target, low: [f64; 3], high: [f64; 3], own, name, health| {
            let middle = std::array::from_fn(|i| (low[i] + high[i]) / 2.0);
            let distance = away(middle);
            if trackers.reaches(distance) {
                let colour = trackers.of(target).colour(own);
                found.push(Mark {
                    target,
                    low,
                    high,
                    colour,
                    name,
                    health,
                    distance,
                });
            }
        };
        let on = Target::ALL.map(|t| trackers.of(t).on());
        let on = |target: Target| on[target as usize];
        let between = |old: f64, new: f64| old + alpha * (new - old);
        if on(Target::Players) || on(Target::Hostile) || on(Target::Peaceful) {
            let names = if on(Target::Players) {
                game.players_near()
            } else {
                Vec::new()
            };
            for m in game.common.entities.mobs.iter().filter(|m| !m.removed) {
                let target = if &*m.kind.id == "minecraft:player" {
                    Target::Players
                } else if is_monster(m.species()) {
                    Target::Hostile
                } else {
                    Target::Peaceful
                };
                if !on(target) {
                    continue;
                }
                let (old, new) = (m.previous, m.core.position);
                let feet = [
                    between(old.x, new.x),
                    between(old.y, new.y),
                    between(old.z, new.z),
                ];
                let (half, tall) = (f64::from(m.width()) / 2.0, f64::from(m.height()));
                let name = (names.iter().find(|(id, _)| *id == m.core.id)).map(|(_, n)| n.clone());
                push(
                    target,
                    [feet[0] - half, feet[1], feet[2] - half],
                    [feet[0] + half, feet[1] + tall, feet[2] + half],
                    None,
                    name,
                    Some([m.health, m.attrs.max_health]),
                );
            }
        }
        if on(Target::Items) {
            for item in &game.common.entities.dropped {
                let p = item.core.position;
                push(
                    Target::Items,
                    [p.x - 0.15, p.y, p.z - 0.15],
                    [p.x + 0.15, p.y + 0.3, p.z + 0.15],
                    None,
                    None,
                    None,
                );
            }
        }
        let mut block = |target, at: [i32; 3], own, name| {
            let low = at.map(f64::from);
            push(target, low, low.map(|v| v + 1.0), own, name, None);
        };
        if on(Target::Chests) {
            for at in &self.chests {
                block(Target::Chests, *at, None, None);
            }
        }
        if on(Target::Ores) {
            for (at, ink) in &self.ores {
                block(Target::Ores, *at, Some(*ink), None);
            }
        }
        if on(Target::Death)
            && let Some(at) = game.death_here()
        {
            block(Target::Death, at, None, Some(tr("track.death.mark")));
        }
        found.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        found.truncate(MOST);
        found
    }

    /// Boxes, lines, names and health over the world, through walls.
    pub(super) fn draw_marks(
        &self,
        game: &ClientGame<'_>,
        alpha: f32,
        camera: [f64; 3],
        g: &mut Gizmos,
    ) {
        let Some(trackers) = self.kept.as_ref().map(|k| &k.trackers) else {
            return;
        };
        let view = View::new(game.common.pitch, game.common.yaw, camera);
        let start = view.start(trackers.from);
        let marks = self.marks(game, f64::from(alpha), camera);
        let mut near = [0; Target::ALL.len()];
        marks.iter().for_each(|m| near[m.target as usize] += 1);
        self.near.set(near);
        for (i, mark) in marks.iter().enumerate() {
            let how = trackers.of(mark.target);
            // Far things are fainter, never gone.
            let faint = (1.15 - mark.distance / 160.0).clamp(0.45, 1.0);
            let colour = fade(mark.colour, faint);
            if how.line {
                add(g, start, mark.middle(), colour, 2.0);
            }
            if !how.boxed {
                continue;
            }
            match trackers.shape {
                Shape::Box => g.cuboid_on_top(mark.low, mark.high, colour, 2.5),
                Shape::Ring if !mark.target.block() => ring(g, mark, colour),
                _ => corners(g, mark.low, mark.high, colour),
            }
            if trackers.labels && i < MOST_NAMES {
                view.label(g, mark, colour);
            }
        }
    }
}

fn fade(colour: u32, to: f64) -> u32 {
    let alpha = (f64::from(colour >> 24) * to).round() as u32;
    colour & 0x00ff_ffff | alpha << 24
}

fn add(g: &mut Gizmos, start: [f64; 3], end: [f64; 3], color: u32, width: f32) {
    g.on_top.push(Line {
        start,
        end,
        color,
        width,
    });
}

/// The box's corners alone: a quarter of each edge.
fn corners(g: &mut Gizmos, low: [f64; 3], high: [f64; 3], colour: u32) {
    for corner in 0..8 {
        let side = |i: usize| corner >> i & 1 == 1;
        let at: [f64; 3] = std::array::from_fn(|i| if side(i) { high[i] } else { low[i] });
        for i in 0..3 {
            let mut to = at;
            let part = (high[i] - low[i]) * 0.25;
            to[i] += if side(i) { -part } else { part };
            add(g, at, to, colour, 3.0);
        }
    }
}

/// A ring at the feet and one at the head.
fn ring(g: &mut Gizmos, mark: &Mark, colour: u32) {
    const SIDES: usize = 20;
    let middle = mark.middle();
    let radius = (mark.high[0] - mark.low[0]) * 0.75;
    let point = |i: usize, y: f64| {
        let turn = i as f64 / SIDES as f64 * std::f64::consts::TAU;
        [
            middle[0] + turn.cos() * radius,
            y,
            middle[2] + turn.sin() * radius,
        ]
    };
    for (y, width) in [(mark.low[1] + 0.03, 3.5), (mark.high[1] + 0.05, 1.5)] {
        for i in 0..SIDES {
            add(g, point(i, y), point(i + 1, y), colour, width);
        }
    }
}

/// The camera, for what faces it.
struct View {
    camera: [f64; 3],
    look: [f64; 3],
    right: [f64; 3],
    up: [f64; 3],
}

impl View {
    fn new(pitch: f32, yaw: f32, camera: [f64; 3]) -> Self {
        let look = view_vector(pitch, yaw);
        let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
        let right = [-cos, 0.0, -sin];
        let up = [
            right[1] * look[2] - right[2] * look[1],
            right[2] * look[0] - right[0] * look[2],
            right[0] * look[1] - right[1] * look[0],
        ];
        Self {
            camera,
            look,
            right,
            up,
        }
    }

    fn start(&self, from: From) -> [f64; 3] {
        let rise = match from {
            From::Middle => 0.0,
            From::Bottom => -0.34,
            From::Top => 0.34,
        };
        std::array::from_fn(|i| self.camera[i] + self.look[i] * 0.5 + self.up[i] * rise)
    }

    /// `across` and `rise` from `at`, as the screen has them.
    fn beside(&self, at: [f64; 3], across: f64, rise: f64) -> [f64; 3] {
        std::array::from_fn(|i| at[i] + self.right[i] * across + self.up[i] * rise)
    }

    /// The mark's name and distance over it, and its health in a bar under them: as large on the
    /// screen however far it is.
    fn label(&self, g: &mut Gizmos, mark: &Mark, colour: u32) {
        let unit = mark.distance.max(4.0) * 0.0043;
        let blocks = format!("{}m", mark.distance.round() as i64);
        let text = match &mark.name {
            Some(name) => format!("{name} {blocks}"),
            None => blocks,
        };
        let middle = mark.middle();
        let mut top = self.beside([middle[0], mark.high[1], middle[2]], 0.0, unit * 4.0);
        if let Some([health, most]) = mark.health
            && most > 0.0
        {
            let (half, part) = (unit * 16.0, f64::from((health / most).clamp(0.0, 1.0)));
            let left = self.beside(top, -half, 0.0);
            add(g, left, self.beside(top, half, 0.0), 0xB000_0000, 6.0);
            let ink = if part > 0.6 {
                0xFF6B_E36F
            } else if part > 0.3 {
                0xFFF2_C53A
            } else {
                0xFFFF_4F4F
            };
            let end = self.beside(top, -half + 2.0 * half * part, 0.0);
            add(g, left, end, ink, 4.0);
            top = self.beside(top, 0.0, unit * 4.0);
        }
        let wide = text.chars().count() as f64 * 6.0 - 2.0;
        for (i, letter) in text.chars().enumerate() {
            let pen = i as f64 * 6.0 - wide / 2.0;
            for [x0, y0, x1, y1] in strokes(letter) {
                let place = |x: f64, y: f64| self.beside(top, (pen + x) * unit, y * unit);
                add(g, place(x0, y0), place(x1, y1), colour, 2.0);
            }
        }
    }
}

/// A letter as strokes on a grid of 4 by 6, its foot at 0.
pub fn strokes(letter: char) -> impl Iterator<Item = [f64; 4]> {
    let lines = match letter.to_ascii_uppercase() {
        // A metre is no million.
        _ if letter == 'm' => "0004 0444 4440 2420",
        '0' | 'O' => "0006 0646 4640 4000",
        '1' => "2026 2615 1030",
        '2' => "0646 4643 4303 0300 0040",
        '3' => "0646 4640 4000 0343",
        '4' => "0603 0343 4640",
        '5' | 'S' => "4606 0603 0343 4340 4000",
        '6' => "4606 0600 0040 4043 4303",
        '7' => "0646 4620",
        '8' => "0006 0646 4640 4000 0343",
        '9' => "4303 0306 0646 4640 4000",
        'A' => "0004 0426 2644 4440 0242",
        'B' => "0006 0636 3645 4544 4433 0333 3342 4241 4130 3000",
        'C' => "4606 0600 0040",
        'D' => "0006 0626 2644 4442 4220 2000",
        'E' => "4606 0600 0040 0333",
        'F' => "4606 0600 0333",
        'G' => "4606 0600 0040 4043 4323",
        'H' => "0006 4046 0343",
        'I' => "2026 1636 1030",
        'J' => "4641 4130 3010 1001",
        'K' => "0006 4603 0340",
        'L' => "0600 0040",
        'M' => "0006 0623 2346 4640",
        'N' => "0006 0640 4046",
        'P' => "0006 0646 4643 4303",
        'Q' => "0006 0646 4640 4000 2240",
        'R' => "0006 0646 4643 4303 0340",
        'T' => "0646 2620",
        'U' => "0600 0040 4046",
        'V' => "0620 2046",
        'W' => "0610 1023 2330 3046",
        'X' => "0046 0640",
        'Y' => "0623 4623 2320",
        'Z' => "0646 4600 0040",
        '_' => "0040",
        '-' => "1333",
        '.' => "2021",
        ' ' => "",
        _ => "1113 1333 3331 3111",
    };
    lines.split_whitespace().map(|line| {
        let line = line.as_bytes();
        std::array::from_fn(|i| f64::from(line[i] - b'0'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_stays_on_its_grid() {
        for letter in ('0'..='9').chain('A'..='Z').chain("_-.? ".chars()) {
            for [x0, y0, x1, y1] in strokes(letter) {
                assert!(x0.max(x1) <= 4.0 && y0.max(y1) <= 6.0, "{letter}");
                assert!([x0, y0] != [x1, y1], "{letter}: a stroke that goes nowhere");
            }
        }
        assert_eq!(strokes(' ').count(), 0);
        assert!(strokes('è').count() > 0, "an unknown letter still shows");
    }

    #[test]
    fn right_and_up_are_the_screens() {
        // Looking south, west is at the right; looking down, what is ahead is up.
        let v = View::new(0.0, 0.0, [0.0; 3]);
        assert!(v.right[0] < -0.99 && v.up[1] > 0.99);
        let v = View::new(90.0, 0.0, [0.0; 3]);
        assert!(v.up[2] > 0.99, "{:?}", v.up);
        let v = View::new(0.0, 90.0, [0.0; 3]);
        assert!(v.look[0] < -0.99 && v.right[2] < -0.99);
    }

    #[test]
    fn each_kind_is_switched_on_its_own_and_colours_go_round() {
        let mut t = Trackers::default();
        assert_eq!(t.how_many_on(), 0);
        t.change(Target::Chests, |c| c.line = true);
        assert!(t.of(Target::Chests).on() && !t.of(Target::Players).on());
        let ink = t.of(Target::Chests).ink;
        (0..INKS.len()).for_each(|_| t.next_ink(Target::Chests));
        assert_eq!(t.of(Target::Chests).ink, ink);
        assert_eq!(t.of(Target::Ores).colour(Some(7)), 7);
        t.next_ink(Target::Ores);
        assert_eq!(t.of(Target::Ores).colour(Some(7)), INKS[0]);
        t.all_off();
        assert_eq!(t.how_many_on(), 0);
        assert_eq!(t.of(Target::Ores).ink, 0, "the colour stays");
    }

    #[test]
    fn a_range_hides_what_is_beyond_it() {
        let mut t = Trackers::default();
        assert!(t.reaches(5000.0));
        t.range = 32;
        assert!(t.reaches(32.0) && !t.reaches(32.5));
    }
}
