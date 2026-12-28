// Its page takes fingers, on the phone alone; what it switches works anywhere.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]
//! OpSec's page: what its guard (`guard.rs`) keeps from a server, an account's own resource pack
//! downloads, messages that give the player away (`leaks.rs`), and whether chat is signed with the
//! account's key. Kept in `doge-privacy.json`; everything that hides is on at first, and chat is
//! signed only for servers that ask for it. What was stopped is told in a note and kept in a log
//! (`doge-privacy-log.json`), on this phone alone.
#[path = "leaks.rs"]
mod leaks;

use super::guard::{Choices, take_attempts};
use crate::game::ClientGame;
use crate::game::client_side::addons::Addon;
use crate::game::client_side::panel::{corner, fit, hit, kit, lines, text};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};
use sunrise_client::{
    hud::HudBatch,
    ui_theme::{Face, Ui},
};
use sunrise_game_data::privacy::Attempt;
use winit::event::{Touch, TouchPhase};

/// Whether chat carries the account's signature, which ties every message to it for good.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Signing {
    /// As Minecraft does.
    Always,
    /// On servers that take no message without one.
    #[default]
    Needed,
    /// Nowhere: a server that needs it turns the messages down.
    Never,
}

impl Signing {
    const ALL: [Self; 3] = [Self::Never, Self::Needed, Self::Always];

    fn key(self) -> &'static str {
        match self {
            Self::Always => "signing.always",
            Self::Needed => "signing.needed",
            Self::Never => "signing.never",
        }
    }

    /// Whether to sign for a server that `enforces` it or not.
    fn signs(self, enforces: bool) -> bool {
        match self {
            Self::Always => true,
            Self::Needed => enforces,
            Self::Never => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    local_packs: bool,
    hidden_keys: bool,
    plain: bool,
    own_cache: bool,
    leaks: bool,
    tell: bool,
    signing: Signing,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            local_packs: true,
            hidden_keys: true,
            plain: true,
            own_cache: true,
            leaks: true,
            tell: true,
            signing: Signing::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Switch {
    LocalPacks,
    HiddenKeys,
    Plain,
    OwnCache,
    Leaks,
    Tell,
}

impl Switch {
    const ALL: [Self; 6] = [
        Self::LocalPacks,
        Self::HiddenKeys,
        Self::Plain,
        Self::OwnCache,
        Self::Leaks,
        Self::Tell,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::LocalPacks => "local_packs",
            Self::HiddenKeys => "hidden_keys",
            Self::Plain => "plain",
            Self::OwnCache => "own_cache",
            Self::Leaks => "leaks",
            Self::Tell => "tell",
        }
    }
}

/// Everything set at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Most,
    Advised,
    Vanilla,
}

impl Level {
    const ALL: [Self; 3] = [Self::Advised, Self::Most, Self::Vanilla];

    fn key(self) -> &'static str {
        match self {
            Self::Most => "level.most",
            Self::Advised => "level.advised",
            Self::Vanilla => "level.vanilla",
        }
    }

    fn kept(self) -> Kept {
        let mut kept = Kept::default();
        match self {
            Self::Advised => {}
            Self::Most => kept.signing = Signing::Never,
            Self::Vanilla => {
                Switch::ALL.into_iter().for_each(|s| *kept.of(s) = false);
                kept.signing = Signing::Always;
            }
        }
        kept
    }
}

impl Kept {
    fn of(&mut self, switch: Switch) -> &mut bool {
        match switch {
            Switch::LocalPacks => &mut self.local_packs,
            Switch::HiddenKeys => &mut self.hidden_keys,
            Switch::Plain => &mut self.plain,
            Switch::OwnCache => &mut self.own_cache,
            Switch::Leaks => &mut self.leaks,
            Switch::Tell => &mut self.tell,
        }
    }

