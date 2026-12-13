macro_rules! registry {
    (
        $($title:literal $colour:literal { $($m:ident = $bit:literal => $file:ident,)* })*
        removed { $($rm:ident = $rbit:literal => $rfile:ident,)* }
    ) => {
        $($(mod $file;)*)*
        $(mod $rfile;)*

        /// Bit indices persisted in `Mods`; never reorder or reuse removed numbers.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum Mod {
            $($($m = $bit,)*)*
            $($rm = $rbit,)*
        }

        const REGISTRY: &[(Mod, &ModDef)] = &[
            $($((Mod::$m, &$file::DEF),)*)*
            $((Mod::$rm, &$rfile::DEF),)*
        ];

        /// Mod select columns: (title, accent colour, mods).
        pub const GROUPS: [(&str, u32, &[Mod]); [$($title),*].len()] =
            [$(($title, $colour, &[$(Mod::$m),*]),)*];

        /// Mods taken out of the game: no column has them, and settings, presets and lobbies drop
        /// them (`Mods::playable`). Old plays and replays still read them, and pp count them as
        /// nothing.
        pub const REMOVED: [Mod; [$(Mod::$rm),*].len()] = [$(Mod::$rm),*];
    };
}

registry! {
    "REDUCTION" 0x86E05A {
        Easy = 0 => easy,
        NoFail = 1 => no_fail,
        HalfTime = 2 => half_time,
        Daycore = 3 => daycore,
        Half = 4 => half,
        NoFinishers = 5 => no_finishers,
    }
    "INCREASE" 0xEB452C {
        HardRock = 6 => hard_rock,
        SuddenDeath = 7 => sudden_death,
        Perfect = 8 => perfect,
        ActiveHealth = 9 => active_health,
        DoubleTime = 10 => double_time,
        Nightcore = 11 => nightcore,
        Hidden = 12 => hidden,
        Flashlight = 13 => flashlight,
        Precise = 14 => precise,
        GreatOrNothing = 15 => great_or_nothing,
    }
    "CONVERSION" 0x4fb4ff {
        Relax = 16 => relax,
        Autoplay = 17 => autoplay,
        Swap = 18 => swap,
        Random = 19 => random,
        ConstantSpeed = 20 => constant_speed,
        Alternate = 21 => alternate,
        WindUp = 22 => wind_up,
        WindDown = 23 => wind_down,
        OdOverride = 79 => od_override,
    }
    "SCROLL" 0xFFD34D {
        Accel = 25 => accel,
        Brake = 26 => brake,
        Wave = 27 => wave,
        Pulse = 28 => pulse,
        Stutter = 29 => stutter,
        SvChaos = 30 => sv_chaos,
        Crescendo = 31 => crescendo,
        Gearbox = 33 => gearbox,
        Roulette = 34 => roulette,
        Tact = 78 => tact,
    }
    "SV LAB" 0xFF8A3D {
        AntiSv = 35 => anti_sv,
        HyperSv = 36 => hyper_sv,
        Even = 37 => even,
        Split = 38 => split,
        Swing = 39 => swing,
        Leapfrog = 40 => leapfrog,
        Panic = 41 => panic,
        Mercy = 42 => mercy,
        LagSpike = 43 => lag_spike,
        Moonwalk = 44 => moonwalk,
        SnapSpeed = 45 => snap_speed,
    }
    "VISUAL" 0xc77dff {
        Sudden = 46 => sudden,
        Blink = 47 => blink,
        Spotlight = 49 => spotlight,
        Colorless = 50 => colorless,
        Decoy = 52 => decoy,
        Party = 53 => party,
        Overtime = 54 => overtime,
        Liar = 55 => liar,
        Radar = 56 => radar,
        Echo = 57 => echo,
    }
    "RAILS" 0x5ee6c8 {
        Zigzag = 58 => zigzag,
        UTurn = 59 => u_turn,
        Spiral = 60 => spiral,
        Loop = 61 => loop_the_loop,
        Elbow = 62 => elbow,
        Maze = 65 => maze,
        Shapeshift = 63 => shapeshift,
        Snake = 64 => snake,
        Crossfire = 72 => crossfire,
    }
    "PLAYFIELD" 0xff5fa2 {
        Mirror = 66 => mirror,
        Tilt = 67 => tilt,
        Spin = 68 => spin,
        Mania = 69 => mania,
        BarrelRoll = 70 => barrel_roll,
        FlipFlop = 71 => flip_flop,
        Crumble = 75 => crumble,
        Portal = 76 => portal,
        Multiverse = 77 => multiverse,
    }
    removed {
        AllBig = 24 => all_big,
        Blackout = 48 => blackout,
        Memory = 51 => memory,
        Shatter = 73 => shatter,
        Cracked = 74 => cracked,
        Drop = 32 => drop,
    }
}

mod pipeline;
pub(crate) use pipeline::SpeedBake;
use pipeline::{MapHook, ModRule, ScalarHook, ScrollTime};
pub use pipeline::{ModPipeline, ScrollCurve};

use Mod::*;

const COUNT: usize = REGISTRY.len();

