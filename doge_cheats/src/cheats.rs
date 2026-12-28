// Its panel takes fingers, on the phone alone.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]
//! Doge Client's cheats, for single player and for servers whose rules allow them (anarchy, a
//! friends' server). Everything is off at first. On a server nothing runs, whatever is switched
//! on, until the player says that server allows cheats; the answer is kept for its address
//! (`doge-cheats.json`). Single player needs no answer.
//!
//! What is tracked is drawn over the world (`trackers.rs`), the radar and the lists over the game
//! (`hud.rs`); the cheats that move work on the local player around its tick (`tick`,
//! `before_move`); the rest send only what a player's own click would. The game calls it at the
//! moments of `Addon`, and has none of this itself.
mod art;
mod hud;
mod page;
mod trackers;
use crate::game::ClientGame;
use crate::game::client_side::addons::Addon;
use crate::game::client_side::panel::{corner, hit, kit, text};
use hud::Side;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use sunrise_client::{gizmos::Gizmos, hud::HudBatch, ui_theme::Ui};
use sunrise_gameplay_common::game::Screen;
use sunrise_gameplay_common::game::side_ops::presentation::PresentationSideGameExt as _;
use sunrise_sim::first_person_sim::{Hand, SwingAnimation};
use sunrise_sim::menu::Input;
use sunrise_sim::mobs::drops::is_monster;
use sunrise_sim::sprint::Keys;
use trackers::{From, Shape, Target, Trackers};
use winit::event::{Touch, TouchPhase};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Cheat {
    AuraMobs,
    AuraPlayers,
    AutoTotem,
    SoftTotem,
    SoftAim,
    NoKnockback,
    Fly,
    Speed,
    NoFall,
    AutoSprint,
    Fullbright,
    Radar,
    List,
    Info,
    TargetCard,
}

/// The page's shelves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shelf {
    /// The starred ones, and what is on.
    Quick,
    #[default]
    Track,
    Fight,
    Move,
    Screen,
}

impl Shelf {
    const ALL: [Self; 5] = [
        Self::Quick,
        Self::Track,
        Self::Fight,
        Self::Move,
        Self::Screen,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Quick => "shelf.quick",
            Self::Fight => "shelf.fight",
            Self::Move => "shelf.move",
            Self::Track => "shelf.track",
            Self::Screen => "shelf.screen",
        }
    }
}

impl Cheat {
    const ALL: [Self; 15] = [
        Self::AuraMobs,
        Self::AuraPlayers,
        Self::AutoTotem,
        Self::SoftTotem,
        Self::SoftAim,
        Self::NoKnockback,
        Self::Fly,
        Self::Speed,
        Self::NoFall,
        Self::AutoSprint,
        Self::Fullbright,
        Self::Radar,
        Self::List,
        Self::Info,
        Self::TargetCard,
    ];

    fn shelf(self) -> Shelf {
        match self {
            Self::AuraMobs
            | Self::AuraPlayers
            | Self::AutoTotem
            | Self::SoftTotem
            | Self::SoftAim
            | Self::NoKnockback => Shelf::Fight,
            Self::Fly | Self::Speed | Self::NoFall | Self::AutoSprint => Shelf::Move,
            Self::Fullbright | Self::Radar | Self::List | Self::Info | Self::TargetCard => {
                Shelf::Screen
            }
        }
    }

    /// It only says things on the screen, and is no cheat to list among those that are on.
    fn on_screen(self) -> bool {
        matches!(
            self,
            Self::Radar | Self::List | Self::Info | Self::TargetCard
        )
    }

    fn key(self) -> &'static str {
        match self {
            Self::AuraMobs => "aura_mobs",
            Self::AuraPlayers => "aura_players",
            Self::AutoTotem => "auto_totem",
            Self::SoftTotem => "soft_totem",
            Self::SoftAim => "soft_aim",
            Self::NoKnockback => "no_knockback",
            Self::Fly => "fly",
            Self::Speed => "speed",
            Self::NoFall => "no_fall",
            Self::AutoSprint => "auto_sprint",
            Self::Fullbright => "fullbright",
            Self::Radar => "radar",
            Self::List => "list",
            Self::Info => "info",
            Self::TargetCard => "target_card",
        }
    }
}

