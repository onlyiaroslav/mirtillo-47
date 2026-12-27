//! A small picture in its own colours for each thing that is tracked, as the game draws it, for the
//! list and the preview. `.` is empty.
use super::trackers::Target;
use sunrise_client::ui_theme::color;

pub fn target(target: Target) -> &'static [&'static str] {
    match target {
        Target::Players => &[
            "dddddddd", "dddddddd", "dssssssd", "ssssssss", "swbssbws", "sssnnsss", "ssnddnss",
            "ssnddnss",
        ],
        Target::Hostile => &[
            "GGgGGGGG", "GGGGGGgG", "GkkGGkkG", "GkkGGkkG", "GGGkkGGG", "GgkkkkGG", "GGkkkkGG",
            "GGkGGkgG",
        ],
        Target::Peaceful => &[
            "pppppppp", "pppppppp", "pppppppp", "kwppppwk", "pppppppp", "ppPPPPpp", "ppdPPdpp",
            "ppPPPPpp",
        ],
        Target::Chests => &[
            "dddddddd", "dnnnnnnd", "dnnnnnnd", "dddSSddd", "dnnSSnnd", "dnnnnnnd", "dnnnnnnd",
            "dddddddd",
        ],
        Target::Ores => &[
            "aaaaaaaa", "aaccaaaa", "accCcaaa", "aaCCaaca", "aaaacccC", "acaacCCa", "cCCaaaaa",
            "aaaaaaaa",
        ],
        Target::Items => &[
            "........", "...yyyy.", "..yYYYyo", ".yYYYyoo", "yyyyyooo", "yyyyyoo.", "yyyyyo..",
            "........",
        ],
        Target::Death => &[
            ".wwwwww.", "wwwwwwww", "wkkwwkkw", "wkkwwkkw", "wwwkkwww", ".wwwwww.", ".wkwwkw.",
            "........",
        ],
    }
}

pub fn ink(letter: u8) -> u32 {
    color::hex(
        match letter {
            b'k' => 0x16161a,
            b'w' => 0xf2efe6,
            b'd' => 0x3b2717,
            b's' => 0xc58c69,
            b'b' => 0x4a3fb0,
            b'n' => 0x96622f,
            b'G' => 0x62b04c,
            b'g' => 0x8fd37a,
            b'p' => 0xf0a3a0,
            b'P' => 0xf7c0bc,
            b'S' => 0xd9d6cd,
            b'a' => 0x83838a,
            b'c' => 0x56dbe0,
            b'C' => 0xb8fbf6,
            b'y' => 0xf2c53d,
            b'Y' => 0xffeb8a,
            _ => 0xb87d1e,
        },
        255,
    )
}