    fn apply(self) {
        Choices {
            local_packs: self.local_packs,
            hidden_keys: self.hidden_keys,
            plain: self.plain,
        }
        .apply();
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Open,
    Close,
    Shelf(Shelf),
    Turn(Switch),
    Signing(Signing),
    Level(Level),
    Clear,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shelf {
    #[default]
    Guard,
    Log,
}

/// What was stopped, once for each server and thing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Stopped {
    /// Seconds since 1970, the last time.
    when: u64,
    server: String,
    /// The string that says it, and what goes in it.
    key: String,
    what: String,
    times: u32,
}

/// The most the log keeps, the last ones.
const KEPT: usize = 60;
/// A message kept here goes when it is sent again as it is within this.
const AGAIN: Duration = Duration::from_secs(20);

/// `new` at the top of `log`, or counted with the same thing from the same server.
fn write_down(log: &mut Vec<Stopped>, mut new: Stopped) {
    let same = |s: &Stopped| (&s.server, &s.key, &s.what) == (&new.server, &new.key, &new.what);
    if let Some(at) = log.iter().position(same) {
        new.times += log.remove(at).times;
    }
    log.insert(0, new);
    log.truncate(KEPT);
}

fn now() -> u64 {
    (SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)).map_or(0, |d| d.as_secs())
}

/// How long ago, in one unit.
fn ago(seconds: u64) -> (&'static str, u64) {
    match seconds {
        0..60 => ("ago.now", 0),
        60..3600 => ("ago.minutes", seconds / 60),
        3600..86400 => ("ago.hours", seconds / 3600),
        _ => ("ago.days", seconds / 86400),
    }
}

#[derive(Default)]
pub struct Privacy {
    kept: Option<Kept>,
    open: bool,
    shelf: Shelf,
    /// What was stopped, the last one first.
    log: Option<Vec<Stopped>>,
    /// The message kept here last, and when.
    held: Option<(String, Instant)>,
    motion: kit::Motion,
    buttons: RefCell<Vec<([f32; 4], Act)>>,
    area: Cell<[f32; 4]>,
    density: Cell<f32>,
    finger: Option<u64>,
}

fn tr(key: &str) -> String {
    text(&format!("starling.privacy.{key}"))
}

fn file() -> PathBuf {
    crate::game::ClientGame::game_dir().join("doge-privacy.json")
}

fn log_file() -> PathBuf {
    crate::game::ClientGame::game_dir().join("doge-privacy-log.json")
}

/// The string that tells an attempt, and what goes in it.
fn told(attempt: &Attempt) -> (&'static str, String) {
    let (key, what) = match attempt {
        Attempt::LocalPack(host) => ("tried.local_pack", host),
        Attempt::Key(key) => ("tried.key", key),
        Attempt::Channel(channel) => ("tried.channel", channel),
    };
    // A server chose it: only what reads as a name, and not much of it.
    let what: String = what
        .chars()
        .filter(char::is_ascii_graphic)
        .take(48)
        .collect();
    (key, what)
}

impl Privacy {
    fn choices(&mut self) -> Kept {
        *self.kept.get_or_insert_with(|| {
            std::fs::read(file())
                .ok()
                .and_then(|json| serde_json::from_slice(&json).ok())
                .unwrap_or_default()
        })
    }

    fn log(&mut self) -> &mut Vec<Stopped> {
        self.log.get_or_insert_with(|| {
            (std::fs::read(log_file()).ok())
                .and_then(|json| serde_json::from_slice(&json).ok())
                .unwrap_or_default()
        })
    }

    fn save_log(&mut self) {
        let saved = serde_json::to_vec(self.log())
            .map_err(std::io::Error::other)
            .and_then(|json| std::fs::write(log_file(), json));
        if let Err(e) = saved {
            log::warn!("Privacy: the log was not saved: {e}");
        }
    }

