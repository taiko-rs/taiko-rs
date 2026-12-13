use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use rosu_pp::Difficulty;
use rosu_pp::taiko::{TaikoGradualPerformance, TaikoScoreState};

use crate::mods::{Mod, Mods};

mod rules;
use rules::Hits;
pub use rules::{Bonus, bonus, rail_factor};

#[derive(Clone, Copy, Debug)]
pub struct Play {
    pub great: u32,
    pub ok: u32,
    pub miss: u32,
    pub max_combo: u32,
    /// Speed multiplier, DT/HT included.
    pub rate: f64,
    pub mods: Mods,
    /// Relative to 1.0 (passed to lazer `DifficultyAdjustTaiko`).
    pub scroll_speed: f64,
    pub seed: u64,
    pub half: crate::mods::HalfRule,
}

pub fn formula_mods(mods: Mods, scroll_speed: f64) -> rosu_pp::model::mods::GameMods {
    let bits: u32 = FORMULA.iter().filter(|f| mods.has(f.0)).map(|f| f.1).sum();
    if !scroll_speed.is_finite() || scroll_speed <= 0.0 || (scroll_speed - 1.0).abs() < 1e-6 {
        return bits.into();
    }
    use rosu_pp::model::mods::rosu_mods::generated_mods::DifficultyAdjustTaiko;
    use rosu_pp::model::mods::rosu_mods::{GameMod, GameMods};
    let mut lazer = GameMods::new();
    for (m, gm) in [
        (Mod::Easy, GameMod::EasyTaiko(Default::default())),
        (Mod::Hidden, GameMod::HiddenTaiko(Default::default())),
        (Mod::HardRock, GameMod::HardRockTaiko(Default::default())),
        (Mod::Relax, GameMod::RelaxTaiko(Default::default())),
        (
            Mod::Flashlight,
            GameMod::FlashlightTaiko(Default::default()),
        ),
    ] {
        if mods.has(m) {
            lazer.insert(gm);
        }
    }
    lazer.insert(GameMod::DifficultyAdjustTaiko(DifficultyAdjustTaiko {
        scroll_speed: Some(scroll_speed),
        ..Default::default()
    }));
    lazer.into()
}

const FORMULA: [(Mod, u32); 5] = [
    (Mod::Easy, 2),
    (Mod::Hidden, 8),
    (Mod::HardRock, 16),
    (Mod::Relax, 128),
    (Mod::Flashlight, 1024),
];
const NEUTRAL: [Mod; 9] = [
    Mod::NoFail,
    Mod::SuddenDeath,
    Mod::Perfect,
    Mod::ActiveHealth,
    Mod::DoubleTime,
    Mod::Nightcore,
    Mod::HalfTime,
    Mod::Daycore,
    Mod::Half,
];

/// The most a play's other mods can add to its pp: stacked up, a map learned by heart came to
/// five times what it's worth.
pub const MAX_CUSTOM_FACTOR: f64 = 1.5;

/// What the play's other mods (taiko.rs's own, and osu!'s that pp doesn't know) do to its pp:
/// their score multipliers, up to `MAX_CUSTOM_FACTOR`.
pub fn custom_factor(mods: Mods) -> f64 {
    mods.iter()
        .filter(|m| !FORMULA.iter().any(|f| f.0 == *m) && !NEUTRAL.contains(m))
        .map(|m| m.multiplier())
        .product::<f64>()
        .min(MAX_CUSTOM_FACTOR)
}

/// Whether plays with `mods` get pp at all: not Autoplay or OD Override, nor a mod being
/// reworked.
pub fn gives_pp(mods: Mods) -> bool {
    !mods.unranked() && !mods.in_rework()
}