/// The most cheats with a star: their buttons fit one row over the game.
const STARS: usize = 5;
/// How far the auras reach, from the eyes to the nearest point of a body: a player's own reach.
const REACH: f64 = 3.0;
/// How far chests are shown, in blocks, and how far ores are looked for.
const CHESTS: i32 = 64;
const ORES: i32 = 20;
const MOST_BOXES: usize = 300;
/// What flies and runs at: levels 1 to `LEVELS`.
const LEVELS: u8 = 5;
/// A vanilla player's flying speed.
const FLYING_SPEED: f32 = 0.05;
/// A server that forbids flight kicks a player still in the air for 80 ticks: a small step down
/// more often than that counts as falling.
const DIP_EVERY: u32 = 40;
const DIP: f64 = -0.06;
/// The menu button that is the off hand (`Inventory.SLOT_OFFHAND`).
const OFFHAND_BUTTON: i32 = 40;

/// The soft totem waits for this much health (hearts and golden ones, in halves), then this many
/// ticks more: from the first number up to the second.
const SOFT_TOTEM_HEALTH: f32 = 10.0;
const SOFT_TOTEM_WAIT: [u32; 2] = [5, 11];
/// The soft aim: how long after a hit it helps, how far, from which angle off it lets the player
/// alone and up to which it minds, and how fast it turns at most (degrees, degrees a second).
const SOFT_AIM_FOR: Duration = Duration::from_millis(900);
const SOFT_AIM_REACH: f64 = 5.0;
const SOFT_AIM_OFF: [f32; 2] = [2.5, 35.0];
const SOFT_AIM_TURN: f32 = 32.0;

/// The colours of the ores looked for: diamond, gold, emerald, iron, debris.
const ORE_INKS: [u32; 5] = [
    0xFF5D_ECF5,
    0xFFFC_EE4B,
    0xFF2E_D968,
    0xFFD8_AF93,
    0xFFB0_6A50,
];

/// What is kept in `doge-cheats.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    #[serde(deserialize_with = "known")]
    on: BTreeSet<Cheat>,
    fly: u8,
    speed: u8,
    trackers: Trackers,
    /// The ones with a star, in the order they got it: buttons on the screen while playing.
    #[serde(deserialize_with = "known")]
    stars: Vec<Cheat>,
    /// The radar's side of the screen, and the buttons'.
    side: Side,
    /// The addresses of the servers the player said allow cheats.
    servers: BTreeSet<String>,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            on: BTreeSet::new(),
            fly: 2,
            speed: 2,
            trackers: Trackers::default(),
            stars: Vec::new(),
            side: Side::default(),
            servers: BTreeSet::new(),
        }
    }
}

/// The cheats a file names, without the ones this version does not have.
fn known<'de, D, C>(from: D) -> Result<C, D::Error>
where
    D: serde::Deserializer<'de>,
    C: FromIterator<Cheat>,
{
    let names = Vec::<serde_json::Value>::deserialize(from)?;
    Ok((names.into_iter())
        .filter_map(|name| serde_json::from_value(name).ok())
        .collect())
}

impl Kept {
    /// Gives `cheat` a star, or takes it. The oldest goes when there is no room for one more.
    fn star(&mut self, cheat: Cheat) {
        if let Some(at) = self.stars.iter().position(|c| *c == cheat) {
            self.stars.remove(at);
            return;
        }
        if self.stars.len() >= STARS {
            self.stars.remove(0);
        }
        self.stars.push(cheat);
    }

    /// What a file says. One from before the trackers had cheats for what they show now.
    fn read(json: &[u8]) -> Option<Self> {
        let file: serde_json::Value = serde_json::from_slice(json).ok()?;
        let mut kept: Self = serde_json::from_value(file.clone()).ok()?;
        if file.get("trackers").is_none() {
            let old = file.get("on").and_then(|on| on.as_array());
            for name in old.into_iter().flatten().filter_map(|n| n.as_str()) {
                let boxed: &[Target] = match name {
                    "player_esp" => &[Target::Players],
                    "mob_esp" => &[Target::Hostile, Target::Peaceful],
                    "chest_esp" => &[Target::Chests],
                    "ore_finder" => &[Target::Ores],
                    _ => &[],
                };
                for target in boxed {
                    kept.trackers.change(*target, |t| t.boxed = true);
                }
                if name == "tracers" {
                    kept.trackers.change(Target::Players, |t| t.line = true);
                }
            }
        }
        Some(kept)
    }
}

