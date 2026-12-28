# mirtillo-47

The source of the **official mods** of [Doge Client](https://github.com/onlyiaroslav/doge-client), made by its own
developers. They are not part of the client: a player downloads them from the launcher's *Official mods* page.

| Mod | What it does |
|---|---|
| [`doge_cheats`](doge_cheats) | Trackers with a box, a line and a radar dot for each kind of thing, flight, speed, aura, totems, soft aim |
| [`doge_opsec`](doge_opsec) | Keeps servers out of your home network, hides your mods and keys, and holds messages that give you away |

## The cheats

- Everything is off at first.
- The star of a cheat makes it a button on the screen while you play, up to five.
- In single player they are free to use. On a server **nothing works** until you say that server allows cheats, and the
  answer is kept for that address alone.
- Use them on anarchy servers or your friends' ones. Anywhere else you can be banned for good, and you spoil the game for
  others.

## OpSec

- Refuses resource packs aimed at your own network, answers signs and anvils without naming your mods or keys, and looks
  like vanilla to internet servers.
- Holds a message with your coordinates, an IP address, an e-mail or a password; sent again, it goes. Nothing you write is
  kept.
- Keeps a log of what was stopped, on your phone alone.
- It does **not** hide your IP address from the server: that takes a VPN.

## Building

Put this repository, or a link to it, at `official-mods/` in Doge Client's source, then run
`packaging/android/split_build.sh WORK` there. The mods use the game's own crates, so each release is for one build of
the client. To try them in the computer's test game: `--features sunrise-client-gameplay/official-mods` (`pc.rs`).

By Iaroslav Derevenskikh. Most of the code is written by Claude, Anthropic's AI, under his direction. Not affiliated with
Mojang or Microsoft.

Licence: [PolyForm Shield with the Sunrise Additional Terms](LICENSE).
