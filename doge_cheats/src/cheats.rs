// Its panel takes fingers, on the phone alone.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]
//! Doge Client's cheats, for single player and for servers whose rules allow them (anarchy, a
//! friends' server). Everything is off at first. On a server nothing runs, whatever is switched
//! on, until the player says that server allows cheats; the answer is kept for its address
//! (`doge-cheats.json`). Single player needs no answer.
//!
//! The ones that see draw over the world (`world_shapes`, night vision); the ones that move work
//! on the local player around its tick (`tick`, `before_move`); the rest send only what a player's
//! own click would. The game calls it at the moments of `Addon`, and has none of this itself.
use crate::game::ClientGame;
use crate::game::client_side::addons::Addon;
use crate::game::client_side::panel::{
    TALL, TOP, button, card, corner, fit, hit, lines, row, switch, text,
};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use sunrise_client::{
    gizmos::Gizmos,
    hud::HudBatch,
    ui_theme::{Face, Ui, color},
};
use sunrise_gameplay_common::game::Screen;
use sunrise_gameplay_common::game::side_ops::presentation::PresentationSideGameExt as _;
use sunrise_sim::first_person_sim::{Hand, SwingAnimation};
use sunrise_sim::menu::Input;
use sunrise_sim::mobs::drops::is_monster;
use sunrise_sim::sprint::Keys;
use winit::event::{Touch, TouchPhase};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Cheat {
    Fullbright,
    PlayerEsp,
    MobEsp,
    ChestEsp,
    Tracers,
    OreFinder,
    Fly,
    Speed,
    NoFall,
    AutoSprint,
    NoKnockback,
    AuraMobs,
    AuraPlayers,
    AutoTotem,
    SoftTotem,
    SoftAim,
}

/// The page's shelves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shelf {
    #[default]
    Fight,
    Move,
    See,
}

impl Shelf {
    const ALL: [Self; 3] = [Self::Fight, Self::Move, Self::See];

    fn key(self) -> &'static str {
        match self {
            Self::Fight => "shelf.fight",
            Self::Move => "shelf.move",
            Self::See => "shelf.see",
        }
    }
}

impl Cheat {
    const ALL: [Self; 16] = [
        Self::Fullbright,
        Self::PlayerEsp,
        Self::MobEsp,
        Self::ChestEsp,
        Self::Tracers,
        Self::OreFinder,
        Self::Fly,
        Self::Speed,
        Self::NoFall,
        Self::AutoSprint,
        Self::NoKnockback,
        Self::AuraMobs,
        Self::AuraPlayers,
        Self::AutoTotem,
        Self::SoftTotem,
        Self::SoftAim,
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
            Self::Fullbright
            | Self::PlayerEsp
            | Self::MobEsp
            | Self::ChestEsp
            | Self::Tracers
            | Self::OreFinder => Shelf::See,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Fullbright => "fullbright",
            Self::PlayerEsp => "player_esp",
            Self::MobEsp => "mob_esp",
            Self::ChestEsp => "chest_esp",
            Self::Tracers => "tracers",
            Self::OreFinder => "ore_finder",
            Self::Fly => "fly",
            Self::Speed => "speed",
            Self::NoFall => "no_fall",
            Self::AutoSprint => "auto_sprint",
            Self::NoKnockback => "no_knockback",
            Self::AuraMobs => "aura_mobs",
            Self::AuraPlayers => "aura_players",
            Self::AutoTotem => "auto_totem",
            Self::SoftTotem => "soft_totem",
            Self::SoftAim => "soft_aim",
        }
    }
}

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

const RED: u32 = 0xFFFF_4040;
const ORANGE: u32 = 0xFFFF_A040;
const GREEN: u32 = 0xFF60_E070;
const GOLD: u32 = 0xFFF2_B63A;