/// One way a thing is tracked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Box,
    Line,
    Dot,
}

/// Where the player is, as far as cheats go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Single,
    Allowed,
    /// A server the player has not said allows cheats.
    Server,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Open,
    Close,
    Toggle(Cheat),
    Star(Cheat),
    Shelf(Shelf),
    AllOff,
    Level(Cheat, u8),
    Side(Side),
    Look(Target),
    Track(Target, Part),
    Ink(Target),
    Shape(Shape),
    From(From),
    Range(u16),
    Labels(bool),
    Allow,
    Forbid,
}

#[derive(Default)]
pub struct Cheats {
    kept: Option<Kept>,
    /// Every cheat off at once is closing this: read each tick, so a frame asks nothing.
    active: bool,
    open: bool,
    shelf: Shelf,
    /// The kind the trackers' preview shows.
    looked: Target,
    /// How many of each kind were near in the last frame of the world.
    near: Cell<[usize; Target::ALL.len()]>,
    motion: kit::Motion,
    /// When the page's things began to move.
    born: Born,
    /// Whom the player hit last with their own click, and when, for the soft aim.
    hit: Option<(i32, Instant)>,
    /// The same, for the card of the fight.
    fight: Option<(i32, Instant)>,
    /// The last frame, for how far the soft aim turns in this one.
    frame: Option<Instant>,
    /// The tick the soft totem goes to the hand.
    totem_at: Option<u32>,
    /// Flight was given by the cheat, and the speed it had before.
    flying: Option<f32>,
    ticks: u32,
    chests: Vec<[i32; 3]>,
    ores: Vec<([i32; 3], u32)>,
    /// The ores of the search going on: a layer a tick, and where it started.
    search: (i32, [i32; 3], Vec<([i32; 3], u32)>),
    buttons: RefCell<Vec<([f32; 4], Act)>>,
    area: Cell<[f32; 4]>,
    density: Cell<f32>,
    finger: Option<u64>,
}

struct Born(Instant);

impl Default for Born {
    fn default() -> Self {
        Self(Instant::now())
    }
}

impl std::ops::Deref for Born {
    type Target = Instant;
    fn deref(&self) -> &Instant {
        &self.0
    }
}

fn tr(key: &str) -> String {
    text(&format!("starling.cheats.{key}"))
}

fn file() -> PathBuf {
    crate::game::ClientGame::game_dir().join("doge-cheats.json")
}

/// The address as it is kept: the same server typed another way is the same.
fn address(text: &str) -> String {
    let text = text.trim().trim_end_matches('.').to_lowercase();
    text.strip_suffix(":25565").unwrap_or(&text).to_owned()
}

fn flying_speed(level: u8) -> f32 {
    FLYING_SPEED * f32::from(level.clamp(1, LEVELS))
}

/// What the speed over the ground is multiplied by each tick, before the ground slows it.
fn push(level: u8) -> f64 {
    1.0 + 0.1 * f64::from(level.clamp(1, LEVELS))
}

/// How far to turn towards something `off` degrees away in `seconds`: a part of the way that
/// shrinks as it gets near, never fast, and nothing once near enough or too far to the side.
fn soft_turn(off: [f32; 2], seconds: f32) -> [f32; 2] {
    let away = off[0].hypot(off[1]);
    let [near, far] = SOFT_AIM_OFF;
    if !(near..far).contains(&away) {
        return [0.0; 2];
    }
    let step = ((away - near) * 2.5).min(SOFT_AIM_TURN) * seconds.clamp(0.0, 0.05);
    // Up and down half as much: the hand feels that first.
    [off[0] / away * step, off[1] / away * step * 0.5]
}

fn ore(name: &str) -> Option<u32> {
    let [diamond, gold, emerald, iron, debris] = ORE_INKS;
    Some(match name.strip_prefix("minecraft:")? {
        "diamond_ore" | "deepslate_diamond_ore" => diamond,
        "ancient_debris" => debris,
        "emerald_ore" | "deepslate_emerald_ore" => emerald,
        "gold_ore" | "deepslate_gold_ore" | "nether_gold_ore" => gold,
        "iron_ore" | "deepslate_iron_ore" => iron,
        _ => return None,
    })
}

