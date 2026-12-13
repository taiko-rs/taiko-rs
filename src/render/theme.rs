use super::text::TextSizes;

thread_local! {
    pub(super) static ART_GRID: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    pub(super) static ART_ORIGIN: std::cell::Cell<[f32; 2]> = const { std::cell::Cell::new([0.0; 2]) };
    pub(super) static TEXT_SIZES: std::cell::Cell<TextSizes> = const { std::cell::Cell::new(TextSizes::SAME) };
}

pub(super) struct Frame {
    pub(super) theme: std::cell::Cell<Theme>,
    pub(super) grid: std::cell::Cell<f32>,
    pub(super) bias: std::cell::Cell<f32>,
    pub(super) time: std::cell::Cell<Option<std::time::Instant>>,
}

thread_local! {
    pub(super) static FRAME: Frame = const {
        Frame {
            theme: std::cell::Cell::new(Theme::DEFAULT),
            grid: std::cell::Cell::new(0.0),
            bias: std::cell::Cell::new(1.0),
            time: std::cell::Cell::new(None),
        }
    };
}

#[inline]
pub(super) fn text_grid() -> f32 {
    FRAME.with(|f| f.grid.get())
}

pub fn set_text_grid(px_per_unit: Option<f32>) {
    FRAME.with(|f| f.grid.set(px_per_unit.filter(|p| *p > 0.0).unwrap_or(0.0)));
}

pub fn set_art_grid(px_per_unit: Option<f32>) {
    ART_GRID.with(|g| {
        g.set(
            px_per_unit
                .filter(|p| p.is_finite() && *p > 0.0)
                .unwrap_or(0.0),
        )
    });
    ART_ORIGIN.with(|o| o.set([0.0; 2]));
}

fn art_grid() -> f32 {
    let grid = ART_GRID.with(std::cell::Cell::get);
    if grid > 0.0 { grid } else { text_grid() }
}

pub fn snap_art_position(position: [f32; 2]) -> [f32; 2] {
    let grid = art_grid();
    if grid <= 0.0 {
        return position;
    }
    let origin = ART_ORIGIN.with(std::cell::Cell::get);
    std::array::from_fn(|i| ((position[i] * grid + origin[i]).round() - origin[i]) / grid)
}

pub fn snap_art_delta(delta: f32) -> f32 {
    let grid = art_grid();
    if grid > 0.0 {
        (delta * grid).round() / grid
    } else {
        delta
    }
}

pub fn art_pixel_size(want: f32) -> f32 {
    if ART_GRID.with(std::cell::Cell::get) > 0.0 {
        want
    } else {
        pixel_size(want)
    }
}

pub fn set_text_bias(bias: f32) {
    FRAME.with(|f| f.bias.set(bias));
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub accent: u32,
    pub animations: bool,
    pub legacy_menu: bool,
    pub pulse: f32,
    pub kiai: f32,
    pub season: crate::season::Season,
    pub new_year_greeting: bool,
}

impl Theme {
    pub const DEFAULT: Theme = Theme {
        accent: DEFAULT_ACCENT,
        animations: true,
        legacy_menu: false,
        pulse: 0.0,
        kiai: 0.0,
        season: crate::season::Season::None,
        new_year_greeting: false,
    };
}

impl Default for Theme {
    fn default() -> Theme {
        Theme::DEFAULT
    }
}

pub fn set_frame_theme(theme: Option<Theme>) {
    FRAME.with(|f| f.theme.set(theme.unwrap_or(Theme::DEFAULT)));
}

#[inline]
pub fn theme() -> Theme {
    FRAME.with(|f| f.theme.get())
}

pub fn edit_frame_theme(edit: impl FnOnce(&mut Theme)) {
    let mut t = theme();
    edit(&mut t);
    set_frame_theme(Some(t));
}

pub fn legacy_menu() -> bool {
    theme().legacy_menu
}

pub fn snap_to_grid(v: f32) -> f32 {
    let grid = text_grid();
    if grid > 0.0 {
        (v * grid).round() / grid
    } else {
        v
    }
}

pub fn pixel_size(want: f32) -> f32 {
    let grid = text_grid();
    if grid > 0.0 {
        (want * grid).round().max(1.0) / grid
    } else {
        want
    }
}

#[inline]
pub fn animations() -> bool {
    theme().animations
}

#[derive(Clone, Copy, Debug)]
pub struct Glide {
    pub now: f32,
    pub goal: f32,
}

impl Glide {
    pub fn at(now: f32) -> Glide {
        Glide { now, goal: now }
    }

    pub fn settle(&mut self, max: f32, dt_ms: f32, tau_ms: f32) {
        self.goal = self.goal.clamp(0.0, max);
        approach(&mut self.now, self.goal, dt_ms, tau_ms);
        if (self.now - self.goal).abs() < 0.05 {
            self.now = self.goal;
        }
    }
}