    /// Something was stopped: into the log, and a note when the player wants one (`always` when
    /// they must know).
    fn stopped(&mut self, game: &mut ClientGame<'_>, key: &str, what: String, always: bool) {
        let text = tr(key).replace("%s", &what);
        let server = game.server_address().unwrap_or_default().to_owned();
        write_down(
            self.log(),
            Stopped {
                when: now(),
                server,
                key: key.to_owned(),
                what,
                times: 1,
            },
        );
        self.save_log();
        if always || self.kept.is_some_and(|k| k.tell) {
            game.add_or_update_system_toast(
                crate::game::toast_manager::SystemToastId::OfficialMod,
                sunrise_client::toasts::SystemToast::new(
                    sunrise_game_data::text::Text::literal(tr("title")),
                    Some(sunrise_game_data::text::Text::literal(text)),
                ),
            );
        }
    }

    fn act(&mut self, game: &mut ClientGame<'_>, act: Act) {
        let mut kept = self.choices();
        match act {
            Act::Open => self.open = true,
            Act::Close => self.open = false,
            Act::Turn(switch) => *kept.of(switch) ^= true,
            Act::Shelf(shelf) => self.shelf = shelf,
            Act::Signing(signing) => kept.signing = signing,
            Act::Level(level) => kept = level.kept(),
            Act::Clear => {
                self.log().clear();
                self.save_log();
            }
        }
        if self.kept == Some(kept) {
            return;
        }
        kept.apply();
        game.client.server_packs.0.own_cache = kept.own_cache;
        self.kept = Some(kept);
        let saved = serde_json::to_vec_pretty(&kept)
            .map_err(std::io::Error::other)
            .and_then(|json| std::fs::write(file(), json));
        if let Err(e) = saved {
            log::warn!("Privacy: the choices were not saved: {e}");
        }
    }
}

impl Addon for Privacy {
    fn on_title(&self) -> bool {
        true
    }

    fn signs_chat(&mut self, game: &ClientGame<'_>) -> Option<bool> {
        let enforces = game
            .client
            .remote
            .as_ref()
            .is_some_and(|r| r.enforces_secure_chat);
        Some(self.choices().signing.signs(enforces))
    }

    /// Every frame: the choices before the first server is joined, and what one tried.
    fn frame(&mut self, game: &mut ClientGame<'_>) {
        if self.kept.is_none() {
            let kept = self.choices();
            kept.apply();
            game.client.server_packs.0.own_cache = kept.own_cache;
        }
        for attempt in take_attempts() {
            let (key, what) = told(&attempt);
            log::info!("Privacy: {key} {what}");
            self.stopped(game, key, what, false);
        }
    }

    /// A message that gives the player away stays here the first time.
    fn chat_may_go(&mut self, game: &mut ClientGame<'_>, message: &str) -> bool {
        let again = (self.held.take())
            .is_some_and(|(held, since)| held == message && since.elapsed() < AGAIN);
        if again || !self.choices().leaks {
            return true;
        }
        let at = (game.common.player.as_ref()).map_or([0; 2], |p| {
            [p.position.x.floor() as i64, p.position.z.floor() as i64]
        });
        let Some(leak) = leaks::leak(message, at) else {
            return true;
        };
        self.held = Some((message.to_owned(), Instant::now()));
        self.stopped(game, leak.key(), String::new(), true);
        false
    }

    fn page_open(&self) -> bool {
        self.open
    }

    /// The page's touches: true when it took one.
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

    /// The button on the pause menu, and its page.
    fn draw(&mut self, game: &mut ClientGame<'_>, batch: &mut HudBatch, at: Option<[f32; 4]>) {
        self.buttons.borrow_mut().clear();
        self.area.set([0.0; 4]);
        let Some(at) = at else {
            self.open = false;
            return;
        };
        let kept = self.choices();
        self.log();
        let server = game.server_address().map(str::to_owned);
        let server = server.as_deref().map(|s| (s, game.server_encrypts()));
        let privacy = &*self;
        let mut ui = Ui::new(&game.client.gui.atlas, batch, (-1.0, -1.0));
        privacy.density.set(ui.density);
        let mut drawn = Vec::new();
        let area = if privacy.open {
            privacy.draw_page(&mut ui, &mut drawn, kept, server)
        } else {
            corner(&mut ui, &mut drawn, at, &tr("title"), Act::Open)
        };
        ui.finish();
        privacy.area.set(area);
        *privacy.buttons.borrow_mut() = drawn;
    }
}