pub const ALL: [Mod; COUNT] = {
    let mut all = [Mod::Easy; COUNT];
    let mut set = [false; COUNT];
    let mut i = 0;
    while i < COUNT {
        let m = REGISTRY[i].0;
        assert!(
            (m as usize) < COUNT,
            "mods are numbered from 0 without gaps"
        );
        assert!(!set[m as usize], "two mods share a number");
        set[m as usize] = true;
        all[m as usize] = m;
        i += 1;
    }
    all
};

const DEFS: [&ModDef; COUNT] = {
    let mut defs = [&ModDef::DEFAULT; COUNT];
    let mut i = 0;
    while i < COUNT {
        defs[REGISTRY[i].0 as usize] = REGISTRY[i].1;
        i += 1;
    }
    defs
};

macro_rules! mask {
    ($def:ident => $test:expr) => {{
        let mut bits = 0u128;
        let mut i = 0;
        while i < COUNT {
            let $def = DEFS[i];
            if $test {
                bits |= 1 << i;
            }
            i += 1;
        }
        bits
    }};
}

const LOBBY_WIDE: u128 = mask!(d => d.lobby_wide);
const DEFENSE_BANNED: u128 = mask!(d => !d.in_defense);
const REWORK: u128 = mask!(d => d.in_rework);
const REMOVED_BITS: u128 = {
    let mut bits = 0u128;
    let mut i = 0;
    while i < REMOVED.len() {
        bits |= 1 << (REMOVED[i] as u8);
        i += 1;
    }
    bits
};

struct ModDef {
    acronym: &'static str,
    name: &'static str,
    description: &'static str,
    multiplier: f64,
    shuffle_cost: Option<i32>,
    // Must be symmetric: every listed conflict must list this mod back.
    conflicts: &'static [Mod],
    obscures: bool,
    lobby_wide: bool,
    in_defense: bool,
    in_rework: bool,
    setup_tab: Option<u8>,
    rate_override: Option<(f64, bool)>,
    wind_factor: Option<f64>,
    od_override: bool,
    od_hook: Option<ScalarHook>,
    hp_hook: Option<ScalarHook>,
    scroll_mult: Option<f64>,
    unranked: bool,
    rules: u64,
    map_hooks: u32,
    speed_bake: u32,
    scroll_time: u8,
    scroll_curve: Option<ScrollCurve>,
    rail_shape: Option<crate::sim::RailShape>,
}

impl ModDef {
    const DEFAULT: ModDef = ModDef {
        acronym: "",
        name: "",
        description: "",
        multiplier: 1.0,
        shuffle_cost: Some(1),
        conflicts: &[],
        obscures: false,
        lobby_wide: false,
        in_defense: true,
        in_rework: false,
        setup_tab: None,
        rate_override: None,
        wind_factor: None,
        od_override: false,
        od_hook: None,
        hp_hook: None,
        scroll_mult: None,
        unranked: false,
        rules: 0,
        map_hooks: 0,
        speed_bake: 0,
        scroll_time: 0,
        scroll_curve: None,
        rail_shape: None,
    };
}

/// How Half picks the notes it takes off.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum HalfRule {
    /// Off each stream, its finest subdivision (see `half_keeps`).
    #[default]
    OnTheBeat,
    /// Every other note, plays of pp version 1 and before, replay version 3 and before.
    EveryOther,
}

impl HalfRule {
    /// The rule of a play sent with `pp_version` (`online::PP_VERSION`).
    pub fn of_pp_version(pp_version: u32) -> HalfRule {
        if pp_version >= 2 {
            HalfRule::OnTheBeat
        } else {
            HalfRule::EveryOther
        }
    }
}

const GRID_TOLERANCE: f64 = 3.0;
const ALWAYS_THINNED: f64 = 100.0;

/// Which of the notes at `times` (ascending; dons and kats) Half keeps. `beat_at`: the beat a
/// time is in, as where it starts and its length.
///
/// A stream (notes evenly spaced under a beat apart) keeps the notes on the grid twice as coarse:
/// 1/4 becomes 1/2, 1/2 becomes 1/1, 1/6 becomes 1/3. Where that isn't a grid (1/3), it goes to
/// the beat; a stream off the beat keeps every other note. Notes a beat or more apart all stay,
/// so what's left is still on the music.
pub fn half_keeps(times: &[f64], rule: HalfRule, beat_at: &dyn Fn(f64) -> (f64, f64)) -> Vec<bool> {
    if rule == HalfRule::EveryOther {
        return (0..times.len()).map(|k| k % 2 == 0).collect();
    }
    let mut keep = vec![true; times.len()];
    let gap = |k: usize| times[k + 1] - times[k];
    let mut start = 0;
    while start + 1 < times.len() {
        let spacing = gap(start);
        let mut end = start + 1;
        while end + 1 < times.len()
            && (gap(end) - spacing).abs() <= GRID_TOLERANCE.max(spacing * 0.08)
        {
            end += 1;
        }
        let (origin, beat) = beat_at(times[start]);
        let steps = (beat / spacing).round() as i64;
        if spacing < beat * 0.98 || spacing < ALWAYS_THINNED {
            let step = beat / steps.max(1) as f64;
            let places: Option<Vec<i64>> = times[start..=end]
                .iter()
                .map(|t| {
                    let place = (t - origin) / step;
                    (steps >= 2
                        && step > GRID_TOLERANCE * 2.0
                        && (place - place.round()).abs() * step <= GRID_TOLERANCE)
                        .then_some(place.round() as i64)
                })
                .collect();
            for k in start..=end {
                keep[k] &= match &places {
                    Some(p) if steps % 2 == 0 => p[k - start].rem_euclid(2) == 0,
                    Some(p) => p[k - start].rem_euclid(steps) == 0,
                    None => (k - start) % 2 == 0,
                };
            }
        }
        // The note between two streams belongs to both.
        start = end;
    }
    keep
}