fn holds_things(name: &str) -> bool {
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    name.ends_with("chest") || name.ends_with("shulker_box") || name == "barrel"
}

impl Cheats {
    fn kept(&mut self) -> &mut Kept {
        self.kept.get_or_insert_with(|| {
            std::fs::read(file())
                .ok()
                .and_then(|json| Kept::read(&json))
                .unwrap_or_default()
        })
    }

    fn save(&mut self) {
        let kept = serde_json::to_vec_pretty(self.kept())
            .map_err(std::io::Error::other)
            .and_then(|json| std::fs::write(file(), json));
        if let Err(e) = kept {
            log::warn!("Cheats: the choices were not saved: {e}");
        }
    }

    fn runs(&self, cheat: Cheat) -> bool {
        self.active && self.kept.as_ref().is_some_and(|k| k.on.contains(&cheat))
    }

    fn tracks(&self, target: Target) -> bool {
        self.active && (self.kept.as_ref()).is_some_and(|k| k.trackers.of(target).on())
    }
}

impl Cheats {
    fn place(&mut self, game: &ClientGame<'_>) -> Place {
        if game.client.integrated.is_some() {
            return Place::Single;
        }
        let Some(server) = game.server_address().map(address) else {
            return Place::Server;
        };
        if self.kept().servers.contains(&server) {
            Place::Allowed
        } else {
            Place::Server
        }
    }

    fn feet(game: &ClientGame<'_>) -> Option<[i32; 3]> {
        let p = game.common.player.as_ref()?.position;
        Some([p.x, p.y, p.z].map(|v| v.floor() as i32))
    }

    fn block_name<'g>(game: &'g ClientGame<'_>, [x, y, z]: [i32; 3]) -> &'g str {
        let state = game.common.world.block(x, y, z);
        &game.common.res.facts().get(state).name
    }

    fn chests_around(game: &ClientGame<'_>) -> Vec<[i32; 3]> {
        let Some(feet) = Self::feet(game) else {
            return Vec::new();
        };
        let mut found: Vec<[i32; 3]> = game
            .common
            .world
            .block_entities_in_box(feet.map(|v| v - CHESTS), feet.map(|v| v + CHESTS + 1))
            .unwrap_or_default()
            .into_iter()
            .map(|(x, y, z)| [x, y, z])
            .filter(|&at| holds_things(Self::block_name(game, at)))
            .collect();
        found.sort_unstable_by_key(|at| {
            (0..3)
                .map(|i| i64::from(at[i] - feet[i]).pow(2))
                .sum::<i64>()
        });
        found.truncate(MOST_BOXES);
        found
    }

    /// One layer of the search; the last one shows what it found and starts over.
    fn search_ores(&mut self, game: &ClientGame<'_>) {
        let Some(feet) = Self::feet(game) else { return };
        let (layer, from, _) = self.search;
        let from = if layer == 0 { feet } else { from };
        let y = from[1] - ORES + layer;
        let mut found = Vec::new();
        for z in from[2] - ORES..=from[2] + ORES {
            for x in from[0] - ORES..=from[0] + ORES {
                if let Some(ink) = ore(Self::block_name(game, [x, y, z])) {
                    found.push(([x, y, z], ink));
                }
            }
        }
        let cheats = self;
        cheats.search.1 = from;
        cheats.search.2.extend(found);
        cheats.search.0 += 1;
        if cheats.search.0 > 2 * ORES {
            cheats.search.0 = 0;
            cheats.ores = std::mem::take(&mut cheats.search.2);
            cheats.ores.truncate(MOST_BOXES);
        }
    }

    /// The first totem of the inventory swapped into an off hand without one, as the swap key does
    /// over its slot. Only with the player's own menu: another menu numbers its slots its own way.
    fn totem_to_off_hand(game: &mut ClientGame<'_>) {
        let is_totem = |slot: usize| {
            game.common
                .stack_in(slot)
                .is_some_and(|s| &*s.item == "minecraft:totem_of_undying")
        };
        let held = game
            .common
            .offhand
            .as_ref()
            .is_some_and(|s| &*s.item == "minecraft:totem_of_undying");
        if held || game.common.container.is_some() || game.common.carried.is_some() {
            return;
        }
        if let Some(slot) = (0..36).find(|&slot| is_totem(slot)) {
            game.slot_click(slot, OFFHAND_BUTTON, Input::Swap);
        }
    }