impl Privacy {
    /// `server` is the one joined and whether what it is sent is encrypted.
    fn draw_page(
        &self,
        ui: &mut Ui<'_>,
        drawn: &mut kit::Drawn<Act>,
        mut kept: Kept,
        server: Option<(&str, Option<bool>)>,
    ) -> [f32; 4] {
        self.motion.frame();
        let whole = [0.0, 0.0, ui.w, ui.h];
        let on = (Switch::ALL.into_iter()).filter(|s| *kept.of(*s)).count()
            + usize::from(kept.signing != Signing::Always);
        let log = self.log.as_deref().unwrap_or_default();
        let entries = [
            (Shelf::Guard, "shelf.guard", on),
            (Shelf::Log, "shelf.log", log.len()),
        ]
        .map(|(shelf, key, count)| kit::Entry {
            name: tr(key),
            count,
            lit: shelf == self.shelf,
            act: Act::Shelf(shelf),
        })
        .into();
        let foot = if self.shelf == Shelf::Log && !log.is_empty() {
            vec![(tr("clear"), Act::Clear)]
        } else {
            Vec::new()
        };
        let place = match server {
            Some((server, _)) => server.to_owned(),
            None => tr("place.none"),
        };
        let good = server.is_none_or(|(_, encrypts)| encrypts != Some(false));
        let at = kit::rail(ui, drawn, &tr("title"), (&place, good), entries, foot);
        let [x, _, w, _] = at;
        if self.shelf == Shelf::Log {
            let name = tr("shelf.log");
            let y = kit::title(ui, drawn, at, &name, &tr("shelf.log.about"), Act::Close);
            draw_log(ui, [x, y, w.min(1000.0)], log);
            return whole;
        }
        let about = match server.map(|(_, encrypts)| encrypts) {
            Some(Some(false)) => tr("plain_wire"),
            Some(Some(true)) => tr("safe_wire"),
            _ => tr("shelf.guard.about"),
        };
        let mut y = kit::title(ui, drawn, at, &tr("shelf.guard"), &about, Act::Close);
        let levels = Level::ALL
            .map(|level| (tr(level.key()), Act::Level(level), level.kept() == kept))
            .into();
        kit::segments(ui, drawn, [x, y, w, 46.0], levels);
        y += 46.0 + kit::GAP;
        let (places, y) = kit::grid([x, y, w], &[false; Switch::ALL.len()]);
        for (switch, rect) in Switch::ALL.into_iter().zip(places) {
            let knob = f32::from(u8::from(*kept.of(switch)));
            let (name, about) = (tr(switch.key()), tr(&format!("{}.about", switch.key())));
            let card = kit::Card {
                name: &name,
                about: &about,
                act: Act::Turn(switch),
                knob: self.motion.to(switch.key(), knob),
                star: None,
                choices: Vec::new(),
            };
            kit::card(ui, drawn, rect, card);
        }
        // Three ways to sign, not two.
        let choices = Signing::ALL
            .map(|s| (tr(s.key()), Act::Signing(s), s == kept.signing))
            .into();
        let sw = (w - kit::GAP) / 2.0;
        ui.text(Face::Semibold, 18.0, x, y, kit::INK, &tr("signing"));
        let about = lines(ui, 15.0, &tr("signing.about"), w - sw - kit::GAP);
        for (i, line) in about.iter().take(2).enumerate() {
            let ty = y + 27.0 + i as f32 * 20.0;
            ui.text(Face::Regular, 15.0, x, ty, kit::SOFT, line);
        }
        kit::segments(ui, drawn, [x + w - sw, y + 6.0, sw, 46.0], choices);
        whole
    }
}