pub fn customizable(mods: Mods) -> Vec<Mod> {
    let mut tabs: Vec<(u8, Mod)> = mods
        .iter()
        .filter_map(|m| m.def().setup_tab.map(|tab| (tab, m)))
        .collect();
    tabs.sort_by_key(|&(tab, _)| tab);
    tabs.into_iter().map(|(_, m)| m).collect()
}

/// Mod select keyboard navigation: the mod `dx` columns and `dy` rows from `index` (into `ALL`).
pub fn step(index: usize, dx: i32, dy: i32) -> usize {
    let m = ALL[index.min(ALL.len() - 1)];
    let (col, row) = GROUPS
        .iter()
        .enumerate()
        .find_map(|(c, g)| g.2.iter().position(|&x| x == m).map(|r| (c, r)))
        .unwrap_or((0, 0));
    let col = (col as i32 + dx).rem_euclid(GROUPS.len() as i32) as usize;
    let list = GROUPS[col].2;
    let row = (row as i32 + dy).clamp(0, list.len() as i32 - 1) as usize;
    ALL.iter().position(|&x| x == list[row]).unwrap_or(0)
}

impl Mod {
    #[inline]
    fn def(self) -> &'static ModDef {
        DEFS[self as usize]
    }

    pub fn acronym(self) -> &'static str {
        self.def().acronym
    }

    pub fn name(self) -> &'static str {
        self.def().name
    }

    pub fn description(self) -> &'static str {
        self.def().description
    }

    pub fn multiplier(self) -> f64 {
        self.def().multiplier
    }

    fn conflicts(self) -> &'static [Mod] {
        self.def().conflicts
    }

    fn shuffle_cost(self) -> Option<i32> {
        self.def().shuffle_cost
    }

    fn obscures(self) -> bool {
        self.def().obscures
    }

    fn moves_notes(self) -> bool {
        GROUPS
            .iter()
            .filter(|g| ["SCROLL", "SV LAB", "RAILS", "PLAYFIELD"].contains(&g.0))
            .any(|g| g.2.contains(&self))
    }

    #[inline]
    fn bit(self) -> u128 {
        1 << self as u8
    }

    pub fn from_acronym(s: &str) -> Option<Mod> {
        ALL.iter()
            .copied()
            .find(|m| m.acronym().eq_ignore_ascii_case(s.trim()))
    }

    /// A lobby's host picks it for everyone (it changes the song's speed).
    pub fn shared(self) -> bool {
        self.def().lobby_wide
    }

    /// Whether it can be on in a Defense match (`ModDef::in_defense`).
    pub fn defense_ok(self) -> bool {
        self.def().in_defense
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mods(u128);

impl Mods {
    pub const NONE: Mods = Mods(0);

    /// The mods everyone in a lobby plays with (the host's): the speed's.
    pub fn shared(self) -> Mods {
        Mods(self.0 & LOBBY_WIDE)
    }

    /// The rest: each player's own in a lobby. OD Override too: a play with it isn't saved
    /// (see `unranked`), and the room lists it with the player's mods.
    pub fn free(self) -> Mods {
        Mods(self.0 & !self.shared().0)
    }

    /// What the host's mods make of the lobby's match: in an ordinary one just the speed's (the
    /// others are each player's own); with `host_picks` (the host took the mods for everyone)
    /// all of them but Autoplay. In Defense all of them but the ones a team can't have, for
    /// everyone, so the whole team plays the same notes. With the Maze lane on, Maze is one
    /// of them and any other rail it clashes with is dropped.
    pub fn lobby(self, defense: Option<crate::defense::Defense>, host_picks: bool) -> Mods {
        let Some(d) = defense else {
            return if host_picks {
                Mods(self.0 & !Mod::Autoplay.bit())
            } else {
                self.shared()
            };
        };
        let mut out = Mods(self.0 & !DEFENSE_BANNED);
        if d.maze && !out.has(Mod::Maze) {
            out.toggle(Mod::Maze);
        }
        out
    }

    #[inline]
    pub fn has(self, m: Mod) -> bool {
        self.0 & m.bit() != 0
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub fn iter(self) -> impl Iterator<Item = Mod> {
        ALL.into_iter().filter(move |&m| self.has(m))
    }

    /// Whether selecting `m` would switch off an active mod. Active mods stay highlighted.
    pub fn incompatible(self, m: Mod) -> bool {
        !self.has(m) && m.conflicts().iter().any(|&c| self.has(c))
    }

    /// Turns `m` on (switching off what it conflicts with) or off.
    pub fn toggle(&mut self, m: Mod) {
        if self.has(m) {
            self.0 &= !m.bit();
        } else {
            for &c in m.conflicts() {
                self.0 &= !c.bit();
            }
            self.0 |= m.bit();
        }
    }

    /// `self` with `extra`'s mods added, but not those that clash with one of `self`'s (a
    /// Multiverse universe's mods on top of the play's).
    #[inline]
    pub fn plus(self, extra: Mods) -> Mods {
        let mut out = self;
        for m in extra.iter() {
            if !m.conflicts().iter().any(|&c| self.has(c)) {
                out.0 |= m.bit();
            }
        }
        out
    }

    /// From "HD,HR" (unknown acronyms are skipped, conflicts resolved in order).
    pub fn parse(s: &str) -> Mods {
        let mut out = Mods::NONE;
        for m in s.split([',', ' ']).filter_map(Mod::from_acronym) {
            if !out.has(m) {
                out.toggle(m);
            }
        }
        out
    }

    /// Just a set of mods, conflicting ones too (the favourites): "HD,HR,EZ".
    pub fn parse_set(s: &str) -> Mods {
        Mods(
            s.split([',', ' '])
                .filter_map(Mod::from_acronym)
                .fold(0, |bits, m| bits | m.bit()),
        )
    }

    /// `self` with `m` added or taken out, conflicts or not.
    pub fn flip(self, m: Mod) -> Mods {
        Mods(self.0 ^ m.bit())
    }

    pub fn from_list(list: &[String]) -> Mods {
        Mods::parse(&list.join(","))
    }

    pub fn list(self) -> Vec<String> {
        self.iter().map(|m| m.acronym().to_string()).collect()
    }

    /// A random set of two to five mods that stays playable (R in the mod select): they add up to
    /// a difficulty of 3-6 (`shuffle_cost`, so an easier mod makes room for more), come from
    /// different mod select columns, at most one hides notes and at most three move them. A heavy
    /// set gets No Fail on top. `seed` picks the set.
    pub fn shuffle(seed: u64) -> Mods {
        let mut rng = seed | 1;
        let mut next = |n: usize| {
            rng ^= rng >> 12;
            rng ^= rng << 25;
            rng ^= rng >> 27;
            (rng.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % n
        };
        let budget = 3 + next(4) as i32;
        let want = 2 + next(4);
        let mut columns: Vec<usize> = (0..GROUPS.len()).collect();
        for i in (1..columns.len()).rev() {
            columns.swap(i, next(i + 1));
        }
        let (mut out, mut cost, mut count) = (Mods::NONE, 0, 0);
        for g in columns {
            if count == want || (g == 0 && next(2) == 0) {
                continue;
            }
            let fits: Vec<Mod> = GROUPS[g]
                .2
                .iter()
                .copied()
                .filter(|&m| {
                    let Some(c) = m.shuffle_cost() else {
                        return false;
                    };
                    m != NoFail
                        && cost + c <= budget
                        && !m.conflicts().iter().any(|&x| out.has(x))
                        && !(m.obscures() && out.iter().any(Mod::obscures))
                        && !(m.moves_notes() && out.iter().filter(|x| x.moves_notes()).count() >= 3)
                })
                .collect();
            if fits.is_empty() {
                continue;
            }
            let m = fits[next(fits.len())];
            out.toggle(m);
            cost += m.shuffle_cost().unwrap_or(0);
            count += 1;
        }
        if cost >= 5 {
            out.toggle(NoFail);
        }
        out
    }

    pub fn to_config(self) -> String {
        self.list().join(",")
    }

    pub fn label(self) -> String {
        self.iter().map(|m| m.acronym()).collect()
    }

    pub fn multiplier(self) -> f64 {
        self.iter().map(|m| m.multiplier()).product()
    }

    #[inline]
    pub fn pipeline(self) -> ModPipeline {
        ModPipeline::build(self)
    }

    /// Speed and pitch the mod forces: DT/NC 1.5x, HT/DC 0.75x (keep pitch or not).
    #[inline]
    pub fn rate_override(self) -> Option<(f64, bool)> {
        ModPipeline::rate_override_for(self)
    }

    /// The speed a play runs at, from the selected speed (`rate`, `keep_pitch`) and the mods.
    #[inline]
    pub fn speed(self, rate: f64, keep_pitch: bool) -> (f64, bool) {
        self.rate_override().unwrap_or((rate, keep_pitch))
    }

    /// Wind Up / Down: the factor the speed reaches by the last note.
    #[inline]
    pub fn wind(self) -> Option<f64> {
        ModPipeline::wind_for(self)
    }

    /// OD after EZ / HR / Precise, or OD Override's default instead of all of them
    /// (`od_with` for the one a player picked).
    #[inline]
    pub fn od(self, od: f64) -> f64 {
        self.od_with(od, crate::od_override::DEFAULT)
    }

    /// OD after EZ / HR / Precise, or `override_od` for OD Override instead of all of them.
    #[inline]
    pub fn od_with(self, od: f64, override_od: f64) -> f64 {
        ModPipeline::od_with_for(self, od, override_od)
    }

    /// HP drain after EZ / HR.
    #[inline]
    pub fn hp(self, hp: f64) -> f64 {
        ModPipeline::hp_for(self, hp)
    }

    /// Scroll speed factor of EZ / HR (osu!lazer's taiko slider multipliers).
    #[inline]
    pub fn scroll(self) -> f64 {
        ModPipeline::scroll_mult_for(self)
    }

    /// Mods that make a play's score not count (no local score, replay or leaderboard row).
    /// Relax counts, on boards and a pp total of its own (`relax`). OD Override's value isn't in
    /// the mods, so a saved play couldn't be judged again, and OD 0 would be free accuracy.
    #[inline]
    pub fn unranked(self) -> bool {
        self.0 & pipeline::UNRANKED_MASK != 0
    }

    /// Whether a play gets no pp while some of its mods are being reworked (`ModDef::in_rework`).
    /// Unlike `unranked`, it is still saved and sent.
    pub fn in_rework(self) -> bool {
        self.0 & REWORK != 0
    }

    /// The mods without those taken out of the game (`REMOVED`): what a player can still pick.
    pub fn playable(self) -> Mods {
        Mods(self.0 & !REMOVED_BITS)
    }

    /// Whether a play goes on the Relax boards instead of the usual ones.
    #[inline]
    pub fn relax(self) -> bool {
        ModPipeline::relax_for(self)
    }
}

/// How map time relates to song (track) time: `r0` map ms per ms until map time `m0`, then
/// changing linearly to `r1` at `m1`, `r1` after. A constant speed has `r0 == r1`. Wind Up/Down
/// ramp it from the first note to the last; everything else plays at one speed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speed {
    pub r0: f64,
    pub r1: f64,
    pub m0: f64,
    pub m1: f64,
}

impl Speed {
    pub fn constant(rate: f64) -> Speed {
        Speed {
            r0: rate,
            r1: rate,
            m0: 0.0,
            m1: 0.0,
        }
    }

    /// For a play of `mods` at base `rate` whose notes run from `first` to `last` (map ms).
    #[inline]
    pub fn for_play(mods: Mods, rate: f64, first: f64, last: f64) -> Speed {
        match mods.wind() {
            Some(f) if last > first => Speed {
                r0: rate,
                r1: rate * f,
                m0: first,
                m1: last,
            },
            _ => Speed::constant(rate),
        }
    }

    pub fn is_constant(&self) -> bool {
        self.r0 == self.r1 || self.m1 <= self.m0
    }

    fn slope(&self) -> f64 {
        (self.r1 - self.r0) / (self.m1 - self.m0)
    }

    /// Map ms per song ms at map time `m`.
    pub fn rate_at(&self, m: f64) -> f64 {
        if self.is_constant() || m <= self.m0 {
            self.r0
        } else if m >= self.m1 {
            self.r1
        } else {
            self.r0 + self.slope() * (m - self.m0)
        }
    }

    /// Song ms at map ms `m`.
    pub fn track(&self, m: f64) -> f64 {
        if self.is_constant() || m <= self.m0 {
            return m / self.r0;
        }
        let ramp_end = m.min(self.m1);
        // Within the ramp the speed is linear in map time: ∫ dm / r(m) = ln(r(m) / r0) / slope.
        let ramp = (self.rate_at(ramp_end) / self.r0).ln() / self.slope();
        self.m0 / self.r0 + ramp + (m - ramp_end).max(0.0) / self.r1
    }

    /// Map ms at song ms `t` (the inverse of `track`).
    #[inline]
    pub fn map(&self, t: f64) -> f64 {
        let t0 = self.m0 / self.r0;
        if self.is_constant() || t <= t0 {
            return t * self.r0;
        }
        let t1 = self.track(self.m1);
        if t >= t1 {
            return self.m1 + (t - t1) * self.r1;
        }
        let s = self.slope();
        self.m0 + self.r0 * ((s * (t - t0)).exp() - 1.0) / s
    }
}

pub const MAX_PRESETS: usize = 9;

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub mods: Mods,
    pub rate: f64,
}

impl Preset {
    /// What a preset is called until the player names it: its mods and speed, "HDHR 1.20x".
    pub fn auto_name(mods: Mods, rate: f64) -> String {
        let speed = ((rate - 1.0).abs() > 1e-6).then(|| format!("{rate:.2}x"));
        let label = Some(mods.label()).filter(|l| !l.is_empty());
        match [label, speed].into_iter().flatten().collect::<Vec<_>>() {
            parts if parts.is_empty() => "No mod".to_string(),
            parts => parts.join(" "),
        }
    }

    /// The config's "1.2|HD,HR|name" (the name last: it may hold anything).
    pub fn parse(s: &str) -> Option<Preset> {
        let mut f = s.splitn(3, '|');
        let rate: f64 = f.next()?.trim().parse().ok()?;
        let mods = Mods::parse(f.next()?);
        let name = f.next()?.trim().to_string();
        (rate.is_finite() && !name.is_empty()).then_some(Preset { name, mods, rate })
    }

    pub fn format(&self) -> String {
        format!("{}|{}|{}", self.rate, self.mods.to_config(), self.name)
    }

    pub fn summary(&self) -> String {
        let mut parts: Vec<String> = self
            .mods
            .iter()
            .map(|m| format!("{} {}", m.acronym(), m.name()))
            .collect();
        if parts.is_empty() {
            parts.push("no mods".into());
        }
        if (self.rate - 1.0).abs() > 1e-6 {
            parts.push(format!("speed {:.2}x", self.rate));
        }
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_mod_s_bit_is_its_place_in_the_list() {
        use super::{ALL, Mods};
        let mut seen = 0u128;
        for (i, &m) in ALL.iter().enumerate() {
            assert_eq!(m.bit(), 1 << i, "{m:?}");
            assert_eq!(seen & m.bit(), 0, "{m:?} shares a bit");
            seen |= m.bit();
            assert!(Mods::default().flip(m).has(m), "{m:?}");
        }
    }

    #[test]
    fn mod_numbers_never_change() {
        let by_number: Vec<&str> = super::ALL.iter().map(|m| m.acronym()).collect();
        assert_eq!(
            by_number.concat(),
            "EZNFHTDCHANBHRSDPFAHDTNCHDFLPRGNRXATSWRDCSALWUWDABACBRWVPUSTCHCCDRGBRLASHSEVSLSGLFPNMCLGMWSRSUBLBOSPCLMMDYPYOTLIRAECZZUTSILPEBSSSKMZMRTLSNMNBAFFXFSHCKCRPTMVTCOV"
        );
    }

    #[test]
    fn presets_keep_their_mods_speed_and_name_through_the_config() {
        use super::{Mods, Preset};
        let p = Preset {
            name: "85 acc | fail".into(),
            mods: Mods::parse("HD,HR,PF"),
            rate: 1.24,
        };
        assert_eq!(Preset::parse(&p.format()), Some(p.clone()));
        assert_eq!(
            Preset::auto_name(p.mods, p.rate),
            format!("{} 1.24x", p.mods.label())
        );
        assert_eq!(Preset::auto_name(Mods::NONE, 1.0), "No mod");
        assert_eq!(Preset::auto_name(Mods::NONE, 0.9), "0.90x");
        assert!(p.summary().contains("speed 1.24x"));
        assert_eq!(Preset::parse("x|HD|a"), None);
        assert_eq!(Preset::parse("1|HD|  "), None);
    }

    use super::*;

    fn kept(beats: &[f64]) -> Vec<f64> {
        let times: Vec<f64> = beats.iter().map(|b| (b * 500.0_f64).round()).collect();
        let keep = half_keeps(&times, HalfRule::OnTheBeat, &|_| (0.0, 500.0));
        beats
            .iter()
            .zip(keep)
            .filter(|(_, k)| *k)
            .map(|(b, _)| *b)
            .collect()
    }

    #[test]
    fn half_takes_the_finest_division_off_a_stream() {
        let quarters: Vec<f64> = (0..=8).map(|k| k as f64 / 4.0).collect();
        assert_eq!(kept(&quarters), [0.0, 0.5, 1.0, 1.5, 2.0]);
        let halves: Vec<f64> = (0..=4).map(|k| k as f64 / 2.0).collect();
        assert_eq!(kept(&halves), [0.0, 1.0, 2.0]);
        let sixths: Vec<f64> = (0..=6).map(|k| k as f64 / 6.0).collect();
        let thirds: Vec<f64> = (0..=3).map(|k| k as f64 * 2.0 / 6.0).collect();
        assert_eq!(kept(&sixths), thirds);
        assert_eq!(kept(&[0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0]), [0.0, 1.0]);
        let odd: Vec<f64> = (0..=4)
            .map(|k| 1.0 + k as f64 / 4.0)
            .chain([3.0, 3.25, 3.5])
            .collect();
        assert_eq!(kept(&odd), [1.0, 1.5, 2.0, 3.0, 3.5]);
    }

    #[test]
    fn half_leaves_notes_a_beat_apart_alone() {
        assert_eq!(kept(&[0.0, 1.0, 2.0, 3.0, 5.0]), [0.0, 1.0, 2.0, 3.0, 5.0]);
        assert_eq!(kept(&[0.25, 0.75, 1.25, 1.75]), [0.25, 1.25]);
    }

    #[test]
    fn half_thins_a_stream_with_no_grid_to_go_by() {
        let times: Vec<f64> = (0..100).map(|k| k as f64).collect();
        let keep = half_keeps(&times, HalfRule::OnTheBeat, &|_| (0.0, 60.0));
        assert_eq!(keep.iter().filter(|k| **k).count(), 50);
        let times: Vec<f64> = (0..100).map(|k| k as f64 * 30.0).collect();
        let keep = half_keeps(&times, HalfRule::OnTheBeat, &|_| (0.0, 30.0));
        assert_eq!(keep.iter().filter(|k| **k).count(), 50);
    }

    #[test]
    fn old_plays_keep_every_other_note() {
        let times = [0.0, 100.0, 300.0, 500.0, 700.0];
        assert_eq!(
            half_keeps(&times, HalfRule::EveryOther, &|_| (0.0, 500.0)),
            [true, false, true, false, true]
        );
        assert_eq!(HalfRule::of_pp_version(1), HalfRule::EveryOther);
    }

    #[test]
    fn lobbies_share_the_speed_and_leave_the_rest_to_each_player() {
        let host = Mods::parse("DT,HD,HR");
        assert_eq!(host.shared(), Mods::parse("DT"));
        assert_eq!(host.free(), Mods::parse("HD,HR"));
        let mine = Mods::parse("HT,EZ,FL");
        assert_eq!(host.shared().plus(mine.free()), Mods::parse("DT,EZ,FL"));
        assert!(
            Mod::WindUp.shared()
                && Mod::Nightcore.shared()
                && !Mod::Hidden.shared()
                && !Mod::Random.shared()
        );
    }

    #[test]
    fn acronyms_are_two_letters_for_a_label_to_be_read_back() {
        for m in ALL {
            assert_eq!(m.acronym().len(), 2, "{}", m.acronym());
        }
    }

    #[test]
    fn only_autoplay_keeps_a_play_off_the_boards() {
        assert!(Mods::parse("AT").unranked());
        assert!(Mods::parse("OV").unranked());
        assert!(!Mods::parse("RX").unranked());
        assert!(Mods::parse("RX").relax());
        assert!(!Mods::parse("HD").relax());
    }

    #[test]
    fn multipliers_follow_how_hard_a_mod_is() {
        for m in ALL {
            let x = m.multiplier();
            let ok = match m.shuffle_cost() {
                Some(c) if c < 0 => x < 1.0,
                Some(0) => x <= 1.0,
                Some(1) => (1.0..=1.1).contains(&x),
                Some(2) => (1.04..=1.12).contains(&x),
                Some(_) => x >= 1.1,
                None => true,
            };
            assert!(
                ok,
                "{}: x{x} for a shuffle cost of {:?}",
                m.name(),
                m.shuffle_cost()
            );
        }
        let set = Mods::parse("CH,EV,SS,SU,ST");
        assert!(
            (1.3..1.5).contains(&set.multiplier()),
            "{}",
            set.multiplier()
        );
    }

    #[test]
    fn favourites_keep_conflicting_mods_and_round_trip() {
        let favs = Mods::NONE
            .flip(Mod::Easy)
            .flip(Mod::HardRock)
            .flip(Mod::Hidden);
        assert!(favs.has(Mod::Easy) && favs.has(Mod::HardRock));
        assert_eq!(Mods::parse_set(&favs.to_config()), favs);
        assert!(!favs.flip(Mod::Hidden).has(Mod::Hidden));
        assert_eq!(customizable(Mods::parse("SS")), [Mod::Shapeshift]);
        assert!(customizable(Mods::parse("HD")).is_empty());
    }

    #[test]
    fn acronyms_are_unique_and_parse_back() {
        for (i, a) in ALL.iter().enumerate() {
            for b in &ALL[i + 1..] {
                assert_ne!(a.acronym(), b.acronym());
            }
            assert_eq!(Mod::from_acronym(a.acronym()), Some(*a));
        }
        let m = Mods::parse("hd, HR,xx");
        assert!(m.has(Hidden) && m.has(HardRock));
        assert_eq!(Mods::parse(&m.to_config()), m);
        let columns: Vec<Mod> = GROUPS.iter().flat_map(|g| g.2.iter().copied()).collect();
        assert_eq!(columns.len() + REMOVED.len(), ALL.len());
        assert!(REMOVED.iter().all(|m| !columns.contains(m)));
    }

    #[test]
    fn conflicts_go_both_ways_and_descriptions_fit_the_mod_select() {
        for m in ALL {
            for &c in m.conflicts() {
                assert!(
                    c == m || c.conflicts().contains(&m),
                    "{} -> {}",
                    m.acronym(),
                    c.acronym()
                );
            }
        }
    }

    #[test]
    fn incompatible_hints_match_what_toggling_removes() {
        for active in ALL {
            let selected = Mods::NONE.flip(active);
            assert!(!selected.incompatible(active));
            for candidate in ALL {
                if candidate == active {
                    continue;
                }
                let mut next = selected;
                next.toggle(candidate);
                assert_eq!(
                    selected.incompatible(candidate),
                    !next.has(active),
                    "{} -> {}",
                    active.acronym(),
                    candidate.acronym()
                );
                assert!(next.has(candidate));
            }
        }
        assert_eq!(customizable(Mods::parse("RD")), [Mod::Random]);
    }

    #[test]
    fn conflicts_switch_each_other_off() {
        let mut m = Mods::parse("EZ,DT");
        m.toggle(HardRock);
        assert!(m.has(HardRock) && !m.has(Easy));
        m.toggle(HalfTime);
        assert!(m.has(HalfTime) && !m.has(DoubleTime));
        assert_eq!(m.speed(1.2, true), (0.75, true));
        assert_eq!(Mods::parse("DT").speed(2.0, true), (1.5, true));
        assert_eq!(Mods::parse("NC").speed(1.2, true), (1.5, false));
        m.toggle(WindUp);
        assert!(!m.has(HalfTime) && m.wind() == Some(1.5));
        assert!((Mods::parse("HD,HR").multiplier() - 1.06 * 1.06).abs() < 1e-9);
    }

    #[test]
    fn shuffles_stay_playable() {
        let mut seen = Mods::NONE;
        for seed in 0..5000u64 {
            let m = Mods::shuffle(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let picked: Vec<Mod> = m.iter().filter(|&x| x != NoFail).collect();
            assert!((2..=5).contains(&picked.len()), "{}", m.to_config());
            let cost: i32 = picked.iter().map(|x| x.shuffle_cost().unwrap()).sum();
            assert!(cost <= 6, "{}", m.to_config());
            assert_eq!(m.has(NoFail), cost >= 5, "{}", m.to_config());
            assert!(
                picked.iter().filter(|x| x.obscures()).count() <= 1,
                "{}",
                m.to_config()
            );
            assert!(
                picked.iter().filter(|x| x.moves_notes()).count() <= 3,
                "{}",
                m.to_config()
            );
            for g in GROUPS {
                assert!(
                    picked.iter().filter(|x| g.2.contains(x)).count() <= 1,
                    "{}",
                    m.to_config()
                );
            }
            for x in m.iter() {
                assert!(
                    !x.conflicts().iter().any(|&c| c != x && m.has(c)),
                    "{}",
                    m.to_config()
                );
            }
            seen = Mods(seen.0 | m.0);
        }
        for x in ALL {
            let can = x.shuffle_cost().is_some() && !REMOVED.contains(&x);
            assert_eq!(seen.has(x), can, "{}", x.name());
        }
    }

    #[test]
    fn speed_map_is_invertible_and_ramps() {
        let s = Speed::for_play(Mods::parse("WU"), 1.0, 1000.0, 61_000.0);
        assert_eq!(s.rate_at(0.0), 1.0);
        assert!((s.rate_at(31_000.0) - 1.25).abs() < 1e-9);
        assert_eq!(s.rate_at(90_000.0), 1.5);
        for m in [-2000.0, 0.0, 999.0, 5000.0, 30_000.0, 60_999.0, 80_000.0] {
            assert!((s.map(s.track(m)) - m).abs() < 1e-6, "map(track({m}))");
        }
        assert!((s.track(61_000.0) - s.track(1000.0) - 48_655.8).abs() < 1.0);
        let c = Speed::constant(1.5);
        assert_eq!(c.track(1500.0), 1000.0);
        assert_eq!(c.map(1000.0), 1500.0);
    }

    #[test]
    fn a_lobby_plays_the_hosts_speed_and_in_defense_all_of_their_mods_but_banned_ones() {
        use crate::defense::Defense;
        let host = Mods::parse("DT,HD,HR,AT,SD,ZZ");
        assert_eq!(
            host.lobby(None, false),
            Mods::parse("DT"),
            "ordinary: the speed's"
        );
        assert_eq!(
            host.lobby(None, true),
            Mods::parse("DT,HD,HR,SD,ZZ"),
            "the host's for everyone: all but Autoplay"
        );
        let lane = host.lobby(Some(Defense::DEFAULT), false);
        assert_eq!(host.lobby(Some(Defense::DEFAULT), true), lane);
        for m in [Mod::DoubleTime, Mod::Hidden, Mod::HardRock, Mod::Maze] {
            assert!(lane.has(m), "{} stays", m.acronym());
        }
        for m in [Mod::Autoplay, Mod::SuddenDeath, Mod::Zigzag] {
            assert!(
                !lane.has(m),
                "{} goes (a banned mod, or a rail Maze replaces)",
                m.acronym()
            );
        }
        let own = host.lobby(
            Some(Defense {
                maze: false,
                ..Defense::DEFAULT
            }),
            false,
        );
        assert!(
            own.has(Mod::Zigzag) && !own.has(Mod::Maze),
            "without the Maze lane the rail stays"
        );
        let banned: Vec<Mod> = ALL.into_iter().filter(|m| !m.defense_ok()).collect();
        assert_eq!(
            banned,
            [
                Mod::NoFail,
                Mod::SuddenDeath,
                Mod::Perfect,
                Mod::ActiveHealth,
                Mod::Relax,
                Mod::Autoplay,
                Mod::OdOverride
            ]
        );
        assert_eq!(
            lane.0 & DEFENSE_BANNED,
            0,
            "a Defense lobby drops the banned mods"
        );
    }

    #[test]
    fn od_override_replaces_the_od_and_is_a_players_own_in_lobbies() {
        let m = Mods::parse("OV");
        assert_eq!(m.od_with(3.0, 17.5), 17.5);
        assert_eq!(Mods::parse("OV,HR,PR").od_with(3.0, 17.5), 17.5);
        assert_eq!(Mods::parse("OV,EZ").od_with(3.0, 17.5), 17.5);
        assert!(m.free().has(Mod::OdOverride) && !m.shared().has(Mod::OdOverride));
        assert!(m.unranked() && Mods::parse("OV,HD").free().unranked());
        assert!(!Mod::OdOverride.defense_ok());
        assert_eq!(m.multiplier(), 1.0);
        assert!((0..5000).all(|seed| !Mods::shuffle(seed).has(Mod::OdOverride)));
        assert!(customizable(m).contains(&Mod::OdOverride));
        assert_eq!(ALL[ALL.len() - 1], Mod::OdOverride);
        assert_eq!(ALL[ALL.len() - 2], Mod::Tact);
    }
}
