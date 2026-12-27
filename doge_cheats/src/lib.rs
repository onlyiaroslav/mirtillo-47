//! Doge Client's Cheats, an official mod: no part of the game, which only calls it at the moments
//! of `starling/addons.rs`. The player downloads it from the launcher's Official mods page. Unlike
//! a mod of the catalog it is built from the game's own tree, against the game itself.
#![allow(dead_code)]
// The game's libraries, never a copy of the engine of its own.
extern crate sunrise_mod_host as _;

mod game {
    pub use sunrise_client_gameplay::game::*;
}
#[path = "cheats.rs"]
mod cheats;

const LANG: &[(&str, &str)] = &[
    ("en_us", include_str!("lang/en_us.json")),
    ("it_it", include_str!("lang/it_it.json")),
];

#[derive(Default)]
struct Mod;

#[mod_api::sunrise_mod]
impl mod_api::Hooks for Mod {
    fn register(&self, _: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        let make = || Box::new(cheats::Cheats::default()) as _;
        game::client_side::addons::install("doge_cheats", make, LANG);
    }
}
