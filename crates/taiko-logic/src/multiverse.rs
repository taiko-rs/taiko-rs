use crate::mods::{Mod, Mods};

pub const COUNT: usize = 8;
pub const MIN_COUNT: usize = 2;

#[inline]
pub fn clamp_count(n: usize) -> usize {
    n.clamp(MIN_COUNT, COUNT)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Balance {
    pub count: usize,
    pub switch_bars: usize,
    pub kiai_half_bar: bool,
    /// Telegraph lead time before a switch (beats).
    pub call_beats: f64,
    pub orbit_scale: f32,
}

#[inline]
pub fn balance(count: usize) -> Balance {
    let count = clamp_count(count);
    let reduced = (COUNT - count) as f64 / (COUNT - MIN_COUNT) as f64;
    Balance {
        count,
        switch_bars: if count <= 5 { 1 } else { 2 },
        kiai_half_bar: count <= 3,
        call_beats: 2.0 - 0.75 * reduced,
        orbit_scale: 1.0 + 0.12 * (COUNT - count) as f32,
    }
}

/// Initial focused playfield index in `0..count`.
#[inline]
pub fn first_focus(count: usize) -> usize {
    let count = clamp_count(count);
    if count == COUNT { 4 } else { count / 2 }
}

/// `(name, don_rgb, kat_rgb)`.
pub const PALETTES: [(&str, u32, u32); 10] = [
    ("classic", crate::sim::DON, crate::sim::KAT),
    ("neon", 0xff3fb4, 0x2fe0ff),
    ("sunset", 0xd9541a, 0xa98bff),
    ("ice", 0x2f5fd0, 0x9fe8ff),
    ("forest", 0xb8901c, 0x6fe0a0),
    ("candy", 0xff6f91, 0x5fd4a8),
    ("ember", 0xff4a2a, 0xffb02f),
    ("mono", 0x5c5c78, 0xf2f2f2),
    ("toxic", 0xc04dff, 0xb8ff3a),
    ("swapped", 0x2f6f96, 0xff7a5c),
];

/// `Colours::palette` index selecting `custom`.
pub const CUSTOM: usize = PALETTES.len();

const GREY: u32 = 0x8c8ca6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Colours {
    pub palette: usize,
    /// `[don_rgb, kat_rgb]`.
    pub custom: [u32; 2],
}

impl Colours {
    pub const CLASSIC: Colours = Colours {
        palette: 0,
        custom: [crate::sim::DON, crate::sim::KAT],
    };

    #[inline]
    pub fn don(self) -> u32 {
        PALETTES.get(self.palette).map_or(self.custom[0], |p| p.1)
    }

    #[inline]
    pub fn kat(self) -> u32 {
        PALETTES.get(self.palette).map_or(self.custom[1], |p| p.2)
    }

    #[inline]
    pub fn name(self) -> &'static str {
        PALETTES.get(self.palette).map_or("custom", |p| p.0)
    }

    #[inline]
    pub fn idle(self) -> u32 {
        if self.palette == 0 {
            GREY
        } else {
            crate::sim::mix(GREY, crate::sim::mix(self.don(), self.kat(), 0.5), 0.35)
        }
    }

    #[inline]
    pub fn step(self, dir: i32) -> Colours {
        Colours {
            palette: (self.palette as i32 + dir).rem_euclid(CUSTOM as i32 + 1) as usize,
            ..self
        }
    }

    pub fn own(don: u32, kat: u32) -> Colours {
        Colours {
            palette: CUSTOM,
            custom: [don, kat],
        }
    }

    pub fn format(self) -> String {
        if self.palette != CUSTOM && self.custom == Colours::CLASSIC.custom {
            return self.name().to_string();
        }
        format!(
            "{} #{:06x}/#{:06x}",
            self.name(),
            self.custom[0],
            self.custom[1]
        )
    }

    fn read(&mut self, word: &str) -> bool {
        if word.eq_ignore_ascii_case("custom") {
            self.palette = CUSTOM;
        } else if let Some(p) = PALETTES.iter().position(|p| p.0.eq_ignore_ascii_case(word)) {
            self.palette = p;
        } else if let Some(pair) = parse_pair(word) {
            self.custom = pair;
        } else {
            return false;
        }
        true
    }

    #[inline]
    pub fn parse(s: &str) -> Colours {
        let mut out = Colours::CLASSIC;
        for word in s.split_whitespace() {
            out.read(word);
        }
        out
    }
}

pub fn parse_hex(s: &str) -> Option<u32> {
    let h = s.trim().trim_start_matches('#');
    (h.len() == 6)
        .then(|| u32::from_str_radix(h, 16).ok())
        .flatten()
}