/// What was stopped, a row each: what, where, how often and how long ago.
fn draw_log(ui: &mut Ui<'_>, [x, mut y, w]: [f32; 3], log: &[Stopped]) {
    if log.is_empty() {
        ui.text(Face::Regular, 18.0, x, y + 6.0, kit::SOFT, &tr("quiet"));
        return;
    }
    let now = now();
    for one in log {
        if y + 60.0 > ui.h - 16.0 {
            break;
        }
        let (key, n) = ago(now.saturating_sub(one.when));
        let when = tr(key).replace("%s", &n.to_string());
        let ww = ui.measure(Face::Regular, 15.0, &when);
        ui.text(Face::Regular, 15.0, x + w - ww, y + 9.0, kit::SOFT, &when);
        // A message held is told apart from the note that asked to send it again.
        let key = if one.key.starts_with("kept.") {
            format!("{}.log", one.key)
        } else {
            one.key.clone()
        };
        let what = tr(&key).replace("%s", &one.what);
        let what = fit(ui, Face::Semibold, 17.0, &what, w - ww - 24.0);
        ui.text(Face::Semibold, 17.0, x, y + 7.0, kit::INK, &what);
        let mut place = one.server.clone();
        if one.times > 1 {
            let times = tr("times").replace("%s", &one.times.to_string());
            place = format!("{place}, {times}");
        }
        let place = fit(ui, Face::Regular, 15.0, &place, w);
        ui.text(Face::Regular, 15.0, x, y + 32.0, kit::SOFT, &place);
        y += 60.0;
        ui.fill(x, y - 1.0, w, 1.0, kit::RULE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_hides_at_first_and_chat_is_signed_where_it_must_be() {
        let mut kept: Kept = serde_json::from_str("{}").unwrap();
        assert!(Switch::ALL.into_iter().all(|s| *kept.of(s)));
        assert!(!kept.signing.signs(false) && kept.signing.signs(true));
        kept.signing = Signing::Never;
        *kept.of(Switch::Plain) = false;
        let json = serde_json::to_string(&kept).unwrap();
        assert_eq!(serde_json::from_str::<Kept>(&json).unwrap(), kept);
        assert!(!Signing::Never.signs(true) && Signing::Always.signs(false));
    }

    #[test]
    fn each_level_is_told_from_the_others_and_the_first_is_the_advised_one() {
        assert_eq!(Level::Advised.kept(), Kept::default());
        let [a, b, c] = Level::ALL.map(Level::kept);
        assert!(a != b && b != c && a != c);
        let mut vanilla = Level::Vanilla.kept();
        assert!(Switch::ALL.into_iter().all(|s| !*vanilla.of(s)));
    }

    #[test]
    fn the_log_counts_what_comes_again_and_keeps_the_last() {
        let one = |what: &str, when| Stopped {
            when,
            server: "a.org".into(),
            key: "tried.key".into(),
            what: what.into(),
            times: 1,
        };
        let mut log = Vec::new();
        write_down(&mut log, one("x", 1));
        write_down(&mut log, one("y", 2));
        write_down(&mut log, one("x", 3));
        assert_eq!((log.len(), log[0].times, log[0].when), (2, 2, 3));
        (0..200).for_each(|i| write_down(&mut log, one(&i.to_string(), 9)));
        assert_eq!((log.len(), log[0].what.as_str()), (KEPT, "199"));
        let json = serde_json::to_string(&log).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Stopped>>(&json).unwrap(), log);
    }

    #[test]
    fn time_is_told_in_one_unit() {
        assert_eq!(ago(59), ("ago.now", 0));
        assert_eq!(ago(3599), ("ago.minutes", 59));
        assert_eq!(ago(86399), ("ago.hours", 23));
        assert_eq!(ago(200_000), ("ago.days", 2));
    }
}
