use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use crate::beatmap::{self, Kind};
use crate::hit::Canvas;
use crate::library::Entry;
use crate::multiverse;
use crate::render::{self, rgba};
use crate::stars::Stars;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ghost {
    pub time: f64,
    pub kat: bool,
    pub big: bool,
}

struct Route {
    y: f32,
    waves: [(f32, f32, f32); 2],
    ms: f64,
    r: f32,
    alpha: f32,
}

const ROUTES: [Route; 3] = [
    Route {
        y: 66.0,
        waves: [(24.0, 1.1, 0.021), (10.0, 2.3, -0.013)],
        ms: 3000.0,
        r: 9.0,
        alpha: 0.2,
    },
    Route {
        y: 300.0,
        waves: [(40.0, 0.8, -0.017), (14.0, 1.9, 0.011)],
        ms: 4200.0,
        r: 11.0,
        alpha: 0.14,
    },
    Route {
        y: 424.0,
        waves: [(22.0, 1.4, 0.015), (9.0, 2.7, -0.019)],
        ms: 5200.0,
        r: 7.0,
        alpha: 0.17,
    },
];

const PAST: f32 = 0.05;
const FADE_IN_MS: f32 = 900.0;
const HOLD_MS: f64 = 400.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drift {
    pub clock: f32,
    pub universe: usize,
    pub kiai: f32,
}

#[derive(Default)]
pub struct Gold {
    pub want: Option<usize>,
    pub note: Option<(usize, f64)>,
    pub shown: bool,
    pub at: Option<[f32; 2]>,
}

fn route_point(route: &Route, along: f32, secs: f32, width: f32, swell: f32) -> [f32; 2] {
    let mut y = route.y;
    for (height, count, speed) in route.waves {
        y += height * swell * (std::f32::consts::TAU * (along * count + secs * speed)).sin();
    }
    [width * (0.06 + along), y]
}

pub fn hardest(set: &[usize], stars: &dyn Fn(usize) -> Option<f32>) -> Option<usize> {
    let known: Option<Vec<f32>> = set.iter().map(|&i| stars(i)).collect();
    match known {
        Some(known) => set
            .iter()
            .zip(known)
            .fold(None, |best: Option<(usize, f32)>, (&i, s)| match best {
                Some((_, b)) if b > s => best,
                _ => Some((i, s)),
            })
            .map(|(i, _)| i),
        None => set.last().copied(),
    }
}

pub fn set_of(library: &[Entry], entry: usize) -> Vec<usize> {
    let Some(e) = library.get(entry) else {
        return Vec::new();
    };
    let (folder, song): (Option<&Path>, &str) = (e.path.parent(), &e.meta.audio_file);
    let mut set: Vec<usize> = (0..library.len())
        .filter(|&i| library[i].path.parent() == folder && library[i].meta.audio_file == song)
        .collect();
    if set.iter().any(|&i| library[i].meta.mode == 1) {
        set.retain(|&i| library[i].meta.mode == 1);
    }
    set.sort_by_key(|&i| library[i].size);
    set
}

pub fn set_of_in(library: &[Entry], candidates: &[usize], entry: usize) -> Vec<usize> {
    let Some(e) = library.get(entry) else {
        return Vec::new();
    };
    let (folder, song): (Option<&Path>, &str) = (e.path.parent(), &e.meta.audio_file);
    let mut set: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|&i| {
            library
                .get(i)
                .is_some_and(|m| m.path.parent() == folder && m.meta.audio_file == song)
        })
        .collect();
    if set.iter().any(|&i| library[i].meta.mode == 1) {
        set.retain(|&i| library[i].meta.mode == 1);
    }
    set.sort_by_key(|&i| library[i].size);
    set
}

fn ghosts(path: &Path) -> Vec<Ghost> {
    let Ok(map) = beatmap::load(path) else {
        return Vec::new();
    };
    map.notes
        .iter()
        .filter(|n| n.judged())
        .map(|n| Ghost {
            time: n.time,
            kat: n.kind == Kind::Kat,
            big: n.big,
        })
        .collect()
}