pub fn parse_pair(s: &str) -> Option<[u32; 2]> {
    let parts: Vec<&str> = s
        .split(|c: char| c.is_whitespace() || c == '/' || c == ',')
        .filter(|p| !p.is_empty())
        .collect();
    match parts[..] {
        [don, kat] => Some([parse_hex(don)?, parse_hex(kat)?]),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Round,
    Square,
    Diamond,
    Ring,
    Pill,
}

impl Shape {
    pub const ALL: [Shape; 5] = [
        Shape::Round,
        Shape::Square,
        Shape::Diamond,
        Shape::Ring,
        Shape::Pill,
    ];

    #[inline]
    pub fn name(self) -> &'static str {
        match self {
            Shape::Round => "round",
            Shape::Square => "square",
            Shape::Diamond => "diamond",
            Shape::Ring => "ring",
            Shape::Pill => "pill",
        }
    }
}

pub const SPEEDS: [f64; 5] = [0.75, 0.9, 1.0, 1.25, 1.5];
const NORMAL_SPEED: usize = 2;

pub const MODS: [Mod; 10] = [
    Mod::Hidden,
    Mod::Sudden,
    Mod::Blink,
    Mod::Snake,
    Mod::Party,
    Mod::Wave,
    Mod::Accel,
    Mod::Brake,
    Mod::Pulse,
    Mod::Stutter,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Universe {
    pub colours: Colours,
    pub shape: Shape,
    pub speed: usize,
    pub mods: Mods,
}

impl Universe {
    pub const CLASSIC: Universe = Universe {
        colours: Colours::CLASSIC,
        shape: Shape::Round,
        speed: NORMAL_SPEED,
        mods: Mods::NONE,
    };

    #[inline]
    pub fn don(&self) -> u32 {
        self.colours.don()
    }

    #[inline]
    pub fn kat(&self) -> u32 {
        self.colours.kat()
    }

    #[inline]
    pub fn idle(&self) -> u32 {
        self.colours.idle()
    }

    #[inline]
    pub fn speed(&self) -> f64 {
        SPEEDS[self.speed]
    }

    fn format(&self) -> String {
        let mods = if self.mods.is_empty() {
            "-".to_string()
        } else {
            self.mods.list().join(",")
        };
        format!(
            "{} {} {}x {mods}",
            self.colours.format(),
            self.shape.name(),
            SPEEDS[self.speed]
        )
    }

    fn parse(s: &str, base: Universe) -> Universe {
        let mut u = base;
        for word in s.split_whitespace() {
            if u.colours.read(word) {
                continue;
            }
            if let Some(&shape) = Shape::ALL
                .iter()
                .find(|s| s.name().eq_ignore_ascii_case(word))
            {
                u.shape = shape;
            } else if let Some(speed) = word.strip_suffix('x').and_then(|v| v.parse::<f64>().ok()) {
                u.speed = SPEEDS
                    .iter()
                    .position(|&s| (s - speed).abs() < 1e-6)
                    .unwrap_or(u.speed);
            } else if word == "-" {
                u.mods = Mods::NONE;
            } else {
                u.mods = only_universe_mods(Mods::parse(word));
            }
        }
        u
    }
}

fn only_universe_mods(mods: Mods) -> Mods {
    let mut out = Mods::NONE;
    for m in mods.iter().filter(|m| MODS.contains(m)) {
        out.toggle(m);
    }
    out
}

pub fn defaults() -> [Universe; COUNT] {
    let u = |palette, shape, speed, mods: &str| Universe {
        colours: Colours {
            palette,
            ..Colours::CLASSIC
        },
        shape,
        speed,
        mods: only_universe_mods(Mods::parse(mods)),
    };
    [
        u(1, Shape::Diamond, 2, ""),
        u(2, Shape::Square, 3, ""),
        u(3, Shape::Ring, 1, "WV"),
        u(4, Shape::Pill, 2, "SK"),
        Universe::CLASSIC,
        u(5, Shape::Round, 2, "PY"),
        u(6, Shape::Diamond, 3, "AC"),
        u(7, Shape::Square, 2, "BL"),
    ]
}

pub fn classic() -> [Universe; COUNT] {
    [Universe::CLASSIC; COUNT]
}

pub fn shuffle(seed: u64, first_focus: usize) -> [Universe; COUNT] {
    let mut rng = seed | 1;
    let mut next = |n: usize| {
        rng ^= rng >> 12;
        rng ^= rng << 25;
        rng ^= rng >> 27;
        (rng.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % n
    };
    let mut palettes: Vec<usize> = (1..PALETTES.len()).collect();
    std::array::from_fn(|i| {
        if i == first_focus {
            return Universe::CLASSIC;
        }
        let palette = palettes.remove(next(palettes.len()));
        let shape = Shape::ALL[next(Shape::ALL.len())];
        let speed = next(SPEEDS.len());
        let mods = if next(2) == 0 {
            Mods::NONE
        } else {
            Mods::parse(MODS[next(MODS.len())].acronym())
        };
        Universe {
            colours: Colours {
                palette,
                ..Colours::CLASSIC
            },
            shape,
            speed,
            mods,
        }
    })
}

pub fn format(all: &[Universe; COUNT]) -> String {
    all.iter()
        .map(Universe::format)
        .collect::<Vec<_>>()
        .join("; ")
}

#[inline]
pub fn parse(s: &str) -> [Universe; COUNT] {
    let parts: Vec<&str> = s.split(';').collect();
    let base = defaults();
    std::array::from_fn(|i| {
        parts
            .get(i)
            .map_or(base[i], |p| Universe::parse(p, base[i]))
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: String,
    pub universes: [Universe; COUNT],
}

impl Preset {
    pub fn format(&self) -> String {
        format!("{}: {}", self.name, format(&self.universes))
    }

    #[inline]
    pub fn parse(s: &str) -> Option<Preset> {
        let (name, rest) = s.split_once(':')?;
        let name = clean_name(name);
        (!name.is_empty()).then(|| Preset {
            name,
            universes: parse(rest),
        })
    }
}

pub fn clean_name(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(c, ':' | ';'))
        .collect::<String>()
        .trim()
        .chars()
        .take(24)
        .collect()
}

pub fn presets(
    own: &[Preset],
    builtin: [&str; BUILTIN_PRESETS],
) -> Vec<(String, [Universe; COUNT])> {
    let [first, second] = builtin;
    [
        (first.to_string(), defaults()),
        (second.to_string(), classic()),
    ]
    .into_iter()
    .chain(own.iter().map(|p| (p.name.clone(), p.universes)))
    .collect()
}
pub const BUILTIN_PRESETS: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typing {
    Colours(String),
    Name(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Changed,
    Close,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dons_are_darker_than_kats_in_every_palette() {
        let brightness = |hex: u32| {
            let ch = |s: u32| ((hex >> s) & 0xff) as f32;
            0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
        };
        for (name, don, kat) in PALETTES {
            assert!(
                brightness(don) + 20.0 < brightness(kat),
                "{name}: don {} kat {}",
                brightness(don),
                brightness(kat)
            );
        }
    }

    #[test]
    fn universes_round_trip_through_the_config() {
        let mut own = defaults();
        own[2].colours = Colours::own(0x123456, 0xabcdef);
        own[3].colours = Colours {
            palette: 1,
            custom: [0x111111, 0xeeeeee],
        };
        for all in [defaults(), classic(), shuffle(12345, 4), own] {
            assert_eq!(parse(&format(&all)), all);
        }
        let all = parse("neon square 1.5x HD,HR; ???");
        assert_eq!(
            all[0],
            Universe {
                colours: Colours {
                    palette: 1,
                    ..Colours::CLASSIC
                },
                shape: Shape::Square,
                speed: 4,
                mods: Mods::parse("HD")
            }
        );
        assert_eq!(all[1], defaults()[1]);
        assert_eq!(all[7], defaults()[7]);
    }

    #[test]
    fn note_colours_and_presets_round_trip_through_the_config() {
        for c in [
            Colours::CLASSIC,
            Colours {
                palette: 3,
                ..Colours::CLASSIC
            },
            Colours::own(0xff0000, 0x00ff00),
        ] {
            assert_eq!(Colours::parse(&c.format()), c);
        }
        let p = Preset {
            name: "my chaos".into(),
            universes: shuffle(9, 4),
        };
        assert_eq!(Preset::parse(&p.format()), Some(p));
        assert_eq!(Preset::parse(": neon"), None);
    }

    #[test]
    fn colours_are_typed_as_two_hex_codes() {
        assert_eq!(parse_pair("#ff4020 #40a0ff"), Some([0xff4020, 0x40a0ff]));
        assert_eq!(parse_pair("ff4020/40A0FF"), Some([0xff4020, 0x40a0ff]));
        assert_eq!(parse_pair("ff4020, 40a0ff"), Some([0xff4020, 0x40a0ff]));
        assert_eq!(parse_pair("#ff4020"), None);
        assert_eq!(parse_pair("#ff40 #40a0ff"), None);
    }

    #[test]
    fn shuffled_universes_differ_and_keep_the_first_focus_usual() {
        for seed in 0..50 {
            let all = shuffle(seed, 4);
            assert_eq!(all[4], Universe::CLASSIC);
            let mut palettes: Vec<usize> = all
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != 4)
                .map(|(_, u)| u.colours.palette)
                .collect();
            palettes.dedup();
            assert_eq!(palettes.len(), COUNT - 1);
            assert!(all.iter().all(|u| u.mods.iter().all(|m| MODS.contains(&m))));
        }
    }
}
