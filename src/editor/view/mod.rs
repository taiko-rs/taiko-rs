use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use super::state::{Editor, Tool};
use super::tools::{GimmickTool, Target};
use crate::audio::Track;
use crate::game::Play;
use crate::hit::Canvas;
use crate::render::rgba;

mod actions;
mod background;
mod chrome;
mod clips;
mod cmd;
pub mod collab;
mod collab_panel;
mod curves;
mod draw;
mod gizmo;
mod help;
mod keyboard;
mod keys;
mod lines;
mod look;
mod manual;
mod manual_text;
mod menu;
mod motion;
mod nodes;
mod panel;
mod playback;
mod pointer;
mod preview;
mod resnap;
mod run;
mod setup;
mod snap;
mod strip;
mod timing_panel;
mod timing_win;
mod upload;

#[cfg(test)]
mod tests;
#[cfg(test)]
pub use chrome::FRIENDS_CHIP_ROOM;
use clips::{CF, FxAct};
use cmd::Cmd;
pub use cmd::Mode;
use curves::{SAct, SF};
use keys::{KAct, KF};
use lines::TAct;
use nodes::NAct;
use panel::{GFlag, GParam};

pub type TrackResult = Result<Arc<Track>, String>;

#[derive(Clone, Copy, Default)]
pub struct Keys {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

pub enum KeyResult {
    Handled,
    /// Unhandled by the editor; let global game shortcuts handle it.
    Pass,
    Exit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Bpm,
    Sv,
    /// Rate multiplier applied to all selected green lines.
    SvTimes,
    Volume,
    Meter,
    Time,
    Sample,
    Index,
    S(SF),
    Fx(CF),
    Key(KF),
    FxText,
    Meta(crate::editor::setup::Key),
    Say(collab::Say),
    Playhead,
    GroupName(usize),
}

pub(super) fn text_max(f: Field) -> usize {
    match f {
        Field::Meta(k) => k.max_len(),
        Field::Say(_) => collab::SAY_MAX,
        Field::Playhead => 40,
        Field::GroupName(_) => crate::tko::gimmick::MAX_NAME,
        _ => crate::tko::clips::MAX_TEXT,
    }
}

impl Field {
    pub(super) fn is_text(self) -> bool {
        match self {
            Field::FxText | Field::Say(_) | Field::Playhead | Field::GroupName(_) => true,
            Field::Meta(k) => k.is_text(),
            _ => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Btn {
    Clock,
    CopyTime,
    Resnap,
    Rs(resnap::RsAct),
    AddRed,
    AddGreen,
    Kiai,
    Omit,
    Dec(Field),
    Inc(Field),
    Edit(Field),
    GPage(u8),
    GTool(GimmickTool),
    GStep(GParam, i32),
    GFlag(GFlag),
    GApply(Target),
    GPreview,
    GKeep,
    GCancel,
    GBase,
    K(KAct),
    Fx(FxAct),
    M(motion::MAct),
    N(NAct),
    T(TAct),
    Snap(snap::SnapAct),
    S(SAct),
    C(Cmd),
    U(upload::UpAct),
    Man(manual::ManAct),
    /// Index in `MENUS`.
    Menu(usize),
    TourNext,
    TourBack,
    TourSkip,
    Line(u64),
    TwFilter(u8),
    TwBar,
    Collab(collab::CollabAct),
}

#[derive(Clone, Copy)]
enum Drag {
    None,
    Scrub,
    Box {
        from: f64,
        to: f64,
        down_x: f32,
        moved: bool,
        add: bool,
        y0: f32,
    },
    StripLines {
        anchor: u64,
        grab: f64,
        down_x: f32,
        moved: bool,
    },
    StripBox {
        from: f64,
        to: f64,
        y0: f32,
        down_x: f32,
        moved: bool,
        add: bool,
    },
    Move {
        anchor: u64,
        grab: f64,
        cycle: bool,
        down_t: f64,
    },
    Resize {
        id: u64,
    },
    Place {
        start: f64,
        swell: bool,
        from_x: f32,
    },
    Slide {
        from_x: f32,
        start: f64,
        left: bool,
    },
    Overview,
    TwScroll,
    Lines {
        anchor: u64,
    },
    GBox {
        from: (f32, f32),
        to: (f32, f32),
    },
    Key {
        index: usize,
        copy: bool,
        down: (f32, f32),
        moved: bool,
    },
    KBox {
        t0: f64,
        y0: f32,
        t1: f64,
        y1: f32,
        add: bool,
    },
    Node {
        id: u32,
        dx: f32,
        dy: f32,
    },
    Wire {
        from: u32,
    },
    Pan {
        last: (f32, f32),
    },
    Brush {
        t0: f64,
        v0: f64,
        t1: f64,
        v1: f64,
    },
    Handle {
        end: bool,
    },
    FxNew {
        row: u8,
        from: f64,
        to: f64,
    },
    FxMove {
        id: u32,
        grab: f64,
        copy: bool,
    },
    FxEdge {
        id: u32,
        end: bool,
    },
    FxBox {
        t0: f64,
        y0: f32,
        t1: f64,
        y1: f32,
        add: bool,
    },
    Gizmo {
        grip: gizmo::Grip,
        from: (f32, f32),
        at: (f64, f64, f64, f64),
        t: f64,
        layer: Option<u32>,
    },
    PathPoint {
        group: usize,
        point: usize,
        from: [f64; 2],
    },
    BeforeKey {
        group: usize,
        index: usize,
    },
}

pub(super) fn tools() -> [(&'static str, &'static str, Tool); 4] {
    [
        ("1", tr!("Select"), Tool::Select),
        ("2", tr!("Note"), Tool::Note),
        ("3", tr!("Roll"), Tool::Roll),
        ("4", tr!("Denden"), Tool::Swell),
    ]
}

pub(super) const RATES: [u32; 4] = [25, 50, 75, 100];

pub(super) const NOTE_R: f32 = 12.0;
pub(super) const TAIL_GRAB: f32 = 7.0;
pub(super) const BIG_R: f32 = 16.0;
pub(super) const FAKE_ROW: f32 = 22.0;
pub(super) const FAKE_SCALE: f32 = 0.6;
pub(super) const DON: u32 = 0xEB452C;
pub(super) const KAT: u32 = 0x438EAD;
pub(super) const ROLL: u32 = 0xFCB806;
pub(super) const SWELL: u32 = 0xF58A2A;
pub(super) const RED_LINE: u32 = 0xE2463C;
pub(super) const GREEN_LINE: u32 = 0x4FD16B;

#[derive(Clone, Copy, Default)]
pub struct Layout {
    pub menu: [f32; 4],
    pub modes: [f32; 4],
    pub preview: [f32; 4],
    pub inspector: [f32; 4],
    pub timeline: [f32; 4],
    pub palette: [f32; 4],
    pub graph: [f32; 4],
    pub nodes: [f32; 4],
    pub strip: [f32; 4],
    pub overview: [f32; 4],
    pub status: [f32; 4],
    /// Empty while the F6 timing window is closed.
    pub window: [f32; 4],
}

pub(super) const METRONOME_BAKE_MS: f64 = 45_000.0;
pub(super) const MARK_COL: u32 = 0xB36BFF;
pub(super) const PREVIEW_COL: u32 = 0x5FD38A;
pub(super) const RULER: f32 = 14.0;

impl Layout {
    pub fn new(w: f32, mode: Mode, windowed: bool) -> Layout {
        let ph = 158.0;
        let pw = ph * 16.0 / 9.0;
        let top = 44.0;
        let low = top + ph + 6.0;
        let (tl_h, gap) = if mode == Mode::Timing || mode == Mode::Effects {
            (96.0, 4.0)
        } else {
            (146.0, 4.0)
        };
        let graph_y = low + tl_h + gap;
        let graph_h = 430.0 - graph_y;
        if windowed {
            let low = 322.0;
            return Layout {
                menu: [0.0, 0.0, w, 14.0],
                modes: [8.0, 17.0, w - 16.0, 22.0],
                window: [8.0, top, w - 16.0, low - top - 6.0],
                palette: [8.0, low, 30.0, 108.0],
                timeline: [42.0, low, w - 50.0, 108.0],
                overview: [8.0, 434.0, w - 16.0, 9.0],
                status: [8.0, 447.0, w - 16.0, 30.0],
                ..Layout::default()
            };
        }
        Layout {
            menu: [0.0, 0.0, w, 14.0],
            modes: [8.0, 17.0, w - 16.0, 22.0],
            preview: [8.0, top, pw, ph],
            inspector: [pw + 16.0, top, (w - pw - 24.0).max(120.0), ph],
            palette: [8.0, low, 30.0, tl_h],
            timeline: [42.0, low, w - 50.0, tl_h],
            graph: [8.0, graph_y, w - 16.0, graph_h],
            strip: [8.0, low, w - 16.0, 20.0],
            nodes: [8.0, low + 24.0, w - 16.0, 430.0 - low - 24.0],
            overview: [8.0, 434.0, w - 16.0, 9.0],
            status: [8.0, 447.0, w - 16.0, 30.0],
            window: [0.0; 4],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Modal {
    Leave,
    Upload,
    Manual,
    Setup,
    Resnap,
    Background,
}

pub struct View {
    pub ed: Editor,
    pub collab: Option<Box<super::collab::session::Session>>,
    pub link: Option<taiko_proto::mapping::Link>,
    pub relink: Option<collab::Relink>,
    pub sessions: bool,
    session_wanted: Option<taiko_proto::mapping::Mode>,
    picking_mode: bool,
    chat_seen: u64,
    chat_popup: Option<(u32, String, Instant)>,
    chat_ping: bool,
    saves: u32,
    refused: Option<(String, Instant)>,
    asked_host_at: Option<Instant>,
    left_session: Option<collab::LeftSession>,
    session_pick: taiko_proto::mapping::Mode,
    session_win: [f32; 4],
    panel_tips_from: usize,
    panel_scroll: f32,
    give_pick: Option<collab::GivePick>,
    armed: Option<(collab::Armed, Instant)>,
    pub entry: usize,
    pub track: Option<Arc<Track>>,
    track_rx: Option<Receiver<TrackResult>>,
    wave: Option<Arc<super::wave::Wave>>,
    wave_rx: Option<Receiver<super::wave::Wave>>,
    pub wave_on: bool,
    pub metronome: bool,
    met_until: Option<f64>,
    pub left_pan: bool,
    audio_rate: f64,
    /// Playback speed percentage (e.g., 100 = 1.0x).
    pub rate: u32,
    pub want_rate: Option<f64>,
    play_when_loaded: bool,
    show: Option<std::path::PathBuf>,
    renamed: Option<(std::path::PathBuf, std::path::PathBuf)>,
    export_rx: Option<Receiver<Result<std::path::PathBuf, String>>>,
    bg_ask: Option<std::path::PathBuf>,
    bg_pick: Option<background::Pick>,
    game: Option<Box<Play>>,
    game_err: Option<String>,
    stale: Option<Instant>,
    stale_remote: bool,
    shown: f64,
    playing: Option<(Instant, f64)>,
    last_played: f64,
    reseek: bool,
    sought: Instant,
    /// Left edge of the timeline in ms.
    pub view_start: f64,
    /// Horizontal timeline scale in ms per virtual pixel.
    pub ms_per_px: f64,
    drag: Drag,
    buttons: Vec<([f32; 4], Btn)>,
    pub layout: Layout,
    pub status: String,
    pub sel_line: Option<u64>,
    typing: Option<(Field, String)>,
    typing_fresh: bool,
    text_edit: Option<(Field, crate::text_input::TextInput)>,
    setup_stars: Option<(u64, Option<f64>)>,
    want_test: Option<Option<f64>>,
    want_new_diff: Option<bool>,
    want_open: Option<(std::path::PathBuf, Option<String>)>,
    mouse: (f32, f32),
    pub width: f32,
    pub mode: Mode,
    g_page: u8,
    g_tool: GimmickTool,
    g_pending: bool,
    k_field: bool,
    k_group: usize,
    k_prop: usize,
    k_sel: Option<usize>,
    k_many: Vec<usize>,
    k_base: Vec<crate::tko::track::Key>,
    k_base_picked: Vec<usize>,
    k_click: Option<usize>,
    fx_sel: Option<u32>,
    fx_armed: Option<usize>,
    fx_tab: crate::editor::clips::Shelf,
    fx_many: Vec<u32>,
    fx_top: u8,
    fx_scroll: f32,
    fx_scroll_for: Option<u32>,
    fx_page_most: f32,
    fx_drop: Option<(u8, [f32; 4])>,
    snap_pop: Option<snap::Pop>,
    snap_anchor: [f32; 4],
    pub snap_presets: Vec<crate::editor::snaps::SnapPreset>,
    /// Index into `snap_presets`, or `None` for the built-in "All".
    pub snap_active: Option<usize>,
    pub snap_dirty: bool,
    fx_orig: Vec<(u32, f64, f64, u8)>,
    fx_click: Option<u32>,
    fx_end: bool,
    m_group: Option<usize>,
    m_copied: Option<crate::editor::motion::Motion>,
    m_click: Option<(Instant, (f32, f32))>,
    m_pick_at: Option<(Instant, usize)>,
    m_tab: u8,
    m_prop: usize,
    m_graph: [f32; 4],
    m_key: Option<usize>,
    m_scroll: f32,
    m_page_most: f32,
    m_scroll_tab: u8,
    m_first: usize,
    m_first_for: Option<usize>,
    m_strip: [f32; 4],
    m_strip_shown: usize,
    k_copied: Option<Vec<crate::tko::track::Key>>,
    copied_stamp: Option<String>,
    fx_live: Vec<(usize, f64)>,
    k_ease: crate::tko::track::Ease,
    k_frozen: Option<(f64, f64)>,
    n_sel: Option<u32>,
    n_pan: (f32, f32),
    n_zoom: f32,
    n_cat: usize,
    n_pick: Option<nodes::Pick>,
    n_pick_group: usize,
    n_typing: Option<(usize, String)>,
    k_tab: usize,
    n_clip: usize,
    menu: Option<usize>,
    modal: Option<Modal>,
    pub(crate) upload: upload::UploadUi,
    manual: manual::ManualUi,
    pub account: Option<String>,
    exit: bool,
    sheet: bool,
    tw: bool,
    tw_filter: u8,
    tw_scroll: usize,
    tw_seen: Option<u64>,
    tw_bar: [f32; 4],
    tour: Option<usize>,
    tour_ended: bool,
    tips: Vec<([f32; 4], String)>,
    moved_at: Instant,
    modal_from: usize,
    roll_start: Option<f64>,
    last_click: Option<(Instant, u64)>,
    g_click: Option<(Instant, (f32, f32))>,
    g_down: (f32, f32),
    revert_armed: bool,
    status_seen: String,
    status_at: Instant,
    overlay_rect: [f32; 4],
    rs_opts: crate::editor::resnap::SnapOpts,
    #[allow(clippy::type_complexity)]
    rs_plan: Option<(
        (
            u64,
            crate::editor::resnap::SnapOpts,
            std::collections::BTreeSet<u64>,
        ),
        crate::editor::resnap::SnapPlan,
    )>,
    pub(crate) sel_extra: std::collections::BTreeSet<u64>,
    line_origin: Vec<(u64, f64, f64)>,
    g_frozen: Option<(f64, f64)>,
    held: Keys,
    svt: curves::SvtUi,
    last_tick: Option<Instant>,
    seek_to: Option<f64>,
    view_to: Option<f64>,
    glide_tick: Option<Instant>,
    wheel_chain: Option<(f64, Instant)>,
}

fn fmt_time(ms: f64) -> String {
    let neg = ms < 0.0;
    let ms = ms.abs().round() as u64;
    format!(
        "{}{}:{:02}.{:03}",
        if neg { "-" } else { "" },
        ms / 60_000,
        ms / 1000 % 60,
        ms % 1000
    )
}

pub(super) fn time_stamp(ms: f64) -> String {
    format!("{} - ", crate::editor::collab::session::stamp(ms))
}

pub(super) fn parse_time(text: &str) -> Option<f64> {
    if let Some(t) = crate::editor::collab::session::first_stamp(text) {
        return Some(t);
    }
    let t = text.trim();
    let (neg, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest.trim()),
        None => (false, t),
    };
    let ms = match t.split_once(':') {
        Some((min, sec)) => {
            let min: u64 = min.trim().parse().ok()?;
            let sec: f64 = sec.trim().parse().ok()?;
            if !(0.0..60.0).contains(&sec) {
                return None;
            }
            min as f64 * 60_000.0 + sec * 1000.0
        }
        None => t.parse::<f64>().ok().filter(|v| v.is_finite())?,
    };
    Some(if neg { -ms } else { ms }.round())
}

fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3]
}

fn hint_lines(size: f32, max_w: f32, parts: &[&str]) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for part in parts {
        match lines.last_mut() {
            Some(line) if Canvas::text_width(size, &format!("{line}   {part}")) <= max_w => {
                line.push_str("   ");
                line.push_str(part);
            }
            _ => lines.push(Canvas::fit(size, max_w, part)),
        }
    }
    lines
}

fn draw_preview_hint(c: &mut Canvas, r: [f32; 4], parts: &[&str]) {
    const SIZE: f32 = 5.5;
    let [fx, fy, fw, fh] = r;
    let lines = hint_lines(SIZE, fw - 8.0, parts);
    let step = Canvas::text_height(SIZE) + 2.0;
    let mut y = fy + fh - 9.0 - step * lines.len().saturating_sub(1) as f32;
    for line in &lines {
        c.text(fx + 4.0, y, SIZE, rgba(0xffffff, 0.8), line);
        y += step;
    }
}

impl View {
    pub fn open(path: std::path::PathBuf, entry: usize) -> Result<View, String> {
        let ed = Editor::open(path)?;
        let mut v = View {
            ed,
            collab: None,
            link: None,
            relink: None,
            sessions: false,
            session_wanted: None,
            picking_mode: false,
            chat_seen: 0,
            chat_popup: None,
            chat_ping: false,
            saves: 0,
            refused: None,
            asked_host_at: None,
            left_session: None,
            session_pick: taiko_proto::mapping::Mode::Collab,
            session_win: [0.0; 4],
            panel_tips_from: 0,
            panel_scroll: 0.0,
            give_pick: None,
            armed: None,
            entry,
            track: None,
            track_rx: None,
            wave: None,
            wave_rx: None,
            wave_on: true,
            metronome: false,
            met_until: None,
            left_pan: false,
            audio_rate: 48000.0,
            rate: 100,
            want_rate: None,
            play_when_loaded: false,
            show: None,
            renamed: None,
            export_rx: None,
            bg_ask: None,
            bg_pick: None,
            game: None,
            game_err: None,
            stale: Some(Instant::now()),
            stale_remote: false,
            shown: f64::NAN,
            playing: None,
            last_played: 0.0,
            reseek: false,
            sought: Instant::now(),
            view_start: 0.0,
            ms_per_px: 4.0,
            drag: Drag::None,
            buttons: Vec::new(),
            layout: Layout::new(853.0, Mode::Compose, false),
            status: String::new(),
            sel_line: None,
            typing: None,
            typing_fresh: false,
            text_edit: None,
            setup_stars: None,
            want_test: None,
            want_new_diff: None,
            want_open: None,
            mouse: (0.0, 0.0),
            width: 853.0,
            mode: Mode::Compose,
            g_page: 0,
            g_tool: GimmickTool::BarlineNote,
            g_pending: false,
            k_field: true,
            k_group: 0,
            k_prop: 0,
            k_sel: None,
            k_many: Vec::new(),
            k_base: Vec::new(),
            k_base_picked: Vec::new(),
            k_click: None,
            fx_sel: None,
            fx_armed: None,
            fx_tab: crate::editor::clips::Shelf::Move,
            fx_many: Vec::new(),
            fx_top: 0,
            fx_scroll: 0.0,
            fx_scroll_for: None,
            fx_page_most: 0.0,
            fx_drop: None,
            snap_pop: None,
            snap_anchor: [0.0; 4],
            snap_presets: Vec::new(),
            snap_active: None,
            snap_dirty: false,
            fx_orig: Vec::new(),
            fx_click: None,
            fx_end: false,
            m_group: None,
            m_copied: None,
            m_click: None,
            m_pick_at: None,
            m_tab: 0,
            m_prop: 0,
            m_graph: [0.0; 4],
            m_key: None,
            m_scroll: 0.0,
            m_page_most: 0.0,
            m_scroll_tab: 0,
            m_first: 0,
            m_first_for: None,
            m_strip: [0.0; 4],
            m_strip_shown: 0,
            k_copied: None,
            copied_stamp: None,
            fx_live: Vec::new(),
            k_ease: crate::tko::track::Ease::Linear,
            k_frozen: None,
            n_sel: None,
            n_pan: (0.0, 0.0),
            n_zoom: 1.0,
            n_cat: 0,
            n_pick: None,
            n_pick_group: 0,
            n_typing: None,
            k_tab: 0,
            n_clip: 0,
            menu: None,
            modal: None,
            upload: upload::UploadUi::default(),
            manual: manual::ManualUi::default(),
            account: None,
            exit: false,
            sheet: false,
            tw: false,
            tw_filter: 0,
            tw_scroll: 0,
            tw_seen: None,
            tw_bar: [0.0; 4],
            tour: None,
            tour_ended: false,
            tips: Vec::new(),
            moved_at: Instant::now(),
            modal_from: 0,
            roll_start: None,
            last_click: None,
            g_click: None,
            g_down: (0.0, 0.0),
            revert_armed: false,
            status_seen: String::new(),
            status_at: Instant::now(),
            overlay_rect: [0.0; 4],
            rs_opts: Default::default(),
            rs_plan: None,
            sel_extra: Default::default(),
            line_origin: Vec::new(),
            g_frozen: None,
            held: Keys::default(),
            svt: curves::SvtUi::new(),
            last_tick: None,
            seek_to: None,
            view_to: None,
            wheel_chain: None,
            glide_tick: None,
        };
        v.follow(true);
        Ok(v)
    }

    pub fn label(&self) -> String {
        let c = &self.ed.chart;
        format!(
            "{} - {} [{}]",
            c.get_key("Metadata", "Artist").unwrap_or_default(),
            c.get_key("Metadata", "Title").unwrap_or_default(),
            c.get_key("Metadata", "Version").unwrap_or_default()
        )
    }

    pub fn set_track_loader(&mut self, rx: Receiver<TrackResult>, audio_rate: f64) {
        self.track_rx = Some(rx);
        self.audio_rate = audio_rate;
    }

    pub fn take_folder_request(&mut self) -> Option<std::path::PathBuf> {
        self.show.take()
    }

    pub fn take_renamed(&mut self) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
        self.renamed.take()
    }

    /// Returns and clears the requested test-play start time in ms, or `Some(None)` to start from the beginning.
    pub fn take_test_play(&mut self) -> Option<Option<f64>> {
        self.want_test.take()
    }

    /// Returns and clears whether a new difficulty was requested (`true` copies notes, `false` keeps timing only).
    pub fn take_new_difficulty(&mut self) -> Option<bool> {
        self.want_new_diff.take()
    }

    pub fn take_open(&mut self) -> Option<(std::path::PathBuf, Option<String>)> {
        self.want_open.take()
    }

    pub fn take_left_session(&mut self) -> Option<collab::LeftSession> {
        self.left_session.take()
    }

    pub fn take_chat_ping(&mut self) -> bool {
        std::mem::take(&mut self.chat_ping)
    }

    pub fn take_saves(&mut self) -> u32 {
        std::mem::take(&mut self.saves)
    }

    pub fn take_rate_request(&mut self) -> Option<f64> {
        self.want_rate.take()
    }

    pub(super) fn speed(&self) -> f64 {
        self.rate as f64 / 100.0
    }
}