#[derive(Default)]
pub struct Notes {
    entry: Option<usize>,
    library_len: usize,
    set: Vec<usize>,
    top: Option<usize>,
    loading: Option<Receiver<Vec<Ghost>>>,
    notes: Vec<Ghost>,
    arrived: Option<Instant>,
    rate: f64,
    last: Option<(f64, Instant)>,
}

impl Notes {
    #[cfg(test)]
    pub fn update(
        &mut self,
        entry: Option<usize>,
        library: &[Entry],
        stars: &mut Stars,
        rate: f64,
    ) {
        self.update_in(entry, library, None, stars, rate);
    }

    pub fn update_in(
        &mut self,
        entry: Option<usize>,
        library: &[Entry],
        folder_entries: Option<&[usize]>,
        stars: &mut Stars,
        rate: f64,
    ) {
        let same_set = entry.is_some_and(|i| self.set.contains(&i));
        if library.len() != self.library_len || (entry != self.entry && !same_set) {
            self.library_len = library.len();
            self.set = entry.map_or(Vec::new(), |i| match folder_entries {
                Some(candidates) => set_of_in(library, candidates, i),
                None => set_of(library, i),
            });
            self.top = None;
            self.loading = None;
            self.notes.clear();
            self.arrived = None;
            self.last = None;
        }
        self.entry = entry;
        self.rate = rate;
        for &i in &self.set {
            stars.request(i, &library[i].path, rate);
        }
        let top = hardest(&self.set, &|i| stars.get(i, rate));
        if top != self.top {
            self.top = top;
            self.loading = top.map(|i| {
                let (tx, rx) = mpsc::channel();
                let path = library[i].path.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(ghosts(&path));
                });
                rx
            });
        }
        if let Some(notes) = self.loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.loading = None;
            self.notes = notes;
            self.arrived = self.arrived.or(Some(Instant::now()));
        }
    }

    #[cfg(test)]
    pub fn entry(&self) -> Option<usize> {
        self.entry
    }

    pub fn time(&mut self, playing: Option<(usize, f64)>, now: Instant) -> Option<f64> {
        match playing.filter(|&(i, t)| self.set.contains(&i) && t.is_finite()) {
            Some((_, t)) => {
                self.last = Some((t, now));
                Some(t)
            }
            None => {
                let (t, at) = self.last?;
                let ms = now.saturating_duration_since(at).as_secs_f64() * 1000.0;
                (ms < HOLD_MS).then_some(t + ms * self.rate.max(0.01))
            }
        }
    }

    pub fn view(&self, time: f64) -> Option<View<'_>> {
        let at = self.arrived?;
        Some(View {
            notes: &self.notes,
            time,
            fade: render::progress(at, FADE_IN_MS),
        })
    }
}

#[derive(Clone, Copy)]
pub struct View<'a> {
    notes: &'a [Ghost],
    time: f64,
    fade: f32,
}