/// What is kept in `doge-cheats.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    on: BTreeSet<Cheat>,
    fly: u8,
    speed: u8,
    /// The addresses of the servers the player said allow cheats.
    servers: BTreeSet<String>,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            on: BTreeSet::new(),
            fly: 2,
            speed: 2,
            servers: BTreeSet::new(),
        }
    }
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
    Shelf(Shelf),
    AllOff,
    Fly,
    Speed,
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
    /// Whom the player hit last with their own click, and when, for the soft aim.
    hit: Option<(i32, Instant)>,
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
    Some(match name.strip_prefix("minecraft:")? {
        "diamond_ore" | "deepslate_diamond_ore" => 0xFF5D_ECF5,
        "ancient_debris" => 0xFFB0_6A50,
        "emerald_ore" | "deepslate_emerald_ore" => 0xFF2E_D968,
        "gold_ore" | "deepslate_gold_ore" | "nether_gold_ore" => 0xFFFC_EE4B,
        "iron_ore" | "deepslate_iron_ore" => 0xFFD8_AF93,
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
                .and_then(|json| serde_json::from_slice(&json).ok())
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
        let next = |level: u8| level % LEVELS + 1;
        match act {
            Act::Open => cheats.open = true,
            Act::Close => cheats.open = false,
            Act::Toggle(cheat) => {
                let on = &mut cheats.kept().on;
                if !on.remove(&cheat) {
                    on.insert(cheat);
                }
            }
            Act::Shelf(shelf) => cheats.shelf = shelf,
            Act::AllOff => cheats.kept().on.clear(),
            Act::Fly => cheats.kept().fly = next(cheats.kept().fly),
            Act::Speed => cheats.kept().speed = next(cheats.kept().speed),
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
        if !matches!(act, Act::Open | Act::Close | Act::Shelf(_)) {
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
        if !self.runs(Cheat::ChestEsp) {
            self.chests.clear();
        } else if ticks.is_multiple_of(20) {
            self.chests = Self::chests_around(game);
        }
        if self.runs(Cheat::OreFinder) {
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
        if self.runs(Cheat::SoftAim) {
            self.hit = Some((id, Instant::now()));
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
        let cheats = self;
        if !cheats.active || game.client.title.0.is_some() {
            return;
        }
        let (players, mobs, tracers) = (
            self.runs(Cheat::PlayerEsp),
            self.runs(Cheat::MobEsp),
            self.runs(Cheat::Tracers),
        );
        if players || mobs || tracers {
            let look = sunrise_client::gizmos::view_vector(game.common.pitch, game.common.yaw);
            let from = std::array::from_fn(|i| camera[i] + look[i] * 0.5);
            for m in game.common.entities.mobs.iter().filter(|m| !m.removed) {
                let player = &*m.kind.id == "minecraft:player";
                if !(player && (players || tracers) || !player && mobs) {
                    continue;
                }
                let ink = if player {
                    RED
                } else if is_monster(m.species()) {
                    ORANGE
                } else {
                    GREEN
                };
                let at = |old: f64, new: f64| old + f64::from(alpha) * (new - old);
                let (old, new) = (m.previous, m.core.position);
                let feet = [at(old.x, new.x), at(old.y, new.y), at(old.z, new.z)];
                let (half, tall) = (f64::from(m.width()) / 2.0, f64::from(m.height()));
                if !player || players {
                    g.cuboid_on_top(
                        [feet[0] - half, feet[1], feet[2] - half],
                        [feet[0] + half, feet[1] + tall, feet[2] + half],
                        ink,
                        2.5,
                    );
                }
                if player && tracers {
                    g.on_top.push(sunrise_client::gizmos::Line {
                        start: from,
                        end: [feet[0], feet[1] + tall / 2.0, feet[2]],
                        color: ink,
                        width: 2.0,
                    });
                }
            }
        }
        let boxes = cheats
            .chests
            .iter()
            .map(|at| (*at, GOLD))
            .chain(cheats.ores.iter().copied());
        for (at, ink) in boxes {
            let low = at.map(f64::from);
            g.cuboid_on_top(low, low.map(|v| v + 1.0), ink, 2.0);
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
        let act = self
            .buttons
            .borrow()
            .iter()
            .find(|(r, _)| hit(*r, at))
            .map(|(_, act)| *act);
        if act.is_none() && !hit(self.area.get(), at) {
            return false;
        }
        self.finger = Some(touch.id);
        if let Some(act) = act {
            self.act(game, act);
        }
        true
    }

    /// The Cheats button on the pause menu, under Schematics, and its page.
    fn draw(&mut self, game: &mut ClientGame<'_>, batch: &mut HudBatch, at: Option<[f32; 4]>) {
        self.buttons.borrow_mut().clear();
        self.area.set([0.0; 4]);
        let Some(at) = at else {
            self.open = false;
            return;
        };
        let place = self.place(game);
        self.kept();
        let cheats = self;
        let mut ui = Ui::new(&game.client.gui.atlas, batch, (-1.0, -1.0));
        cheats.density.set(ui.density);
        let mut drawn = Vec::new();
        let area = if cheats.open {
            cheats.draw_page(&mut ui, &mut drawn, place)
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

impl Cheats {
    fn draw_page(
        &self,
        ui: &mut Ui<'_>,
        drawn: &mut Vec<([f32; 4], Act)>,
        place: Place,
    ) -> [f32; 4] {
        let whole = [0.0, 0.0, ui.w, ui.h];
        let (x, w) = card(ui, drawn, &tr("title"), Act::Close);
        let mut y = TOP;
        if place == Place::Server {
            // Nothing to switch before the answer.
            for key in ["ask", "warn"] {
                let ink = if key == "ask" {
                    color::text()
                } else {
                    color::MUTED
                };
                for line in lines(ui, 18.0, &tr(key), w) {
                    ui.text(Face::Regular, 18.0, x, y, ink, &line);
                    y += 27.0;
                }
                y += 10.0;
            }
            let half = (w - 10.0) / 2.0;
            let yes = [x, y, half, 52.0];
            button(ui, drawn, yes, &tr("allow"), Act::Allow, false);
            let no = [x + half + 10.0, y, half, 52.0];
            button(ui, drawn, no, &tr("no"), Act::Close, true);
            return whole;
        }
        let default = Kept::default();
        let kept = self.kept.as_ref().unwrap_or(&default);
        // The shelves, each with how many of its cheats are on; then all off at once.
        let off = 190.0;
        let shelves = Shelf::ALL.map(|shelf| {
            let on = kept.on.iter().filter(|c| c.shelf() == shelf).count();
            let name = tr(shelf.key());
            let text = if on > 0 {
                format!("{name} ({on})")
            } else {
                name
            };
            (text, Act::Shelf(shelf), shelf == self.shelf)
        });
        row(ui, drawn, [x, y, w - off - 12.0, TALL], shelves.into());
        let rect = [x + w - off, y, off, TALL];
        let (text, act) = if place == Place::Allowed {
            (tr("forbid"), Act::Forbid)
        } else {
            (tr("all_off"), Act::AllOff)
        };
        button(ui, drawn, rect, &text, act, false);
        y += TALL + 18.0;
        let gap = 14.0;
        let cw = (w - gap) / 2.0;
        let cards = Cheat::ALL.into_iter().filter(|c| c.shelf() == self.shelf);
        let rows = cards.clone().count().div_ceil(2);
        let ch = ((ui.h - 16.0 - y) / rows as f32 - gap).clamp(84.0, 132.0);
        for (i, cheat) in cards.enumerate() {
            let at = [
                x + (i % 2) as f32 * (cw + gap),
                y + (i / 2) as f32 * (ch + gap),
            ];
            draw_card(ui, drawn, [at[0], at[1], cw, ch], cheat, kept);
        }
        whole
    }
}

/// A cheat's card: its name and what it does, its level where it has one, and its switch. The
/// whole card switches it; one that is on is lit.
fn draw_card(
    ui: &mut Ui<'_>,
    drawn: &mut Vec<([f32; 4], Act)>,
    [x, y, w, h]: [f32; 4],
    cheat: Cheat,
    kept: &Kept,
) {
    let on = kept.on.contains(&cheat);
    let ground = if on {
        color::with_alpha(color::accent(), 0.14)
    } else {
        color::with_alpha(color::raised(), 0.6)
    };
    ui.rounded(x, y, w, h, 16.0, ground);
    let level = match cheat {
        Cheat::Fly => Some((kept.fly, Act::Fly)),
        Cheat::Speed => Some((kept.speed, Act::Speed)),
        _ => None,
    };
    let (sw, lw) = (64.0, 84.0);
    let mut right = x + w - 18.0 - sw;
    switch(ui, [right, y + (h - 36.0) / 2.0, sw, 36.0], on);
    if let Some((level, act)) = level {
        right -= lw + 14.0;
        let rect = [right, y + (h - 42.0) / 2.0, lw, 42.0];
        // Before the card in the list, so its own touch comes first.
        button(ui, drawn, rect, &format!("{level}/{LEVELS}"), act, false);
    }
    let left = x + 22.0;
    let room = right - left - 14.0;
    let about = lines(ui, 15.0, &tr(&format!("{}.about", cheat.key())), room);
    let most = (((h - 40.0) / 20.0) as usize).clamp(1, 3);
    let tall = 28.0 + about.len().min(most) as f32 * 20.0;
    let top = y + (h - tall) / 2.0;
    let name = fit(ui, Face::Semibold, 19.0, &tr(cheat.key()), room);
    ui.text(Face::Semibold, 19.0, left, top, color::text(), &name);
    for (i, line) in about.iter().take(most).enumerate() {
        let ly = top + 28.0 + i as f32 * 20.0;
        ui.text(Face::Regular, 15.0, left, ly, color::MUTED, line);
    }
    drawn.push(([x, y, w, h], Act::Toggle(cheat)));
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
        for shelf in Shelf::ALL {
            let n = Cheat::ALL.iter().filter(|c| c.shelf() == shelf).count();
            assert!((1..=6).contains(&n), "{shelf:?}: {n}");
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
