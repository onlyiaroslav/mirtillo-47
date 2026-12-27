// The mods compiled into a computer's test game (`--features
// sunrise-client-gameplay/official-mods`), which opens no mod libraries. `include!`d by the game's
// `starling/official.rs`; the game players have holds none of this.
#[path = "doge_cheats/src/cheats.rs"]
mod cheats;
#[path = "doge_opsec/src/guard.rs"]
mod guard;
#[path = "doge_opsec/src/page.rs"]
mod page;

macro_rules! lang {
    ($id:literal) => {
        &[
            ("en_us", include_str!(concat!($id, "/src/lang/en_us.json"))),
            ("it_it", include_str!(concat!($id, "/src/lang/it_it.json"))),
        ]
    };
}

pub(super) fn install() {
    use super::addons::install;
    sunrise_game_data::privacy::stand_guard(&guard::OpSec);
    install(
        "doge_cheats",
        || Box::<cheats::Cheats>::default(),
        lang!("doge_cheats"),
    );
    install(
        "doge_opsec",
        || Box::<page::Privacy>::default(),
        lang!("doge_opsec"),
    );
}
