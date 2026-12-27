//! What a message says that the player may not mean to: where they are, an address, an e-mail, a
//! password typed as chat. Nothing of the message is kept or sent anywhere; the first time it stays
//! here with a note, and sent again as it is it goes.
use std::net::{Ipv4Addr, SocketAddrV4};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leak {
    Password,
    Place,
    Address,
    Mail,
}

impl Leak {
    pub fn key(self) -> &'static str {
        match self {
            Self::Password => "kept.password",
            Self::Place => "kept.place",
            Self::Address => "kept.address",
            Self::Mail => "kept.mail",
        }
    }
}

/// The commands that say their words to somebody; the others are the server's own business.
const TELLS: [&str; 9] = [
    "msg", "tell", "w", "r", "reply", "me", "teammsg", "tm", "whisper",
];
/// The first words of a server's own sign-in, which without their `/` everybody reads.
const SIGN_IN: [&str; 6] = [
    "login",
    "register",
    "reg",
    "l",
    "changepassword",
    "changepass",
];
/// How near two numbers are to where the player is, in blocks, to be taken for it.
const NEAR: i64 = 48;

/// What `message`, from a player at `[x, z]`, gives away.
pub fn leak(message: &str, at: [i64; 2]) -> Option<Leak> {
    let said = match message.strip_prefix('/') {
        Some(command) => {
            let (name, rest) = command.split_once(' ')?;
            let name = name.rsplit(':').next().unwrap_or(name);
            TELLS
                .contains(&name.to_lowercase().as_str())
                .then_some(rest)?
        }
        None => {
            let words: Vec<String> = message.split_whitespace().map(str::to_lowercase).collect();
            // "l" and "reg" begin a sentence too: only when all there is after them is one secret.
            let signs_in = words.first().is_some_and(|w| SIGN_IN.contains(&w.as_str()));
            let secret = (2..=3).contains(&words.len())
                && (words[1..].iter())
                    .all(|w| w.len() >= 4 && w.chars().any(|c| c.is_ascii_digit()));
            if signs_in && (secret || words.len() == 3 && words[1] == words[2]) {
                return Some(Leak::Password);
            }
            message
        }
    };
    let words = || {
        said.split_whitespace()
            .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '-'))
    };
    if words().any(|w| w.parse::<Ipv4Addr>().is_ok() || w.parse::<SocketAddrV4>().is_ok()) {
        return Some(Leak::Address);
    }
    let mail = |w: &str| {
        (w.split_once('@')).is_some_and(|(name, host)| {
            !name.is_empty()
                && host
                    .split_once('.')
                    .is_some_and(|(a, b)| !a.is_empty() && b.len() > 1)
        })
    };
    if words().any(mail) {
        return Some(Leak::Mail);
    }
    says_place(said, at).then_some(Leak::Place)
}

/// Two numbers of `said`, side by side or with a height between, that are where the player is, or
/// the same place through a portal.
fn says_place(said: &str, [x, z]: [i64; 2]) -> bool {
    let numbers: Vec<i64> = said
        .split(|c: char| !c.is_ascii_digit() && c != '-' && c != '.')
        .filter_map(|w| w.trim_matches('.').parse::<f64>().ok())
        .filter(|v| v.abs() < 3.1e7)
        .map(|v| v.floor() as i64)
        .collect();
    let near = |a: i64, b: i64, x: i64, z: i64, within: i64| {
        // Near the middle of the world small numbers are anything at all.
        (a.abs() >= 100 || b.abs() >= 100) && (a - x).abs() <= within && (b - z).abs() <= within
    };
    let here = |a, b| {
        near(a, b, x, z, NEAR)
            || near(a, b, x.div_euclid(8), z.div_euclid(8), NEAR / 8)
            || near(a, b, x * 8, z * 8, NEAR * 8)
    };
    let next =
        |gap: usize| (numbers.iter().zip(numbers.iter().skip(gap))).any(|(a, b)| here(*a, *b));
    next(1) || next(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: [i64; 2] = [1234, -5678];

    #[test]
    fn where_the_player_is_stays_here() {
        for said in [
            "sono a 1230 -5680",
            "base: x=1234, y=64, z=-5678",
            "1234 / 70 / -5678 venite",
            "portale a 154 -710",
            "/msg Amico 1234 64 -5678",
            "/minecraft:tell Amico 1240 -5670",
        ] {
            assert_eq!(leak(said, AT), Some(Leak::Place), "{said}");
        }
        for said in [
            "ho 64 diamanti e 12 smeraldi",
            "spawn a 0 0",
            "la fortezza era a 9000 9000",
            "/tp 1234 64 -5678",
            "gg",
        ] {
            assert_eq!(leak(said, AT), None, "{said}");
        }
        assert_eq!(
            leak("vendo 10 20 30", [12, 22]),
            None,
            "near the middle of the world"
        );
    }

    #[test]
    fn addresses_mail_and_passwords_stay_here_and_talk_goes() {
        assert_eq!(leak("entra su 203.0.113.9:25565", AT), Some(Leak::Address));
        assert_eq!(leak("il mio ip è 192.168.1.4.", AT), Some(Leak::Address));
        assert_eq!(leak("scrivimi a doge@example.org", AT), Some(Leak::Mail));
        assert_eq!(leak("login segreto123", AT), Some(Leak::Password));
        assert_eq!(leak("register banana banana", AT), Some(Leak::Password));
        for said in [
            "/login segreto123",
            "/register a1b2c3 a1b2c3",
            "login non mi funziona",
            "l altro giorno",
            "versione 26.3",
            "@everyone ciao",
            "play.example.org",
        ] {
            assert_eq!(leak(said, AT), None, "{said}");
        }
    }
}