    /// The totem goes to the off hand only once the player is hurt badly, and a moment later, as
    /// a hand would.
    fn soft_totem(&mut self, game: &mut ClientGame<'_>, ticks: u32) {
        let hurt = (game.common.player.as_ref())
            .is_some_and(|p| p.health.health() + p.health.absorption() <= SOFT_TOTEM_HEALTH);
        if !self.runs(Cheat::SoftTotem) || !hurt {
            self.totem_at = None;
            return;
        }
        let [least, most] = SOFT_TOTEM_WAIT;
        // Any number does for how long this time: the tick's own bits, mixed.
        let wait = least + (ticks.wrapping_mul(0x9e37_79b9) >> 16) % (most - least + 1);
        let at = *self
            .totem_at
            .get_or_insert_with(|| ticks.wrapping_add(wait));
        if ticks == at {
            Self::totem_to_off_hand(game);
            self.totem_at = None;
        }
    }

    /// The nearest body in reach is hit once the attack is at full strength.
    fn aura(&self, game: &mut ClientGame<'_>) {
        let busy = game.common.using.is_some()
            || game.client.client_item_use.0.is_some()
            || game.common.riding.is_some();
        if busy || game.remote_attack_damage().1 < 1.0 {
            return;
        }
        let Some(eye) = game.common.eye_position() else {
            return;
        };
        let (mobs, players) = (self.runs(Cheat::AuraMobs), self.runs(Cheat::AuraPlayers));
        let nearest = game
            .common
            .entities
            .mobs
            .iter()
            .filter(|m| !m.removed && !m.extra.spectator)
            .filter(|m| {
                if &*m.kind.id == "minecraft:player" {
                    players
                } else {
                    mobs && is_monster(m.species())
                }
            })
            .map(|m| {
                let body = m.bounds();
                let (low, high) = (body.min_position(), body.max_position());
                let away = |v: f64, low: f64, high: f64| v - v.clamp(low, high);
                let d = [
                    away(eye[0], low.x, high.x),
                    away(eye[1], low.y, high.y),
                    away(eye[2], low.z, high.z),
                ];
                (m.core.id, (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt())
            })
            .filter(|(_, distance)| *distance <= REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((id, distance)) = nearest {
            game.with_interaction_swing_scope(|game| {
                if game.remote_attack_entity(id as i32, distance) {
                    game.swing_hand(Hand::Main, SwingAnimation::DEFAULT);
                }
            });
        }
    }

    fn act(&mut self, game: &ClientGame<'_>, act: Act) {
        let server = game.server_address().map(address);
        let cheats = &mut *self;
        match act {
            Act::Open => cheats.open = true,
            Act::Close => cheats.open = false,
            Act::Toggle(cheat) => {
                let on = &mut cheats.kept().on;
                if !on.remove(&cheat) {
                    on.insert(cheat);
                }
            }
            Act::Star(cheat) => cheats.kept().star(cheat),
            Act::Shelf(shelf) => cheats.shelf = shelf,
            Act::AllOff => {
                cheats.kept().on.clear();
                cheats.kept().trackers.all_off();
            }
            Act::Level(Cheat::Fly, level) => cheats.kept().fly = level,
            Act::Level(_, level) => cheats.kept().speed = level,
            Act::Side(side) => cheats.kept().side = side,
            Act::Look(target) => cheats.looked = target,
            Act::Track(target, part) => {
                cheats.looked = target;
                cheats.kept().trackers.change(target, |how| part.flip(how));
            }
            Act::Ink(target) => {
                cheats.looked = target;
                cheats.kept().trackers.next_ink(target);
            }
            Act::Shape(shape) => cheats.kept().trackers.shape = shape,
            Act::From(from) => cheats.kept().trackers.from = from,
            Act::Range(range) => cheats.kept().trackers.range = range,
            Act::Labels(on) => cheats.kept().trackers.labels = on,
            Act::Allow => {
                if let Some(server) = server {
                    cheats.kept().servers.insert(server);
                }
            }
            Act::Forbid => {
                if let Some(server) = server {
                    cheats.kept().servers.remove(&server);
                }
            }
        }
        if !matches!(act, Act::Open | Act::Close | Act::Shelf(_) | Act::Look(_)) {
            self.save();
        }
    }
}

impl Addon for Cheats {
    /// The start of the local player's tick: what is on, the chests and ores around, the auras
    /// and the totem.
    fn tick(&mut self, game: &mut ClientGame<'_>) {
        let place = self.place(game);
        self.active = place != Place::Server;
        self.ticks = self.ticks.wrapping_add(1);
        let ticks = self.ticks;
        if !self.tracks(Target::Chests) {
            self.chests.clear();
        } else if ticks.is_multiple_of(20) {
            self.chests = Self::chests_around(game);
        }
        if self.tracks(Target::Ores) {
            self.search_ores(game);
        } else {
            self.ores.clear();
        }
        if game.client.screen != Screen::Playing || game.common.spectator() {
            return;
        }
        if self.runs(Cheat::AutoTotem) && ticks.is_multiple_of(4) {
            Self::totem_to_off_hand(game);
        }
        self.soft_totem(game, ticks);
        if self.runs(Cheat::AuraMobs) || self.runs(Cheat::AuraPlayers) {
            self.aura(game);
        }
    }

    /// The player's click hit entity `id`.
    fn hit(&mut self, id: i32) {
        self.fight = Some((id, Instant::now()));
        if self.runs(Cheat::SoftAim) {
            self.hit = self.fight;
        }
    }

    /// Every frame: after a hit, the view leans a little towards who was hit.
    fn frame(&mut self, game: &mut ClientGame<'_>) {
        let now = Instant::now();
        let seconds =
            (self.frame.replace(now)).map_or(0.0, |last| now.duration_since(last).as_secs_f32());
        let Some((id, since)) = self.hit else {
            return;
        };
        let over = now.duration_since(since) > SOFT_AIM_FOR
            || !self.runs(Cheat::SoftAim)
            || game.client.screen != Screen::Playing;
        let target = (game.common.entities.mobs.iter())
            .find(|m| m.core.id as i32 == id && !m.removed)
            .filter(|_| !over);
        let (Some(target), Some(eye)) = (target, game.common.eye_position()) else {
            self.hit = None;
            return;
        };
        let at = target.core.position;
        // The chest.
        let tall = f64::from(target.height()) * 0.65;
        let d = [at.x - eye[0], at.y + tall - eye[1], at.z - eye[2]];
        let flat = d[0].hypot(d[2]);
        if flat.hypot(d[1]) > SOFT_AIM_REACH || flat < 0.3 {
            return;
        }
        let yaw = (-d[0]).atan2(d[2]).to_degrees() as f32;
        let pitch = (-d[1]).atan2(flat).to_degrees() as f32;
        let turn = |to: f32, from: f32| (to - from + 180.0).rem_euclid(360.0) - 180.0;
        let off = [turn(yaw, game.common.yaw), pitch - game.common.pitch];
        let [across, up] = soft_turn(off, seconds);
        game.common.yaw += across;
        game.common.pitch = (game.common.pitch + up).clamp(-90.0, 90.0);
    }

    /// The keys the tick moves with.
    fn keys(&self, mut keys: Keys) -> Keys {
        if self.runs(Cheat::AutoSprint) && keys.forward && !keys.shift {
            keys.sprint = true;
        }
        keys
    }

    /// The local player just before it moves: flight and speed.
    fn before_move(&mut self, game: &mut ClientGame<'_>) {
        let fly = self.runs(Cheat::Fly);
        let run = self.runs(Cheat::Speed);
        let server_flies = game
            .client
            .remote
            .as_ref()
            .is_some_and(|r| r.abilities.may_fly);
        let cheats = self;
        let ticks = cheats.ticks;
        let (level, pace) = cheats.kept.as_ref().map_or((1, 1), |k| (k.fly, k.speed));
        let Some(player) = game.common.player.as_mut() else {
            return;
        };
        if fly {
            cheats.flying.get_or_insert(player.flying_speed);
            player.may_fly = true;
            player.flying_speed = flying_speed(level);
            if player.flying && !server_flies && ticks.is_multiple_of(DIP_EVERY) {
                player.velocity.y = DIP;
            }
        } else if let Some(speed) = cheats.flying.take() {
            player.may_fly = server_flies;
            player.flying &= server_flies;
            player.flying_speed = speed;
        }
        if run && player.ground.on_ground && !player.flying && !player.shift_key_down {
            player.velocity.x *= push(pace);
            player.velocity.z *= push(pace);
        }
    }

    /// Whether the server is told the player stands on something: with No Fall, always while it
    /// falls, so there is no fall to count.
    fn on_ground(&self, game: &ClientGame<'_>, on_ground: bool) -> bool {
        on_ground
            || self.runs(Cheat::NoFall)
                && game
                    .common
                    .player
                    .as_ref()
                    .is_some_and(|p| p.velocity.y < -0.5 && !p.fall_flying)
    }

    /// Boxes and lines over the world, through walls.
    fn world_shapes(&self, game: &ClientGame<'_>, alpha: f32, camera: [f64; 3], g: &mut Gizmos) {
        if self.active && game.client.title.0.is_none() {
            self.draw_marks(game, alpha, camera, g);
        }
    }

    /// The panel's touches: true when it took one.
    fn touch(&mut self, game: &mut ClientGame<'_>, touch: &Touch) -> bool {
        if self.finger == Some(touch.id) {
            if matches!(touch.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                self.finger = None;
            }
            return true;
        }
        if touch.phase != TouchPhase::Started {
            return false;
        }
        let d = self.density.get().max(0.1);
        let at = [touch.location.x as f32 / d, touch.location.y as f32 / d];
        let act = kit::at(&self.buttons.borrow(), at);
        if act.is_none() && !hit(self.area.get(), at) {
            return false;
        }
        self.finger = Some(touch.id);
        if let Some(act) = act {
            self.act(game, act);
        }
        true
    }

    /// The Cheats button on the pause menu, under Schematics, and its page; what they keep on the
    /// screen while the player plays.
    fn draw(&mut self, game: &mut ClientGame<'_>, batch: &mut HudBatch, at: Option<[f32; 4]>) {
        self.buttons.borrow_mut().clear();
        self.area.set([0.0; 4]);
        let Some(at) = at else {
            self.open = false;
            if self.active && game.plays_in_view() {
                let mut ui = Ui::new(&game.client.gui.atlas, batch, (-1.0, -1.0));
                self.density.set(ui.density);
                let mut drawn = Vec::new();
                self.draw_screen(game, &mut ui, &mut drawn);
                ui.finish();
                *self.buttons.borrow_mut() = drawn;
            }
            return;
        };
        let place = self.place(game);
        self.kept();
        let cheats = self;
        let mut ui = Ui::new(&game.client.gui.atlas, batch, (-1.0, -1.0));
        cheats.density.set(ui.density);
        let mut drawn = Vec::new();
        let area = if cheats.open {
            let server = game.server_address().map(address);
            cheats.draw_page(&mut ui, &mut drawn, place, server.as_deref())
        } else {
            corner(&mut ui, &mut drawn, at, &tr("title"), Act::Open)
        };
        ui.finish();
        cheats.area.set(area);
        *cheats.buttons.borrow_mut() = drawn;
    }

    /// The cheats' page is over the pause menu: the schematics' button gives way.
    fn page_open(&self) -> bool {
        self.open
    }

    fn full_light(&self) -> bool {
        self.runs(Cheat::Fullbright)
    }

    fn takes_knockback(&self) -> bool {
        !self.runs(Cheat::NoKnockback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_runs_until_it_is_allowed_and_switched_on() {
        let mut c = Cheats {
            kept: Some(Kept::default()),
            ..Default::default()
        };
        assert!(c.kept().on.is_empty() && c.kept().servers.is_empty());
        c.active = true;
        assert!(Cheat::ALL.iter().all(|&cheat| !c.runs(cheat)));
        c.kept().on.insert(Cheat::Fly);
        assert!(c.runs(Cheat::Fly));
        c.active = false;
        assert!(!c.runs(Cheat::Fly), "a server that was not allowed");
    }

    #[test]
    fn a_server_is_the_same_however_it_is_typed() {
        for text in ["2B2T.org", " 2b2t.org:25565 ", "2b2t.org."] {
            assert_eq!(address(text), "2b2t.org");
        }
        assert_ne!(address("2b2t.org:25566"), "2b2t.org");
    }

    #[test]
    fn the_choices_are_kept_and_an_older_file_still_reads() {
        let mut kept = Kept::default();
        kept.on.extend(Cheat::ALL);
        kept.servers.insert("6b6t.org".into());
        let json = serde_json::to_string(&kept).unwrap();
        assert_eq!(serde_json::from_str::<Kept>(&json).unwrap(), kept);
        assert_eq!(serde_json::from_str::<Kept>("{}").unwrap(), Kept::default());
        // Before the trackers: the servers and the cheats stay, and what was shown still is.
        let old =
            br#"{"on":["fly","player_esp","tracers","ore_finder"],"fly":3,"servers":["6b6t.org"]}"#;
        let kept = Kept::read(old).unwrap();
        assert_eq!(kept.on, BTreeSet::from([Cheat::Fly]));
        assert!(kept.servers.contains("6b6t.org") && kept.fly == 3);
        let players = kept.trackers.of(Target::Players);
        assert!(players.boxed && players.line && !players.radar);
        assert_eq!(kept.trackers.how_many_on(), 2);
    }

    #[test]
    fn a_star_is_given_and_taken_and_the_oldest_makes_room() {
        let mut kept = Kept::default();
        kept.star(Cheat::Fly);
        kept.star(Cheat::Speed);
        kept.star(Cheat::Fly);
        assert_eq!(kept.stars, [Cheat::Speed]);
        for cheat in Cheat::ALL.into_iter().filter(|c| *c != Cheat::Speed) {
            kept.star(cheat);
        }
        assert_eq!(kept.stars.len(), STARS);
        assert!(!kept.stars.contains(&Cheat::Speed));
        // A star turns nothing on, and a name from another version is left out.
        assert!(kept.on.is_empty());
        let read = Kept::read(br#"{"stars":["fly","gone","radar"]}"#).unwrap();
        assert_eq!(read.stars, [Cheat::Fly, Cheat::Radar]);
    }

    #[test]
    fn ores_and_chests_are_told_by_name() {
        assert!(ore("minecraft:deepslate_diamond_ore").is_some());
        assert!(ore("minecraft:diamond_block").is_none());
        for name in [
            "chest",
            "trapped_chest",
            "ender_chest",
            "red_shulker_box",
            "barrel",
        ] {
            assert!(holds_things(&format!("minecraft:{name}")), "{name}");
        }
        assert!(!holds_things("minecraft:furnace"));
    }

    #[test]
    fn the_soft_aim_only_leans() {
        // Near enough, or somebody else's fight: nothing.
        assert_eq!(soft_turn([1.0, 1.0], 0.016), [0.0; 2]);
        assert_eq!(soft_turn([50.0, 0.0], 0.016), [0.0; 2]);
        // The way to the target, and never faster than a slow hand.
        let [across, up] = soft_turn([20.0, -10.0], 0.016);
        assert!(across > 0.0 && up < 0.0);
        assert!(across.hypot(up) <= SOFT_AIM_TURN * 0.016 + 1e-6);
        // A frame that took long is no jump.
        assert!(soft_turn([20.0, 0.0], 5.0)[0] <= SOFT_AIM_TURN * 0.05 + 1e-6);
        // It ends short of the middle, wherever it starts.
        let mut off = 20.0;
        for _ in 0..600 {
            off -= soft_turn([off, 0.0], 0.016)[0];
        }
        assert!(
            (SOFT_AIM_OFF[0] - 0.01..SOFT_AIM_OFF[0] + 0.5).contains(&off),
            "{off}"
        );
    }

    #[test]
    fn every_cheat_has_its_shelf_and_every_shelf_fits() {
        for shelf in [Shelf::Fight, Shelf::Move, Shelf::Screen] {
            let n = Cheat::ALL.iter().filter(|c| c.shelf() == shelf).count();
            assert!((1..=7).contains(&n), "{shelf:?}: {n}");
        }
        let names: BTreeSet<_> = Cheat::ALL.iter().map(|c| c.key()).collect();
        assert_eq!(names.len(), Cheat::ALL.len());
    }

    /// The ground keeps 0.546 of the speed: past 1 / 0.546 it would grow without end.
    #[test]
    fn the_run_never_runs_away() {
        assert!((1..=LEVELS).all(|l| push(l) * 0.546 < 0.9));
        assert!((flying_speed(1) - FLYING_SPEED).abs() < 1e-6);
    }
}
