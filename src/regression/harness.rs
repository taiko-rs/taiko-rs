use super::maps::Chart;
use crate::hit::Canvas;
use crate::*;
use std::fmt::Write as _;

pub const WIDTH: f32 = 853.3;

pub struct Songs {
    pub dir: PathBuf,
    pub paths: Vec<PathBuf>,
}

impl Songs {
    pub fn new(tag: &str, charts: &[Chart]) -> Songs {
        let dir = std::env::temp_dir().join(format!(
            "taiko-rs-regression-songs-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut paths = Vec::new();
        for c in charts {
            let set = dir.join(format!("Regression - {}", c.name));
            std::fs::create_dir_all(&set).unwrap();
            let path = set.join(format!("{}.osu", c.name));
            std::fs::write(&path, c.text()).unwrap();
            paths.push(path);
        }
        Songs { dir, paths }
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.paths
            .iter()
            .map(|p| {
                let meta = beatmap::read_meta_file(p).expect("a chart's metadata");
                Entry::new(p.clone(), meta)
            })
            .collect()
    }
}

impl Drop for Songs {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn config() -> Config {
    Config {
        check_updates: false,
        master_volume: 0.0,
        animations: false,
        online_server: "127.0.0.1:9".into(),
        send_crash_reports: false,
        discord_presence: false,
        main_menu: false,
        random_seed: 1,
        // Looking for taiko.rs's maps in the Songs folder runs in the background and would put
        // its offer over any test's song select (`custom_migration` has its own tests).
        custom_move_asked: true,
        ..Config::default()
    }
}

pub fn ready(s: &mut State, now: &mut Instant) {
    frame(s, *now);
    *now += Duration::from_millis(16);
    frame(s, *now);
    s.select.set_cursor(0);
    settle(s, now);
}

pub fn settle(s: &mut State, now: &mut Instant) {
    settle_on(s, now, WIDTH);
}

#[cfg(target_os = "linux")]
pub fn wait_idle(s: &mut State, now: Instant) {
    wait_idle_on(s, now, WIDTH);
}

fn wait_idle_on(s: &mut State, now: Instant, width: f32) {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        let busy = s.busy();
        if busy.is_empty() {
            return;
        }
        assert!(
            Instant::now() < until,
            "still on its way after 20 s: {}",
            busy.join(", ")
        );
        std::thread::sleep(Duration::from_millis(1));
        frame_on(s, now, width);
    }
}

pub fn settle_on(s: &mut State, now: &mut Instant, width: f32) {
    wait_idle_on(s, *now, width);
    let until = Instant::now() + Duration::from_secs(20);
    let mut last = String::new();
    let mut same = 0;
    loop {
        *now += Duration::from_millis(16);
        let mut c = frame_on(s, *now, width);
        if !s.busy().is_empty() {
            wait_idle_on(s, *now, width);
            c = frame_on(s, *now, width);
        }
        let shown = screen(&c, &[]);
        if shown == last {
            same += 1;
            if same >= 8 && !s.is_due() {
                return;
            }
        } else {
            same = 0;
            last = shown;
        }
        assert!(
            Instant::now() < until,
            "the screen never held still in 20 s"
        );
    }
}

pub fn state_with(cfg: Config, library: Vec<Entry>) -> State {
    // Before the first frame (which sets them from `cfg`): what this test's client draws with,
    // whatever other tests' frames are drawn with meanwhile.
    render::set_frame_theme(Some(render::Theme {
        animations: cfg.animations,
        ..render::Theme::default()
    }));
    crate::game::set_frame_look(Some(crate::game::Look::default()));
    let (tx, rx) = mpsc::channel();
    tx.send(Scanned::Done(library)).unwrap();
    let mut s = State::new(
        cfg,
        None,
        None,
        PathBuf::from("/nonexistent"),
        Vec::new(),
        Some((rx, Arc::default())),
        false,
        false,
    );
    s.set_custom_dir(PathBuf::from("/nonexistent/Custom"));
    s.window_w = 1920.0;
    s.window_h = 1080.0;
    s.mouse = (-1000.0, -1000.0);
    s.score_outbox = crate::score_outbox::Outbox::at(None);
    // Pin calendar date outside Dec 15 - Jan 15 so existing goldens never flip with the calendar.
    s.season_date = Some((6, 1));
    s.event_clock = Some(0);
    s
}

pub fn frame(s: &mut State, now: Instant) -> Canvas {
    frame_on(s, now, WIDTH)
}

pub fn frame_on(s: &mut State, now: Instant, width: f32) -> Canvas {
    let mut c = Canvas {
        audit: true,
        ..Default::default()
    };
    // Animations read the frame's time, as the run loop sets it, not the wall clock.
    crate::render::set_frame_time(Some(now));
    s.build_frame(&mut c, now, width);
    crate::render::set_frame_time(None);
    c
}

pub fn in_select_units(mut c: Canvas, s: &State) -> Canvas {
    let (k, left) = (1.0 / s.select_scale.max(1e-3), s.select_left);
    c.rescale_since(0, 0, 0, k, -left);
    c.width = c.width * k - 2.0 * left;
    c.height *= k;
    c.left = left;
    c.mouse = (c.mouse.0 * k - left, c.mouse.1 * k);
    c
}

pub fn run_until(
    s: &mut State,
    now: &mut Instant,
    step: Duration,
    limit: usize,
    mut done: impl FnMut(&State) -> bool,
) -> bool {
    for _ in 0..limit {
        if done(s) {
            return true;
        }
        *now += step;
        frame(s, *now);
    }
    done(s)
}

pub fn wait_for(s: &mut State, now: &mut Instant, mut done: impl FnMut(&State) -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(30);
    while Instant::now() < until {
        if done(s) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
        *now += Duration::from_millis(16);
        frame(s, *now);
    }
    done(s)
}

pub fn press(s: &mut State, code: KeyCode, at: Instant) {
    s.key(code, false, None, at, None);
}

pub fn type_text(s: &mut State, text: &str, at: Instant) {
    for ch in text.chars() {
        let code = match ch.to_ascii_lowercase() {
            'a'..='z' => {
                let i = ch.to_ascii_lowercase() as usize - 'a' as usize;
                config_key_letter(i)
            }
            ' ' => KeyCode::Space,
            '0'..='9' => [
                KeyCode::Digit0,
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4,
                KeyCode::Digit5,
                KeyCode::Digit6,
                KeyCode::Digit7,
                KeyCode::Digit8,
                KeyCode::Digit9,
            ][ch as usize - '0' as usize],
            _ => KeyCode::Minus,
        };
        let t = ch.to_string();
        s.key(code, false, Some(&t), at, None);
    }
}

fn config_key_letter(i: usize) -> KeyCode {
    const LETTERS: [KeyCode; 26] = [
        KeyCode::KeyA,
        KeyCode::KeyB,
        KeyCode::KeyC,
        KeyCode::KeyD,
        KeyCode::KeyE,
        KeyCode::KeyF,
        KeyCode::KeyG,
        KeyCode::KeyH,
        KeyCode::KeyI,
        KeyCode::KeyJ,
        KeyCode::KeyK,
        KeyCode::KeyL,
        KeyCode::KeyM,
        KeyCode::KeyN,
        KeyCode::KeyO,
        KeyCode::KeyP,
        KeyCode::KeyQ,
        KeyCode::KeyR,
        KeyCode::KeyS,
        KeyCode::KeyT,
        KeyCode::KeyU,
        KeyCode::KeyV,
        KeyCode::KeyW,
        KeyCode::KeyX,
        KeyCode::KeyY,
        KeyCode::KeyZ,
    ];
    LETTERS[i]
}

pub fn scene_name(s: &State) -> &'static str {
    s.scene.name()
}

pub fn game(s: &State) -> Option<&Game> {
    match &s.scene {
        _ if s.scene.plays_song() => s.play.as_deref().map(|p| &**p),
        _ => None,
    }
}

pub fn instant_of(s: &State, at: Instant, t: f64) -> Instant {
    let g = game(s).expect("a game in progress");
    let rate = g.speed().rate_at(g.time()).max(0.01);
    let ms = (t - g.time()) / rate;
    if ms >= 0.0 {
        at + Duration::from_secs_f64(ms / 1000.0)
    } else {
        at - Duration::from_secs_f64(-ms / 1000.0)
    }
}

pub fn screen(c: &Canvas, volatile: &[&str]) -> String {
    let mut texts: Vec<(i32, i32, String)> = c
        .texts
        .iter()
        .filter(|(_, s)| !s.trim().is_empty())
        .filter(|(_, s)| !volatile.iter().any(|v| s.contains(v)))
        .map(|(range, s)| {
            let (mut x, mut y) = (f32::MAX, f32::MAX);
            for sh in &c.shapes[range.clone()] {
                x = x.min(sh.center[0] - sh.half[0]);
                y = y.min(sh.center[1] - sh.half[1]);
            }
            if x == f32::MAX {
                (x, y) = (-1.0, -1.0);
            }
            (y.round() as i32, x.round() as i32, s.clone())
        })
        .collect();
    texts.sort();
    texts.dedup();
    let mut out = String::new();
    for (y, x, s) in texts {
        let _ = writeln!(out, "text {x:>4},{y:<4} {s}");
    }
    let mut hits: Vec<String> = c
        .hits
        .iter()
        .map(|h| {
            let r = h.rect;
            format!(
                "hit  {:>4},{:<4} {:>4}x{:<4} {:?}",
                r[0].round() as i32,
                r[1].round() as i32,
                r[2].round() as i32,
                r[3].round() as i32,
                h.hit
            )
        })
        .collect();
    hits.dedup();
    for h in hits {
        out.push_str(&h);
        out.push('\n');
    }
    out
}

// MapSource::Pending starts a real download that fails immediately in tests and can race the same frame.
pub fn stalled_download() -> crate::journey::MapSource {
    let (_, rx) = mpsc::channel();
    crate::journey::MapSource::Downloading(Box::new(crate::journey::DownloadTask {
        done: Default::default(),
        total: Default::default(),
        cancel: Default::default(),
        rx,
    }))
}

pub fn shows(c: &Canvas, needle: &str) -> bool {
    c.texts.iter().any(|(_, s)| s.contains(needle))
}

#[test]
fn a_pending_medals_request_keeps_the_client_busy_until_its_answer_is_drawn() {
    let mut s = state_with(config(), Vec::new());
    let now = Instant::now();
    frame(&mut s, now);
    let (tx, rx) = mpsc::channel();
    s.medals = Some(crate::medals::View {
        name: None,
        state: crate::medals::State::Loading(rx),
        tab: 0,
        scroll: 0,
        egg: Default::default(),
    });
    assert!(
        s.busy().contains(&"the medals"),
        "a stable loading label is still unfinished work"
    );
    tx.send(Err("test answer".into())).unwrap();
    wait_idle_on(&mut s, now, WIDTH);
    assert!(!s.busy().contains(&"the medals"));
    assert!(
        matches!(&s.medals.as_ref().unwrap().state,crate::medals::State::Failed(message) if message=="test answer")
    );
}