/// The pp of a play on the map at `path`. None for Autoplay, a mod being reworked, or a map that
/// can't be read.
pub fn play_pp(map: &[u8], p: &Play) -> Option<f64> {
    breakdown(map, p).map(|b| b.pp)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breakdown {
    pub pp: f64,
    pub difficulty: f64,
    pub accuracy: f64,
    pub if_fc: f64,
    pub if_ss: f64,
    pub ss_difficulty: f64,
    pub ss_accuracy: f64,
    pub stars: f64,
    pub max_combo: u32,
}

pub fn breakdown(map: &[u8], p: &Play) -> Option<Breakdown> {
    prepare(map, p)?.breakdown(p)
}

pub struct Prepared {
    play: Play,
    bonus: Bonus,
    sheet: rules::Sheet,
    kept: Option<f64>,
    played_combo: Option<u32>,
}

/// Precomputes difficulty state for `p` (hit counts ignored); `None` when `gives_pp` is false or unparseable.
pub fn prepare(map: &[u8], p: &Play) -> Option<Prepared> {
    if !gives_pp(p.mods) {
        return None;
    }
    let bonus = bonus(p.mods);
    let merged = rules::unstacked(map);
    let (bytes, kept) = match &merged {
        Some((bytes, kept)) => (&bytes[..], Some(*kept)),
        None => (map, None),
    };
    let sheet = rules::Sheet::new(bytes, p, &bonus)?;
    let played_combo = match kept {
        Some(_) => {
            let map = crate::stars::load_played(map, p.mods, p.seed, p.half)?;
            Some(
                Difficulty::new()
                    .clock_rate(p.rate)
                    .calculate(&map)
                    .max_combo(),
            )
        }
        None => None,
    };
    Some(Prepared {
        play: *p,
        bonus,
        sheet,
        kept,
        played_combo,
    })
}

impl Prepared {
    /// Whether `p` is a play this was prepared for (everything but its counts).
    pub fn is_for(&self, p: &Play) -> bool {
        let q = &self.play;
        (q.mods, q.rate, q.scroll_speed, q.seed, q.half)
            == (p.mods, p.rate, p.scroll_speed, p.seed, p.half)
    }

    /// `p` must match what this was prepared for (`is_for(p)`).
    pub fn breakdown(&self, p: &Play) -> Option<Breakdown> {
        debug_assert!(self.is_for(p));
        let play = match self.kept {
            Some(kept) => rules::scaled(*p, kept),
            None => *p,
        };
        let hits = Hits::Counts {
            great: play.great,
            ok: play.ok,
            miss: play.miss,
            combo: play.max_combo,
        };
        let full_combo = Hits::FullCombo {
            great: play.great,
            ok: play.ok,
            miss: play.miss,
        };
        let both = self.sheet.parts(&[hits, full_combo])?;
        let (parts, stars, combo) = both[0];
        let fc = both[1].0;
        let max_combo = self.played_combo.unwrap_or(combo);
        let k = self.bonus.factor;
        Some(Breakdown {
            pp: (parts[0] + parts[1]) * k,
            difficulty: parts[0] * k,
            accuracy: parts[1] * k,
            if_fc: (fc[0] + fc[1]) * k,
            if_ss: (parts[2] + parts[3]) * k,
            ss_difficulty: parts[2] * k,
            ss_accuracy: parts[3] * k,
            stars,
            max_combo,
        })
    }
}

pub const POTENTIAL: [f64; 3] = [100.0, 99.0, 98.0];

/// Full-combo pp at `POTENTIAL` accuracies (`100`, `99`, `98`), or `None` if unranked/reworked.
pub fn potential(map: &[u8], rate: f64, mods: Mods, scroll_speed: f64) -> Option<[f64; 3]> {
    if !gives_pp(mods) {
        return None;
    }
    let b = bonus(mods);
    let play = Play {
        great: 0,
        ok: 0,
        miss: 0,
        max_combo: 0,
        rate,
        mods,
        scroll_speed,
        seed: 0,
        half: Default::default(),
    };
    let merged = rules::unstacked(map);
    let bytes = merged.as_ref().map_or(map, |m| &m.0[..]);
    let mut out = [0.0; 3];
    let asked = POTENTIAL.map(Hits::Accuracy);
    for (pp, (parts, ..)) in out.iter_mut().zip(rules::parts(bytes, &play, &b, &asked)?) {
        *pp = (parts[0] + parts[1]) * b.factor;
    }
    Some(out)
}

type PotentialResult = (Option<[f64; 3]>, Option<f64>);

/// Background worker computing and caching `potential` and star rating; skips superseded requests.
pub struct Potentials {
    tx: Sender<(PotentialKey, PathBuf)>,
    rx: Receiver<(PotentialKey, Option<PotentialResult>)>,
    known: std::collections::HashMap<PotentialKey, PotentialResult>,
    waiting: usize,
}

type PotentialKey = (PathBuf, u32, String, u32);

impl Potentials {
    pub fn new(read: crate::ReadFile) -> Self {
        let (tx, jobs) = mpsc::channel::<(PotentialKey, PathBuf)>();
        let (done, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("pp-potential".into())
            .spawn(move || {
                while let Ok(mut job) = jobs.recv() {
                    // Coalesce queued selections so rapid scrolling only computes the latest.
                    while let Ok(newer) = jobs.try_recv() {
                        if done.send((job.0, None)).is_err() {
                            return;
                        }
                        job = newer;
                    }
                    let (key, path) = job;
                    let (rate, scroll) = (key.1 as f64 / 100.0, key.3 as f64 / 100.0);
                    let mods = Mods::parse_set(&key.2);
                    let res = std::panic::catch_unwind(|| {
                        read(&path).map(|map| {
                            let pp = potential(&map, rate, mods, scroll);
                            let stars = crate::stars::star_rating_for(&map, rate, mods, scroll);
                            (pp, stars)
                        })
                    })
                    .ok()
                    .flatten()
                    .unwrap_or((None, None));
                    if done.send((key, Some(res))).is_err() {
                        return;
                    }
                }
            })
            .expect("spawn pp worker");
        Potentials {
            tx,
            rx,
            known: std::collections::HashMap::new(),
            waiting: 0,
        }
    }
}

impl Potentials {
    pub fn get(
        &mut self,
        path: &Path,
        rate: f64,
        mods: Mods,
        scroll_speed: f64,
    ) -> Option<[f64; 3]> {
        self.get_with_stars(path, rate, mods, scroll_speed).0
    }

    pub fn get_with_stars(
        &mut self,
        path: &Path,
        rate: f64,
        mods: Mods,
        scroll_speed: f64,
    ) -> (Option<[f64; 3]>, Option<f64>) {
        let key = self.take_in(path, rate, mods, scroll_speed);
        match self.known.get(&key) {
            Some(res) => *res,
            None => {
                self.known.insert(key.clone(), (None, None));
                self.waiting += 1;
                let _ = self.tx.send((key, path.to_path_buf()));
                (None, None)
            }
        }
    }

    /// Reads the cache without scheduling work when absent.
    pub fn known(
        &mut self,
        path: &Path,
        rate: f64,
        mods: Mods,
        scroll_speed: f64,
    ) -> Option<[f64; 3]> {
        let key = self.take_in(path, rate, mods, scroll_speed);
        self.known.get(&key).and_then(|(pp, _)| *pp)
    }

    pub fn is_busy(&self) -> bool {
        self.waiting > 0
    }

    fn take_in(&mut self, path: &Path, rate: f64, mods: Mods, scroll_speed: f64) -> PotentialKey {
        while let Ok((key, res)) = self.rx.try_recv() {
            self.waiting = self.waiting.saturating_sub(1);
            match res {
                Some(res) => {
                    self.known.insert(key, res);
                }
                None => {
                    self.known.remove(&key);
                }
            }
        }
        (
            path.to_path_buf(),
            (rate * 100.0).round() as u32,
            mods.list().join(","),
            (scroll_speed * 100.0).round() as u32,
        )
    }
}

pub struct Live {
    tx: Sender<Counts>,
    rx: Receiver<(Counts, f64)>,
    sent: Counts,
    pp: Option<(Counts, f64)>,
    ended: bool,
}

type Counts = (u32, u32, u32, u32);

impl Live {
    /// Returns `None` if `gives_pp(mods)` is false. Approximates stacked notes unmerged and
    /// ignores Maze's SV gain cut, so live pp can differ slightly from final `breakdown`.
    pub fn start(
        path: PathBuf,
        read: crate::ReadFile,
        rate: f64,
        mods: Mods,
        scroll_speed: f64,
        seed: u64,
        half_rule: crate::mods::HalfRule,
    ) -> Option<Live> {
        if !gives_pp(mods) {
            return None;
        }
        let (tx, jobs) = mpsc::channel::<Counts>();
        let (done, rx) = mpsc::channel();
        let b = bonus(mods);
        let played = rules::formula_of(mods, &b.cancelled, b.memory);
        let formula = formula_mods(played, scroll_speed);
        let k = b.factor;
        let play = Play {
            great: 0,
            ok: 0,
            miss: 0,
            max_combo: 0,
            rate,
            mods,
            scroll_speed,
            seed,
            half: half_rule,
        };
        std::thread::Builder::new()
            .name("live pp".into())
            .spawn(move || {
                let Some(map) =
                    read(&path).and_then(|map| rules::formula_map(&map, &play, played, &b.sv))
                else {
                    return;
                };
                let fresh = || {
                    TaikoGradualPerformance::new(
                        Difficulty::new().mods(formula.clone()).clock_rate(rate),
                        &map,
                    )
                    .ok()
                };
                let Some(mut gradual) = fresh() else { return };
                let mut walked = 0usize;
                let mut last = 0.0;
                while let Ok(mut c) = jobs.recv() {
                    while let Ok(newer) = jobs.try_recv() {
                        c = newer;
                    }
                    let judged = (c.0 + c.1 + c.2) as usize;
                    if judged < walked {
                        let Some(g) = fresh() else { return };
                        gradual = g;
                        walked = 0;
                        last = 0.0;
                    }
                    let judged = judged.min(walked + gradual.len());
                    if judged == walked {
                        if done.send((c, last)).is_err() {
                            return;
                        }
                        continue;
                    }
                    let mut state = TaikoScoreState::new();
                    state.max_combo = c.3;
                    state.hitresults.n300 = c.0;
                    state.hitresults.n100 = c.1;
                    state.hitresults.misses = c.2;
                    let attrs = gradual.nth(state, judged - walked - 1);
                    walked = judged;
                    if let Some(a) = attrs {
                        last = a.pp * k;
                    }
                    if done.send((c, last)).is_err() {
                        return;
                    }
                }
            })
            .ok()?;
        Some(Live {
            tx,
            rx,
            sent: (u32::MAX, 0, 0, 0),
            pp: None,
            ended: false,
        })
    }

    pub fn update(&mut self, great: u32, ok: u32, miss: u32, max_combo: u32) -> Option<f64> {
        let counts = (great, ok, miss, max_combo);
        if counts != self.sent {
            self.sent = counts;
            let _ = self.tx.send(counts);
        }
        loop {
            match self.rx.try_recv() {
                Ok(pp) => self.pp = Some(pp),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.ended = true;
                    break;
                }
            }
        }
        self.pp.map(|(_, pp)| pp)
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn is_current(&self) -> bool {
        self.pp.is_some_and(|(c, _)| c == self.sent)
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn is_busy(&self) -> bool {
        self.sent.0 != u32::MAX && !self.is_current() && !self.ended
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosu_pp::taiko::TaikoPerformance;

    #[test]
    fn own_mods_scale_pp_and_osu_ones_go_to_the_formula() {
        assert_eq!(custom_factor(Mods::parse("HD,HR,DT,NF")), 1.0);
        assert!((custom_factor(Mods::parse("HD,CH")) - Mod::SvChaos.multiplier()).abs() < 1e-12);
        assert_eq!(
            custom_factor(Mods::parse("HA")),
            1.0,
            "Half's pp go by the notes it leaves"
        );
    }

    #[test]
    fn stacked_mods_stop_adding_pp() {
        let every = Mods::parse("BL,BO,CL,CH,DY,LI,LG,MW,PT,RL,SK,SN,SP");
        assert_eq!(custom_factor(every), MAX_CUSTOM_FACTOR);
        assert_eq!(
            custom_factor(Mods::parse("NB")),
            Mod::NoFinishers.multiplier(),
            "only adding has a ceiling"
        );
    }

    #[test]
    fn half_counts_the_notes_it_leaves() {
        let dir = std::env::temp_dir().join(format!("taiko-rs-pp-half-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("map.osu");
        let mut text = String::from(
            "osu file format v14\n\n[General]\nMode: 1\n\n[Difficulty]\nHPDrainRate:5\nCircleSize:5\nOverallDifficulty:5\nApproachRate:5\nSliderMultiplier:1.4\nSliderTickRate:1\n\n[TimingPoints]\n0,400,4,1,0,100,1,0\n\n[HitObjects]\n",
        );
        for k in 0..800 {
            text += &format!(
                "256,192,{},1,{},0:0:0:0:\n",
                1000 + k * 100,
                if k % 3 == 0 { 2 } else { 0 }
            );
        }
        std::fs::write(&path, text).unwrap();
        let (none, half) = (Mods::NONE, Mods::parse("HA"));
        let full =
            crate::stars::star_rating_for(&std::fs::read(&path).unwrap(), 1.0, none, 1.0).unwrap();
        let cut =
            crate::stars::star_rating_for(&std::fs::read(&path).unwrap(), 1.0, half, 1.0).unwrap();
        assert!(cut < full * 0.8, "{cut} of {full}");
        let play = Play {
            great: 400,
            ok: 0,
            miss: 0,
            max_combo: 400,
            rate: 1.0,
            mods: half,
            scroll_speed: 1.0,
            seed: 0,
            half: Default::default(),
        };
        let b = breakdown(&std::fs::read(&path).unwrap(), &play).unwrap();
        assert_eq!(b.max_combo, 400);
        let game = crate::sim::Game::with_mods(
            crate::beatmap::load_text(&std::fs::read_to_string(&path).unwrap(), false).unwrap(),
            std::sync::Arc::new(crate::sim::Silence),
            None,
            half,
        );
        assert_eq!(game.map().notes.len(), 400);
        assert!((b.stars - cut).abs() < 1e-9);
        assert!(
            (b.pp - b.if_ss).abs() < 1e-6,
            "400 GREATs are all of what's left"
        );
        assert!(
            b.pp < play_pp(
                &std::fs::read(&path).unwrap(),
                &Play {
                    great: 800,
                    max_combo: 800,
                    mods: none,
                    ..play
                }
            )
            .unwrap()
        );
        let random = |seed| {
            crate::stars::star_rating_played(
                &std::fs::read(&path).unwrap(),
                1.0,
                Mods::parse("RD"),
                1.0,
                seed,
                Default::default(),
            )
            .unwrap()
        };
        assert!(random(1) != full && random(1) != random(2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn relax_gets_pp_for_its_own_lesser_difficulty_and_autoplay_gets_none() {
        let dir = std::env::temp_dir().join(format!("taiko-rs-pp-rx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("map.osu");
        let mut text = String::from(
            "osu file format v14\n\n[General]\nMode: 1\n\n[Difficulty]\nHPDrainRate:5\nCircleSize:5\nOverallDifficulty:6\nApproachRate:5\nSliderMultiplier:1.4\nSliderTickRate:1\n\n[TimingPoints]\n0,300,4,1,0,100,1,0\n\n[HitObjects]\n",
        );
        for k in 0..400 {
            let sound = if k % 3 == 0 { 2 } else { 0 };
            text += &format!("256,192,{},1,{sound},0:0:0:0:\n", 1000 + k * 150);
        }
        std::fs::write(&path, text).unwrap();
        let play = |mods: &str, scroll_speed: f64| Play {
            great: 400,
            ok: 0,
            miss: 0,
            max_combo: 400,
            rate: 1.0,
            mods: Mods::parse(mods),
            scroll_speed,
            seed: 0,
            half: Default::default(),
        };
        let usual = play_pp(&std::fs::read(&path).unwrap(), &play("", 1.0)).unwrap();
        let relax = play_pp(&std::fs::read(&path).unwrap(), &play("RX", 1.0)).unwrap();
        assert!(relax > 0.0 && relax < usual, "{relax} against {usual}");
        let slow = play_pp(&std::fs::read(&path).unwrap(), &play("RX", 0.8)).unwrap();
        let usual_slow = play_pp(&std::fs::read(&path).unwrap(), &play("", 0.8)).unwrap();
        assert!(
            slow > 0.0 && slow < usual_slow,
            "{slow} against {usual_slow}"
        );
        assert_eq!(
            play_pp(&std::fs::read(&path).unwrap(), &play("AT", 1.0)),
            None
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_prepared_map_gives_any_counts_what_a_fresh_one_would() {
        let mut text = String::from(
            "osu file format v14\n\n[General]\nMode: 1\n\n[Difficulty]\nHPDrainRate:5\nCircleSize:5\nOverallDifficulty:6\nApproachRate:5\nSliderMultiplier:1.4\nSliderTickRate:1\n\n[TimingPoints]\n0,300,4,1,0,100,1,0\n\n[HitObjects]\n",
        );
        for k in 0..300 {
            let sound = if k % 3 == 0 { 2 } else { 0 };
            text += &format!("256,192,{},1,{sound},0:0:0:0:\n", 1000 + k * 140);
            if k % 7 == 0 {
                text += &format!("256,192,{},1,0,0:0:0:0:\n", 1000 + k * 140 + 5);
            }
        }
        for (mods, rate) in [("", 1.0), ("DT", 1.5), ("SL,MZ", 1.0), ("HD,FL,HR", 1.2)] {
            let play = |great, ok, miss, max_combo| Play {
                great,
                ok,
                miss,
                max_combo,
                rate,
                mods: Mods::parse(mods),
                scroll_speed: 1.1,
                seed: 3,
                half: Default::default(),
            };
            let ready = prepare(text.as_bytes(), &play(0, 0, 0, 0)).expect(mods);
            for q in [
                play(340, 0, 0, 340),
                play(300, 25, 15, 90),
                play(0, 0, 340, 0),
            ] {
                assert!(ready.is_for(&q));
                assert_eq!(
                    ready.breakdown(&q),
                    breakdown(text.as_bytes(), &q),
                    "{mods} {}/{}/{}",
                    q.great,
                    q.ok,
                    q.miss
                );
            }
            assert!(!ready.is_for(&Play {
                rate: rate + 0.1,
                ..play(1, 0, 0, 1)
            }));
        }
    }

    #[test]
    fn a_play_gets_pp_from_its_map() {
        let dir = std::env::temp_dir().join(format!("taiko-rs-pp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("map.osu");
        let mut text = String::from(
            "osu file format v14\n\n[General]\nMode: 1\n\n[Difficulty]\nHPDrainRate:5\nCircleSize:5\nOverallDifficulty:6\nApproachRate:5\nSliderMultiplier:1.4\nSliderTickRate:1\n\n[TimingPoints]\n0,300,4,1,0,100,1,0\n\n[HitObjects]\n",
        );
        for k in 0..400 {
            let sound = if k % 3 == 0 { 2 } else { 0 };
            text += &format!("256,192,{},1,{sound},0:0:0:0:\n", 1000 + k * 150);
        }
        std::fs::write(&path, text).unwrap();
        let play = Play {
            great: 400,
            ok: 0,
            miss: 0,
            max_combo: 400,
            rate: 1.0,
            mods: Mods::NONE,
            scroll_speed: 1.0,
            seed: 0,
            half: Default::default(),
        };
        let ss = play_pp(&std::fs::read(&path).unwrap(), &play).unwrap();
        assert!(ss > 1.0, "{ss}");
        let worse = play_pp(
            &std::fs::read(&path).unwrap(),
            &Play {
                great: 360,
                ok: 30,
                miss: 10,
                max_combo: 200,
                ..play
            },
        )
        .unwrap();
        assert!(worse < ss);
        assert!(
            play_pp(
                &std::fs::read(&path).unwrap(),
                &Play {
                    mods: Mods::parse("HR"),
                    ..play
                }
            )
            .unwrap()
                > ss
        );
        assert!(play_pp(&std::fs::read(&path).unwrap(), &Play { rate: 1.5, ..play }).unwrap() > ss);
        assert!(
            play_pp(
                &std::fs::read(&path).unwrap(),
                &Play {
                    mods: Mods::parse("AT"),
                    ..play
                }
            )
            .is_none()
        );

        let b = breakdown(
            &std::fs::read(&path).unwrap(),
            &Play {
                great: 360,
                ok: 30,
                miss: 10,
                max_combo: 200,
                ..play
            },
        )
        .unwrap();
        assert!((b.pp - worse).abs() < 1e-9);
        assert!(
            b.pp < b.if_fc && b.if_fc < b.if_ss && (b.if_ss - ss).abs() < 1e-9,
            "{b:?}"
        );
        assert!(b.difficulty > 0.0 && b.accuracy > 0.0 && b.max_combo == 400);

        let [p100, p99, p98] =
            potential(&std::fs::read(&path).unwrap(), 1.0, Mods::NONE, 1.0).unwrap();
        assert!(
            (p100 - ss).abs() < 1e-6 && p100 > p99 && p99 > p98,
            "{p100} {p99} {p98}"
        );
        assert!(
            potential(
                &std::fs::read(&path).unwrap(),
                1.5,
                Mods::parse("HR,DT"),
                1.0
            )
            .unwrap()[1]
                > p99
        );
        assert!(potential(&std::fs::read(&path).unwrap(), 1.0, Mods::parse("AT"), 1.0).is_none());
        let mut worker = Potentials::new(|p| std::fs::read(p).ok());
        let got = (0..1000).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            worker.get(&path, 1.0, Mods::NONE, 1.0)
        });
        assert_eq!(got, Some([p100, p99, p98]));
        assert!(!worker.is_busy());

        let bytes = std::fs::read(&path).unwrap();
        let nomod_stars = crate::stars::star_rating_for(&bytes, 1.0, Mods::NONE, 1.0).unwrap();
        let dt_stars = crate::stars::star_rating_for(&bytes, 1.5, Mods::NONE, 1.0).unwrap();
        let (pp_nomod, sr_nomod) = worker.get_with_stars(&path, 1.0, Mods::NONE, 1.0);
        assert_eq!(pp_nomod, Some([p100, p99, p98]));
        assert!((sr_nomod.unwrap() - nomod_stars).abs() < 1e-6);

        let dt_res = (0..1000).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            let res = worker.get_with_stars(&path, 1.5, Mods::NONE, 1.0);
            res.1.map(|sr| (res.0, sr))
        });
        let (pp_dt, sr_dt) = dt_res.expect("DT potential and stars");
        assert!(pp_dt.is_some());
        assert!((sr_dt - dt_stars).abs() < 1e-6);
        assert!(sr_dt > sr_nomod.unwrap());

        let at_sr = (0..1000).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            worker.get_with_stars(&path, 1.0, Mods::parse("AT"), 1.0).1
        });
        assert!(at_sr.is_some(), "unranked mods still report stars");
        assert_eq!(
            worker.get_with_stars(&path, 1.0, Mods::parse("AT"), 1.0).0,
            None
        );

        // Gate ensures the worker doesn't finish 1.0 and pick up 1.1 before 1.2 is queued.
        type Gate = (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>);
        static GATE: std::sync::Mutex<Option<Gate>> = std::sync::Mutex::new(None);
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        *GATE.lock().unwrap() = Some((started_tx, release_rx));
        let mut slow = Potentials::new(|p| {
            if let Some((started, release)) = GATE.lock().unwrap().take() {
                let _ = started.send(());
                let _ = release.recv();
            }
            std::fs::read(p).ok()
        });
        assert_eq!(slow.get(&path, 1.0, Mods::NONE, 1.0), None);
        started_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the worker starts the first load");
        assert_eq!(slow.get(&path, 1.1, Mods::NONE, 1.0), None);
        assert_eq!(slow.get(&path, 1.2, Mods::NONE, 1.0), None);
        release_tx.send(()).unwrap();
        let latest = (0..1000).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            slow.get(&path, 1.2, Mods::NONE, 1.0)
        });
        assert!(latest.is_some(), "the latest worked out");
        for _ in 0..1000 {
            if !slow.is_busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            slow.known(&path, 1.0, Mods::NONE, 1.0);
        }
        assert!(!slow.is_busy());
        assert_eq!(
            slow.known(&path, 1.1, Mods::NONE, 1.0),
            None,
            "the one passed by was dropped"
        );
        let again = (0..1000).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            slow.get(&path, 1.1, Mods::NONE, 1.0)
        });
        assert!(again.is_some(), "asked again, worked out");

        let mut live = Live::start(
            path.clone(),
            |p| std::fs::read(p).ok(),
            1.0,
            Mods::NONE,
            1.0,
            0,
            Default::default(),
        )
        .unwrap();
        let read = |live: &mut Live, n: u32| {
            for _ in 0..1000 {
                let pp = live.update(n, 0, 0, n);
                if live.is_current() {
                    return pp.unwrap();
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            panic!("no live pp");
        };
        let half = read(&mut live, 200);
        let all = read(&mut live, 400);
        assert!(half > 0.0 && half < all, "{half} {all}");
        assert!((all - ss).abs() / ss < 0.01, "{all} vs {ss}");
        assert!((read(&mut live, 200) - half).abs() < 1e-9);
        assert!(
            Live::start(
                path.clone(),
                |p| std::fs::read(p).ok(),
                1.0,
                Mods::parse("AT"),
                1.0,
                0,
                Default::default()
            )
            .is_none()
        );

        let hr = Play {
            mods: Mods::parse("HR"),
            ..play
        };
        let hr_pp = play_pp(&std::fs::read(&path).unwrap(), &hr).unwrap();
        let hr_slow = play_pp(
            &std::fs::read(&path).unwrap(),
            &Play {
                scroll_speed: 0.5,
                ..hr
            },
        )
        .unwrap();
        assert!(hr_slow < hr_pp, "{hr_slow} vs {hr_pp}");
        assert!(
            play_pp(
                &std::fs::read(&path).unwrap(),
                &Play {
                    scroll_speed: 1.5,
                    ..play
                }
            )
            .unwrap()
                > ss
        );
        let bits =
            TaikoPerformance::new(crate::stars::load(&std::fs::read(&path).unwrap()).unwrap())
                .mods(16u32)
                .n300(400)
                .calculate()
                .unwrap()
                .pp;
        assert!(
            (hr_pp - bits).abs() < 1e-9,
            "the usual speed changes nothing"
        );
        let lazer_one =
            TaikoPerformance::new(crate::stars::load(&std::fs::read(&path).unwrap()).unwrap())
                .mods(formula_mods(Mods::parse("HR"), 1.0 + 1e-3))
                .n300(400)
                .calculate()
                .unwrap()
                .pp;
        assert!(
            (lazer_one - bits).abs() / bits < 0.01,
            "{lazer_one} vs {bits}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