impl<'a> View<'a> {
    #[cfg(test)]
    pub fn of(notes: &'a [Ghost], time: f64) -> View<'a> {
        View {
            notes,
            time,
            fade: 1.0,
        }
    }

    pub fn dimmed(mut self, dim: f32) -> Self {
        self.fade *= 1.0 - dim.clamp(0.0, 1.0);
        self
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn fade(&self) -> f32 {
        self.fade
    }

    pub fn between(&self, from: f64, until: f64) -> &[Ghost] {
        let start = self.notes.partition_point(|n| n.time <= from);
        let end = start + self.notes[start..].partition_point(|n| n.time <= until);
        &self.notes[start..end]
    }
}

pub fn draw(
    c: &mut Canvas,
    view: &View,
    clock: f32,
    kiai: f32,
    kick: f32,
    shift: usize,
    gold: &mut Gold,
) {
    gold.at = None;
    let universes = multiverse::get();
    let (width, secs) = (c.width, clock / 1000.0);
    let swell = 1.0 + kiai * 0.35 + kick * 0.15;
    let bright = view.fade * (1.0 + kiai * 0.6);
    let garland = crate::season::is_new_year();
    for (k, route) in ROUTES.iter().enumerate() {
        let universe = universes[(k + shift) % universes.len()];
        if garland {
            const SEGS: usize = 38;
            const START_ALONG: f32 = -0.08;
            let wire_alpha = (0.34 * bright).min(0.6);
            let mut prev = route_point(route, START_ALONG, secs, width, swell);
            for s in 1..=SEGS {
                let along = START_ALONG + (1.0 - START_ALONG) * (s as f32 / SEGS as f32);
                let next = route_point(route, along, secs, width, swell);
                crate::season::draw_garland_wire_segment(c, prev, next, wire_alpha);
                prev = next;
            }
        } else {
            const DOTS: usize = 56;
            for dot in 0..DOTS {
                let [x, y] = route_point(route, dot as f32 / DOTS as f32, secs, width, swell);
                c.rect(x, y, 2.0, 2.0, rgba(universe.idle(), 0.09 * bright));
            }
        }
        let ms = route.ms / universe.speed();
        if gold.want == Some(k) {
            let next = view.notes.partition_point(|n| n.time <= view.time + ms);
            if let Some(n) = view.notes.get(next) {
                gold.want = None;
                gold.note = Some((k, n.time));
                gold.shown = true;
            }
        }
        let from = view
            .notes
            .partition_point(|n| n.time < view.time - ms * PAST as f64);
        let until = from + view.notes[from..].partition_point(|n| n.time <= view.time + ms);
        for note in view.notes[from..until].iter().rev() {
            let along = ((note.time - view.time) / ms) as f32;
            let [x, y] = route_point(route, along, secs, width, swell);
            if gold.note == Some((k, note.time)) {
                if gold.shown && along >= 0.0 {
                    gold.at = Some([x, y]);
                    crate::eggs::draw_stray(c, x, y, clock, -1.0, 1.0);
                }
                continue;
            }
            let ends = ((along + PAST) / PAST)
                .min((1.0 - along) * 8.0)
                .clamp(0.0, 1.0);
            let col = crate::season::garland_bulb_colour(universe.don(), universe.kat(), note.kat);
            let r = route.r * if note.big { 1.45 } else { 1.0 } + kick * 1.5;
            if garland {
                crate::season::draw_garland_bulb(
                    c,
                    x,
                    y,
                    r,
                    col,
                    route.alpha * 1.45 * bright * ends,
                    kiai,
                    kick,
                );
            } else {
                crate::game::shaped_note(
                    c,
                    universe.shape,
                    x,
                    y,
                    r,
                    col,
                    route.alpha * bright * ends,
                );
            }
        }
    }
}

pub const MORE: usize = 5;
const MORE_ALPHA: f32 = 0.3;
const MORE_THIN: usize = 2;
pub const DRAIN_MS: f32 = 700.0;

struct More {
    route: Route,
    depth: f32,
}

fn more() -> &'static [More] {
    static MORE_ROUTES: std::sync::OnceLock<Vec<More>> = std::sync::OnceLock::new();
    MORE_ROUTES.get_or_init(|| {
        let mut seed: u32 = 42;
        let mut next = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32
        };
        (0..MORE)
            .map(|i| {
                let y = 24.0 + ((i as f32 * 0.618 + next() * 0.3) % 1.0) * 430.0;
                let waves = [
                    (
                        10.0 + next() * 34.0,
                        0.6 + next() * 1.6,
                        (next() - 0.5) * 0.05,
                    ),
                    (
                        4.0 + next() * 12.0,
                        1.5 + next() * 1.8,
                        (next() - 0.5) * 0.04,
                    ),
                ];
                let ms = 2200.0 + f64::from(next()) * 4200.0;
                let (r, alpha) = (4.0 + next() * 9.0, 0.1 + next() * 0.22);
                More {
                    route: Route {
                        y,
                        waves,
                        ms,
                        r,
                        alpha,
                    },
                    depth: 0.3 + next() * 1.2,
                }
            })
            .collect()
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crowd {
    pub shown: f32,
    pub cam: f32,
    pub kiai: f32,
    pub kick: f32,
    pub drain: Option<(f64, f32)>,
}

pub fn draw_more(c: &mut Canvas, view: &View, clock: f32, shift: usize, crowd: Crowd) {
    let universes = multiverse::get();
    let (width, secs) = (c.width, clock / 1000.0);
    let shown = crowd.shown.clamp(0.0, 1.0);
    if shown <= 0.0 {
        return;
    }
    let swell = 1.0 + crowd.kiai * 0.35 + crowd.kick * 0.15;
    for (k, more) in more().iter().enumerate() {
        let route = &more.route;
        let universe = universes[(k + 3 + shift) % universes.len()];
        let ms = route.ms / universe.speed();
        let dx = (1.0 - crowd.cam.clamp(0.0, 1.0)) * width * more.depth;
        let (push, left, from, until) = match crowd.drain {
            Some((at, e)) => {
                if e >= 1.0 {
                    return;
                }
                let push = 1.15 * e.powf(1.6) * (1.0 + more.depth);
                let first = at - f64::from(PAST) * ms;
                let last = at + ms;
                (push, 1.0 - e, first, last)
            }
            None => (0.0, 1.0, f64::MIN, f64::MAX),
        };
        let bright = view.fade * shown * left * (1.0 + crowd.kiai * 0.6);
        let garland = crate::season::is_new_year();
        if garland {
            const SEGS: usize = 38;
            const START_ALONG: f32 = -0.08;
            let wire_alpha = (0.18 * bright).min(0.35);
            let [px, py] = route_point(route, START_ALONG, secs, width, swell);
            let mut prev = [px + dx, py];
            for s in 1..=SEGS {
                let along = START_ALONG + (1.0 - START_ALONG) * (s as f32 / SEGS as f32);
                let [nx, ny] = route_point(route, along, secs, width, swell);
                let next = [nx + dx, ny];
                crate::season::draw_garland_wire_segment(c, prev, next, wire_alpha);
                prev = next;
            }
        } else {
            const DOTS: usize = 56;
            for dot in 0..DOTS {
                let [x, y] = route_point(route, dot as f32 / DOTS as f32, secs, width, swell);
                c.rect(x + dx, y, 2.0, 2.0, rgba(universe.idle(), 0.09 * bright));
            }
        }
        if dx >= width * 1.1 {
            continue;
        }
        let from = from.max(view.time + f64::from(-push - PAST) * ms);
        let until = until.min(view.time + f64::from(1.0 - push) * ms);
        if until <= from {
            continue;
        }
        let start = view.notes.partition_point(|n| n.time < from);
        let end = start + view.notes[start..].partition_point(|n| n.time <= until);
        for (n, note) in view.notes[start..end].iter().enumerate().rev() {
            if (start + n) % MORE_THIN != 0 {
                continue;
            }
            let along = ((note.time - view.time) / ms) as f32 + push;
            let [x, y] = route_point(route, along, secs, width, swell);
            let x = x + dx;
            let ends = ((along + PAST) / PAST)
                .min((1.0 - along) * 8.0)
                .clamp(0.0, 1.0);
            let col = crate::season::garland_bulb_colour(universe.don(), universe.kat(), note.kat);
            let r = route.r * if note.big { 1.45 } else { 1.0 } + crowd.kick * 1.5;
            let a = route.alpha * MORE_ALPHA * bright * ends;
            if garland {
                crate::season::draw_garland_bulb(c, x, y, r, col, a * 1.35, crowd.kiai, crowd.kick);
            } else {
                crate::game::shaped_note(c, universe.shape, x, y, r, col, a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::Meta;
    use std::path::PathBuf;

    fn map(set: &str, name: &str, mode: u8, size: u64, audio: &str) -> Entry {
        let meta = Meta {
            version: name.into(),
            mode,
            audio_file: audio.into(),
            ..Default::default()
        };
        let mut e = Entry::new(PathBuf::from(format!("/nope/{set}/{name}.osu")), meta);
        e.size = size;
        e
    }

    #[test]
    fn the_hardest_is_the_most_stars_and_the_biggest_file_until_they_are_known() {
        let stars = |i: usize| [Some(1.5), Some(6.2), Some(4.0)][i];
        assert_eq!(
            hardest(&[0, 1, 2], &stars),
            Some(1),
            "not the last: the most stars"
        );
        assert_eq!(
            hardest(&[0, 1, 2], &|i| if i == 1 { None } else { stars(i) }),
            Some(2),
            "one unknown"
        );
        assert_eq!(
            hardest(&[0, 1, 2], &|_| Some(3.0)),
            Some(2),
            "the last of equals"
        );
        assert_eq!(hardest(&[], &stars), None);
    }

    #[test]
    fn a_set_is_its_taiko_difficulties_of_the_song_lightest_first() {
        let library = vec![
            map("a", "oni", 1, 900, "song.mp3"),
            map("a", "kantan", 1, 100, "song.mp3"),
            map("a", "convert", 0, 5000, "song.mp3"),
            map("a", "other song", 1, 9000, "tv size.mp3"),
            map("b", "elsewhere", 1, 1, "song.mp3"),
        ];
        assert_eq!(set_of(&library, 0), vec![1, 0]);
        assert_eq!(set_of(&library, 1), vec![1, 0], "whichever one is playing");
        assert_eq!(set_of(&library, 3), vec![3]);
        assert_eq!(set_of(&library, 9), Vec::<usize>::new());
        let converts = vec![
            map("c", "easy", 0, 1, "s.ogg"),
            map("c", "hard", 0, 2, "s.ogg"),
        ];
        assert_eq!(
            set_of(&converts, 0),
            vec![0, 1],
            "only converts: those will do"
        );
    }

    #[test]
    fn song_selects_routes_are_the_same_every_run_and_stay_faint() {
        let a = more();
        assert_eq!(a.len(), MORE);
        assert!(std::ptr::eq(a, more()));
        for m in a {
            assert!(m.route.y > 0.0 && m.route.y < 480.0, "on the screen");
            assert!(
                m.route.alpha * MORE_ALPHA < 0.16,
                "fainter than the menu's own"
            );
            assert!(m.route.ms > 1000.0 && m.depth > 0.0);
        }
    }

    #[test]
    fn song_selects_routes_are_few_and_carry_every_other_note() {
        assert!(more().len() <= 5, "a few routes, not a crowd");
        let notes = |kat_odd: bool| -> Vec<Ghost> {
            (0..800)
                .map(|i| Ghost {
                    time: f64::from(i) * 60.0,
                    kat: (i % 2 == 1) == kat_odd,
                    big: false,
                })
                .collect()
        };
        let kats = |notes: &[Ghost]| {
            let mut c = Canvas {
                width: 853.3,
                ..Default::default()
            };
            let crowd = Crowd {
                shown: 1.0,
                cam: 1.0,
                kiai: 0.0,
                kick: 0.0,
                drain: None,
            };
            draw_more(&mut c, &View::of(notes, 20_000.0), 0.0, 0, crowd);
            let kat: Vec<[f32; 3]> = multiverse::get()
                .iter()
                .map(|u| {
                    let [r, g, b, _] = rgba(u.kat(), 1.0);
                    [r, g, b]
                })
                .collect();
            c.shapes
                .iter()
                .filter(|sh| {
                    kat.iter()
                        .any(|k| k.iter().zip(sh.fill).all(|(a, b)| (a - b).abs() < 1e-4))
                })
                .count()
        };
        assert_eq!(
            kats(&notes(true)),
            0,
            "the odd notes (kats here) aren't on them"
        );
        assert!(kats(&notes(false)) > 0, "the even ones are");
    }

    #[test]
    fn leaving_song_select_clears_its_routes_off_to_the_right_and_brings_none_on() {
        let notes: Vec<Ghost> = (0..400)
            .map(|i| Ghost {
                time: f64::from(i) * 100.0,
                kat: i % 2 == 0,
                big: false,
            })
            .collect();
        let draw = |time: f64, crowd: Crowd| {
            let mut c = Canvas {
                width: 853.3,
                ..Default::default()
            };
            draw_more(&mut c, &View::of(&notes, time), 0.0, 0, crowd);
            c
        };
        let still = Crowd {
            shown: 1.0,
            cam: 1.0,
            kiai: 0.0,
            kick: 0.0,
            drain: None,
        };
        let full = draw(10_000.0, still);
        assert!(
            full.shapes.len() > MORE * 56,
            "every route with notes on it"
        );
        let none = draw(
            10_000.0,
            Crowd {
                shown: 0.0,
                ..still
            },
        );
        assert!(none.shapes.is_empty(), "not shown: nothing");
        let leaving = |e: f32| Crowd {
            drain: Some((10_000.0, e)),
            ..still
        };
        let half = draw(10_000.0, leaving(0.5));
        assert!(half.shapes.len() < full.shapes.len());
        let later = draw(16_000.0, leaving(0.9));
        let count = |c: &Canvas| c.shapes.len();
        assert!(count(&later) < count(&draw(16_000.0, still)));
        assert!(
            draw(10_000.0, leaving(1.0)).shapes.is_empty(),
            "gone at the end"
        );
    }

    #[test]
    fn song_selects_routes_bring_each_note_in_when_the_music_does_and_the_camera_only_moves_them() {
        let notes = [Ghost {
            time: 10_000.0,
            kat: false,
            big: false,
        }];
        let width = 853.3;
        let centres = |cam: f32| {
            let mut c = Canvas {
                width,
                ..Default::default()
            };
            let crowd = Crowd {
                shown: 1.0,
                cam,
                kiai: 0.0,
                kick: 0.0,
                drain: None,
            };
            draw_more(&mut c, &View::of(&notes, 10_000.0), 0.0, 0, crowd);
            c.shapes
                .iter()
                .filter(|s| s.half[0] > 1.5)
                .map(|s| s.center[0])
                .collect::<Vec<f32>>()
        };
        let there = centres(1.0);
        assert!(!there.is_empty());
        for x in &there {
            assert!((x - width * 0.06).abs() < 1.0, "due now, at the end: {x}");
        }
        let coming = centres(0.5);
        assert!(
            coming.iter().all(|&x| x > width * 0.06 + 50.0),
            "{coming:?}"
        );
    }

    #[test]
    fn the_routes_keep_the_song_through_another_difficulty_of_it_loading() {
        let library = vec![
            map("a", "kantan", 1, 100, "song.mp3"),
            map("a", "oni", 1, 900, "song.mp3"),
            map("b", "other", 1, 100, "other.mp3"),
        ];
        let mut stars = Stars::new(|_| None);
        let mut notes = Notes::default();
        notes.update(Some(0), &library, &mut stars, 1.5);
        notes.loading = None;
        notes.notes = vec![Ghost {
            time: 1.0,
            kat: false,
            big: false,
        }];
        let now = Instant::now();
        assert_eq!(notes.time(Some((0, 5000.0)), now), Some(5000.0));
        notes.update(Some(1), &library, &mut stars, 1.5);
        assert_eq!(notes.notes.len(), 1, "kept for the same song");
        assert_eq!(notes.entry(), Some(1));
        let later = now + std::time::Duration::from_millis(100);
        let t = notes.time(None, later).expect("carried on");
        assert!((t - 5150.0).abs() < 0.01, "{t}");
        assert_eq!(notes.time(Some((1, 5160.0)), later), Some(5160.0));
        assert_eq!(
            notes.time(None, later + std::time::Duration::from_secs(1)),
            None
        );
        notes.update(Some(2), &library, &mut stars, 1.5);
        assert!(notes.notes.is_empty());
        assert_eq!(notes.time(Some((1, 5200.0)), later), None, "not its song");
    }

    #[test]
    fn routes_stay_in_their_bands_and_keep_off_the_middle_of_the_lane() {
        for route in &ROUTES {
            let reach: f32 = route.waves.iter().map(|w| w.0).sum::<f32>() * 1.5;
            for step in 0..200 {
                let [x, y] = route_point(route, step as f32 / 200.0, step as f32 * 0.7, 853.3, 1.5);
                assert!((y - route.y).abs() <= reach + 0.01);
                assert!(x >= 0.0);
            }
            assert!(route.alpha * 1.6 < 0.35, "faint, even at its brightest");
        }
    }

    fn osu(dir: &Path, name: &str, notes: usize, padding: usize) -> Entry {
        let mut text = format!(
            "osu file format v14\n\n[General]\nAudioFilename: a.mp3\nMode: 1\n\n[Metadata]\nTitle:t\nArtist:a\nCreator:c\nVersion:{name}\n\n\
             [Difficulty]\nHPDrainRate:5\nCircleSize:5\nOverallDifficulty:5\nApproachRate:5\nSliderMultiplier:1.4\nSliderTickRate:1\n\n\
             [TimingPoints]\n0,300,4,2,0,100,1,0\n\n[HitObjects]\n"
        );
        for k in 0..notes {
            text += &format!(
                "256,192,{},1,{},0:0:0:0:\n",
                1000 + k * 150,
                if k % 2 == 0 { 0 } else { 2 }
            );
        }
        text += &"// padding\n".repeat(padding / 11);
        let path = dir.join(format!("{name}.osu"));
        std::fs::write(&path, text).unwrap();
        let meta = crate::beatmap::Meta {
            version: name.into(),
            mode: 1,
            audio_file: "a.mp3".into(),
            ..Default::default()
        };
        Entry::new(path, meta)
    }

    #[test]
    fn the_menu_shows_the_set_s_hardest_even_when_a_kantan_is_playing_and_its_file_is_bigger() {
        let dir = std::env::temp_dir().join(format!("taiko-menu-notes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let library = vec![osu(&dir, "kantan", 8, 200_000), osu(&dir, "oni", 400, 0)];
        assert!(
            library[0].size > library[1].size,
            "the file size alone would pick the kantan"
        );
        let (mut notes, mut stars) = (Notes::default(), Stars::new(crate::stars::read));
        for _ in 0..500 {
            stars.poll();
            notes.update(Some(0), &library, &mut stars, 1.0);
            if notes.notes.len() == 400 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(notes.notes.len(), 400, "the oni's notes, not the kantan's");
        assert_eq!(notes.notes.iter().filter(|n| n.kat).count(), 200);
        assert_eq!(notes.entry(), Some(0), "and what plays stays what it was");
    }

    #[test]
    fn the_routes_draw_what_is_coming_and_nothing_once_the_notes_have_gone() {
        let ghosts: Vec<Ghost> = (0..2000)
            .map(|k| Ghost {
                time: k as f64 * 100.0,
                kat: k % 3 == 0,
                big: k % 7 == 0,
            })
            .collect();
        let shapes = |time: f64| {
            let mut c = Canvas {
                width: 853.3,
                ..Default::default()
            };
            draw(
                &mut c,
                &View {
                    notes: &ghosts,
                    time,
                    fade: 1.0,
                },
                5000.0,
                1.0,
                0.5,
                3,
                &mut Gold::default(),
            );
            c.shapes.len()
        };
        let idle = shapes(1e9);
        assert!(idle > 0, "the routes themselves");
        assert!(shapes(50_000.0) > idle, "and the notes on them");
    }

    #[test]
    fn the_universes_each_get_their_own_pace() {
        assert!(ROUTES.windows(2).all(|r| r[0].ms != r[1].ms));
    }
}
