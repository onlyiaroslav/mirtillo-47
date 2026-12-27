//! Doge Client's OpSec, an official mod: no part of the game, which only calls it at the moments
//! of `starling/addons.rs` and asks its guard (`sunrise_game_data::privacy`). The player downloads
//! it from the launcher's Official mods page. Unlike a mod of the catalog it is built from the
//! game's own tree, against the game itself. Written from how the protocol behaves, not from any
//! mod's code.
#![allow(dead_code)]
// The game's libraries, never a copy of the engine of its own.
extern crate sunrise_mod_host as _;

mod game {
    pub use sunrise_client_gameplay::game::*;
}
#[path = "guard.rs"]
mod guard;
#[path = "page.rs"]
mod page;

const LANG: &[(&str, &str)] = &[
    ("en_us", include_str!("lang/en_us.json")),
    ("it_it", include_str!("lang/it_it.json")),
];

#[derive(Default)]
struct Mod;

#[mod_api::sunrise_mod]
impl mod_api::Hooks for Mod {
    fn register(&self, _: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        sunrise_game_data::privacy::stand_guard(&guard::OpSec);
        let make = || Box::new(page::Privacy::default()) as _;
        game::client_side::addons::install("doge_opsec", make, LANG);
    }
}