pub fn approach(value: &mut f32, target: f32, dt_ms: f32, tau_ms: f32) {
    if !animations() || !value.is_finite() {
        *value = target;
    } else {
        *value += (target - *value) * (1.0 - (-dt_ms / tau_ms).exp());
    }
}

pub fn set_frame_time(now: Option<std::time::Instant>) {
    FRAME.with(|f| f.time.set(now));
}

pub fn frame_now() -> std::time::Instant {
    FRAME
        .with(|f| f.time.get())
        .unwrap_or_else(std::time::Instant::now)
}

pub fn progress(since: std::time::Instant, ms: f32) -> f32 {
    if !animations() {
        return 1.0;
    }
    let now = frame_now();
    let t = (now.saturating_duration_since(since).as_secs_f32() * 1000.0 / ms).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn rgba(hex: u32, a: f32) -> [f32; 4] {
    let acc = accent();
    if acc != DEFAULT_ACCENT
        && let Some([r, g, b]) = tint_grey(hex, acc)
    {
        return [r, g, b, a];
    }
    [
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
        a,
    ]
}

pub const DEFAULT_ACCENT: u32 = 0xEB452C;
pub const ACCENTS: [(&str, u32); 8] = [
    ("red", DEFAULT_ACCENT),
    ("pink", 0xFF5FA2),
    ("purple", 0xC77DFF),
    ("blue", 0x4FB4FF),
    ("teal", 0x5EE6C8),
    ("green", 0x86E05A),
    ("yellow", 0xFFD34D),
    ("orange", 0xFF8A3D),
];

#[inline]
pub fn accent() -> u32 {
    theme().accent
}

pub fn themed(default: u32, toward: u32, t: f32) -> u32 {
    let acc = accent();
    if acc == DEFAULT_ACCENT {
        return default;
    }
    let ch = |hex: u32, s: u32| ((hex >> s) & 0xff) as f32;
    [16, 8, 0].into_iter().fold(0, |out, s| {
        out | (((ch(acc, s) + (ch(toward, s) - ch(acc, s)) * t).round() as u32) << s)
    })
}

pub(super) fn tint_grey(hex: u32, acc: u32) -> Option<[f32; 3]> {
    let (r, g, b) = ((hex >> 16) & 0xff, (hex >> 8) & 0xff, hex & 0xff);
    if r != g || b <= r || b - r > 0x20 {
        return None;
    }
    let a = [(acc >> 16) & 0xff, (acc >> 8) & 0xff, acc & 0xff].map(|c| c as f32 / 255.0);
    let (lo, hi) = (a[0].min(a[1]).min(a[2]), a[0].max(a[1]).max(a[2]));
    let cast = (b - r) as f32 / 255.0;
    let mean = r as f32 / 255.0 + cast / 3.0;
    if hi - lo < 0.01 {
        return Some([mean; 3]);
    }
    let dir = a.map(|c| (c - lo) / (hi - lo));
    let dir_mean = (dir[0] + dir[1] + dir[2]) / 3.0;
    let k = cast * 1.8;
    Some(dir.map(|d| (mean + k * (d - dir_mean)).clamp(0.0, 1.0)))
}

pub fn rotate_hue(hex: u32, degrees: f32) -> u32 {
    let [r, g, b] = [(hex >> 16) & 0xff, (hex >> 8) & 0xff, hex & 0xff].map(|c| c as f32 / 255.0);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    let h = if d == 0.0 {
        0.0
    } else if hi == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if hi == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let h = (h + degrees).rem_euclid(360.0);
    let x = d * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (d, x, 0.0),
        1 => (x, d, 0.0),
        2 => (0.0, d, x),
        3 => (0.0, x, d),
        4 => (x, 0.0, d),
        _ => (d, 0.0, x),
    };
    [r, g, b]
        .into_iter()
        .fold(0, |out, c| (out << 8) | ((c + lo) * 255.0).round() as u32)
}

pub fn clear_colour() -> [f64; 3] {
    let [r, g, b, _] = rgba(0x121219, 1.0);
    [r as f64, g as f64, b as f64]
}

pub fn accent_name(hex: u32) -> String {
    ACCENTS
        .iter()
        .find(|a| a.1 == hex)
        .map_or_else(|| format!("#{hex:06x}"), |a| a.0.to_string())
}

pub fn parse_accent(s: &str) -> Option<u32> {
    let s = s.trim();
    ACCENTS
        .iter()
        .find(|a| a.0.eq_ignore_ascii_case(s))
        .map(|a| a.1)
        .or_else(|| {
            let h = s.strip_prefix('#')?;
            (h.len() == 6)
                .then(|| u32::from_str_radix(h, 16).ok())
                .flatten()
        })
}

pub(super) const CLEAR: [f32; 4] = [0.0; 4];
