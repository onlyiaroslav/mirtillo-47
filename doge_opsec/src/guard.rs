//! What OpSec keeps from servers, below the network and the game: what the player chose, and what
//! a server tried. A server can learn more than Minecraft shows by what a client does
//! with what it is sent: a resource pack at an address of the player's own network, a sign or a
//! name made of translation keys only a mod knows, a channel only this client answers. Written
//! from how the protocol behaves, not from any mod's code.
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering::Relaxed},
    },
};
use sunrise_game_data::privacy::{Attempt, Guard};

/// What the player chose; all on at first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choices {
    /// No pack is fetched from the player's own device or network for a server that is not there.
    pub local_packs: bool,
    /// Text sent back to a server names default keys, and no mod's strings.
    pub hidden_keys: bool,
    /// To a server on the internet this client is Minecraft's own, whatever it asks.
    pub plain: bool,
}

const LOCAL_PACKS: u8 = 1;
const HIDDEN_KEYS: u8 = 2;
const PLAIN: u8 = 4;
static CHOICES: AtomicU8 = AtomicU8::new(LOCAL_PACKS | HIDDEN_KEYS | PLAIN);

impl Choices {
    pub fn now() -> Self {
        let bits = CHOICES.load(Relaxed);
        Self {
            local_packs: bits & LOCAL_PACKS != 0,
            hidden_keys: bits & HIDDEN_KEYS != 0,
            plain: bits & PLAIN != 0,
        }
    }

    pub fn apply(self) {
        let bit = |on, bit| if on { bit } else { 0 };
        let bits = bit(self.local_packs, LOCAL_PACKS)
            | bit(self.hidden_keys, HIDDEN_KEYS)
            | bit(self.plain, PLAIN);
        CHOICES.store(bits, Relaxed);
    }
}

/// More than this waiting are not kept: a server can try a thousand a second.
const MOST: usize = 16;
static ATTEMPTS: Mutex<Vec<Attempt>> = Mutex::new(Vec::new());

fn tried(attempt: Attempt) {
    let mut kept = ATTEMPTS.lock().unwrap_or_else(|e| e.into_inner());
    if kept.len() < MOST && !kept.contains(&attempt) {
        kept.push(attempt);
    }
}

/// The attempts since the last call.
pub fn take_attempts() -> Vec<Attempt> {
    std::mem::take(&mut *ATTEMPTS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// An address no server on the internet has: this device, a home or carrier network.
fn is_local(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            a == 0
                || ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip == Ipv4Addr::BROADCAST
                || a == 100 && b & 0xc0 == 64
        }
        IpAddr::V6(ip) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
        }
    }
}

/// The server played on is on the player's own network (or a friend's, by invite): it may point
/// there, and hear what this client is.
static AT_HOME: AtomicBool = AtomicBool::new(true);
/// The connection open now answers as Minecraft's own client.
static ANSWERS_PLAIN: AtomicBool = AtomicBool::new(false);

/// A connection begins: `server` is the address joined, `None` the game's own world.
fn joining(server: Option<&str>) {
    let home = server.is_none_or(at_home);
    AT_HOME.store(home, Relaxed);
    ANSWERS_PLAIN.store(!home && Choices::now().plain, Relaxed);
}

fn at_home(server: &str) -> bool {
    let server = server.trim();
    if server.starts_with("friend:") {
        return true;
    }
    let host = server
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
        .map(|(host, _)| host)
        .or_else(|| match server.rsplit_once(':') {
            Some((host, _)) if !host.contains(':') => Some(host),
            _ => None,
        })
        .unwrap_or(server)
        .trim_end_matches('.')
        .to_ascii_lowercase();
    // A name is taken for a home one only when it says so: resolving it here would let whoever
    // owns it decide.
    host.parse().map_or(
        host == "localhost" || host.ends_with(".local") || host.ends_with(".lan"),
        is_local,
    )
}

/// Whether the connection open now answers as Minecraft's own client.
fn answers_plain() -> bool {
    ANSWERS_PLAIN.load(Relaxed)
}

/// The addresses of `host:port` a server's pack may be fetched from. Every request asks, a
/// redirect's too, so no address of the player's network is ever reached by a name for it.
fn resolve_for_pack(host: &str) -> std::io::Result<Vec<SocketAddr>> {
    let found: Vec<SocketAddr> = host.to_socket_addrs()?.collect();
    if !Choices::now().local_packs || AT_HOME.load(Relaxed) {
        return Ok(found);
    }
    if found.iter().any(|at| is_local(at.ip())) {
        tried(Attempt::LocalPack(host.to_owned()));
        // What a phone with nothing listening there answers.
        return Err(std::io::ErrorKind::ConnectionRefused.into());
    }
    Ok(found)
}

/// The guard the game asks (`sunrise_game_data::privacy::stand_guard`).
pub struct OpSec;

impl Guard for OpSec {
    fn joining(&self, server: Option<&str>) {
        joining(server);
    }

    fn answers_plain(&self) -> bool {
        answers_plain()
    }

    fn hides_keys(&self) -> bool {
        Choices::now().hidden_keys
    }

    fn tried(&self, attempt: Attempt) {
        tried(attempt);
    }

    fn resolve_for_pack(&self, host: &str) -> std::io::Result<Vec<SocketAddr>> {
        resolve_for_pack(host)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The choices and the connection are the process's own: one test at a time.
    static ONE: Mutex<()> = Mutex::new(());

    #[test]
    fn home_and_carrier_addresses_are_local_and_no_other() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.9",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:192.168.1.1",
        ] {
            assert!(is_local(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "100.128.0.1", "172.32.0.1", "2606:4700::1"] {
            assert!(!is_local(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn a_pack_on_the_players_network_is_refused_unless_the_server_is_there() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        take_attempts();
        joining(Some("play.example.org:25565"));
        assert!(resolve_for_pack("127.0.0.1:8080").is_err());
        assert!(resolve_for_pack("[::1]:8080").is_err());
        assert!(resolve_for_pack("192.168.1.1:80").is_err());
        assert!(resolve_for_pack("8.8.8.8:443").is_ok());
        assert_eq!(take_attempts().len(), 3);
        joining(Some("192.168.1.20"));
        assert!(resolve_for_pack("192.168.1.20:8080").is_ok());
        joining(None);
        assert!(resolve_for_pack("127.0.0.1:8080").is_ok());
        assert!(take_attempts().is_empty());
    }

    #[test]
    fn only_a_server_on_the_internet_is_answered_plainly() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let plain = |server| {
            joining(server);
            answers_plain()
        };
        assert!(plain(Some("2b2t.org")));
        assert!(plain(Some("203.0.113.9:25566")));
        assert!(plain(Some("[2606:4700::1]:25565")));
        for home in [
            "192.168.1.5",
            "10.0.0.2:25565",
            "localhost:25565",
            "[::1]:25565",
            "fe80::1",
            "friend:abc",
            "casa.local",
        ] {
            assert!(!plain(Some(home)), "{home}");
        }
        assert!(!plain(None));
        let choices = Choices::now();
        Choices {
            plain: false,
            ..choices
        }
        .apply();
        assert!(!plain(Some("2b2t.org")));
        choices.apply();
        joining(None);
    }
}
