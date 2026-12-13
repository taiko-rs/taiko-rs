// First, so `tr!` is there for every module after it.
#[macro_use]
extern crate taiko_proto;

#[allow(unused_macros)]
macro_rules! eprintln {
    () => {
        $crate::app::crash::write_stderr_line(::std::format_args!(""))
    };
    ($($arg:tt)*) => {
        $crate::app::crash::write_stderr_line(::std::format_args!($($arg)*))
    };
}
use taiko_proto::lang;
mod admin;
#[cfg(target_os = "android")]
mod android;
mod app;
mod audio;
mod audiolog;
use taiko_logic::autoplay;
mod avatars;
mod beatmap;
#[cfg(test)]
mod beatmap_tests;
mod browse;
mod calibrate;
mod changelog;
use taiko_proto::changelog_entry;
mod clipboard;
mod collections;
mod text_fields;
mod text_input;
use taiko_logic::clock;
mod config;
mod cursor;
mod custom;
mod debug;
use taiko_logic::difficulty;
mod discord;
mod download;
mod drum_nav;
mod editor;
#[cfg(test)]
mod editor_friends_tests;
#[cfg(test)]
mod editor_test_play_tests;
mod eggs;
mod epic;
mod folder_watch;
#[cfg(test)]
mod mapping_rejoin_tests;
use taiko_logic::font;
mod game;
use taiko_logic::genres;
mod backdrop;
mod guide;
mod hit;
mod hud;
mod hud_edit;
mod idle;
pub mod journey;
mod keys;
mod layout;
#[cfg(test)]
mod layout_tests;
mod library;
mod library_indices;
mod library_refresh;
mod link;
mod logo;
mod map_trash;
mod mapguessr;
mod mapinfo;
mod mapping_sessions;
mod medal_sound;
mod medals;
mod media;
mod menu;
mod menu_notes;
mod menu_shift;
mod mobile;
mod mod_setup;
use taiko_logic::mods;
mod last_man;
#[cfg(test)]
mod mods_tests;
mod mp_state;
mod multiplayer;
use mod_setup::multiverse::LookText as _;
mod multiverse;
use taiko_proto::net;
mod od_override;
mod offline;
use taiko_proto::online;
mod card_pictures;
mod clears;
#[cfg(all(test, feature = "gpu-tests"))]
mod frames_gpu;
mod online_state;
mod osudb;
mod pad;
#[cfg(test)]
mod perf_audit;
mod pictures;
mod player;
mod playlist;
mod pp;
#[cfg(test)]
mod pp_tests;
mod preview;
mod profile;
#[cfg(test)]
mod regression;
mod render;
#[cfg(test)]
mod results_tests;
mod score_outbox;
mod scores;
mod screens;
mod season;
use taiko_logic::library::search;
mod services;
mod setstatus;
mod settings;
mod settings_registry;
mod settings_search;
mod settings_state;
#[cfg(test)]
mod settings_tests;
mod shapeshift;
mod shots;
mod skin;
mod social;
mod social_state;
mod splash;
mod stars;
mod store;
mod stream;
mod style;
mod support;
mod system_font;
mod tact;
mod terms;
mod tja_maps;
#[doc(hidden)]
pub mod tko;
mod ui;
mod update;
mod ura;
mod video;
mod volume;
mod wanted_charts;
#[cfg(target_os = "linux")]
mod wayland_dnd;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::{ElementState, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

use audio::{Engine, Track};
use beatmap::Beatmap;
use config::{Config, FPS_CAPS, RATE_RANGE};
use game::{Game, PAUSE_ITEMS, Play};
use hit::Canvas;
use layout::{Area, Grip};
use library::Entry;
use mods::Mods;
use net::ItemText;
use render::{PresentChoice, Renderer, accent, rgba, themed};
use settings::{Choices, Dropdown, Edit, Item, Kind, PresetAction, SettingsUi};
use ui::{Results, Select, SelectAction};
use winit::window::CursorIcon;

use app::confirm::ConfirmModal;
use app::crash::{CRASH_SCENE, SEND_CRASH_REPORTS};
pub use app::gpu::graphics_backends;
use app::input::{ime_has_key, pointer_wake_px};
use app::run_loop::{FileDrag, UserEvent};
pub use app::shell::{desktop_main, recalc_pp};
use audio::sound;
use config::fresh_seed;
use download::{download_text, map_download};
use layout::draw_game_area;
use library::{
    Scanned, download_dir, find_map, find_score_map, load_plays, main_maps, song_inputs, start_scan,
};
use multiplayer::{lobby_seed, map_info, mod_settings, use_mod_settings};
use screens::editor_home::EditorHome;
use screens::fmt_time;
use screens::hud_editor::HudEdit;
use screens::loading::Loading;
use screens::lobby::Lobby;
use screens::map_editor::MapEditor;
use screens::menu::{restart_update_badge, update_badge, updating_badge};
use screens::mp_menu::MpMenu;
use screens::mp_play::MpPlay;
use screens::mp_results::MpResults;
use screens::mp_wait::MpWait;
use screens::play::{FAIL_RESTART_LINGER, PlayScreen, draw_spectate_all, pause_label, pause_width};
use screens::preview::Preview;
use screens::results::{ResultsScreen, results_job, results_title};
use screens::screen::Scene;
use screens::select::leaderboard::{
    BOARD_HEAD, BOARD_ROW, BoardLine, BoardScope, BoardShown, COLUMN_TAB_H, ColumnTab, ScopeView,
    draw_board_section, draw_column_tabs, draw_divider, draw_leaderboard, draw_online_leaderboard,
    draw_scope_menu, fetch_board, misses_and_age, section_rows,
};
use screens::select::presets::{draw_preset_deleting, draw_preset_naming, preset_key};
use screens::select::preview_chrome::{draw_analysis, draw_preview_chrome};
use screens::select::song_select::SongSelect;
use screens::settings::{
    SettingsScreen, browse_text, built_in_text, enter_to_start, none_text, off_text,
    offset_scale_name, on_text, parse_number, picking_text, scroll_in_select, short_path,
    size_char, type_path,
};
use screens::spectate::{Spectate, SpectateView};
use screens::video_edit::VideoEdit;
use screens::watch::Watch;
use services::jobs::Job;
#[cfg(not(windows))]
use services::system::file_uri;
use services::system::{map_url, open_url, profile_url};
use video::no_ffmpeg;

type Loaded = Result<(Beatmap, Arc<Track>), String>;

const MENU_BACKGROUND_FADE_MS: f32 = 900.0;
const SELECT_BG_BRIGHTNESS: f32 = 0.3;

const RESET_CONFIRM: Duration = Duration::from_secs(4);

const MUSIC_SEEK_MS: f64 = 5000.0;

const UPDATE_CHECK_EVERY: Duration = Duration::from_secs(30 * 60);

const CUSTOM_REFRESH: Duration = Duration::from_secs(2 * 60);
const ME_REFRESH: Duration = Duration::from_secs(60);
const ME_AFTER_SUBMIT: Duration = Duration::from_secs(2);
const TOTAL_FOLLOW: Duration = Duration::from_secs(30);
const TOTAL_FOLLOW_STEP: Duration = Duration::from_secs(3);

const WATCH_DELAY_MS: f64 = 2000.0;

struct WatchView {
    player: String,
    play: Option<online::SoloPlay>,
    entry: Option<usize>,
    rx: Job<Loaded>,
    game: Option<Box<Play>>,
    inputs: Vec<(f64, u8)>,
    clock: (f64, Instant, bool),
    held: bool,
    fetching: bool,
    looked: Option<Instant>,
    ending: Option<(f64, Instant)>,
    next: Option<WatchStart>,
}

struct WatchStart {
    play: online::SoloPlay,
    t: f64,
    paused: bool,
    inputs: Vec<(f64, u8)>,
}

impl WatchView {
    fn new(player: String) -> WatchView {
        WatchView {
            player,
            play: None,
            entry: None,
            rx: Job::idle(),
            game: None,
            inputs: Vec::new(),
            clock: (-1.0e9, Instant::now(), true),
            held: false,
            fetching: false,
            looked: None,
            ending: None,
            next: None,
        }
    }

    fn begin(&mut self, start: WatchStart) {
        self.play = Some(start.play);
        self.inputs = start.inputs;
        self.clock = (start.t, Instant::now(), start.paused);
        self.game = None;
        self.rx.cancel();
        self.entry = None;
        self.held = false;
        self.fetching = false;
        self.looked = None;
        self.ending = None;
        self.next = None;
    }

    fn their_time(&self) -> f64 {
        let (t, at, paused) = self.clock;
        let rate = self.play.as_ref().map(|p| p.map.rate).unwrap_or(1.0);
        if paused {
            t
        } else {
            t + at.elapsed().as_secs_f64() * 1000.0 * rate
        }
    }

    fn status(&self) -> String {
        match (&self.play, self.entry) {
            (None, _) => {
                let player = &self.player;
                tr!("waiting for {player} to play something...", "{player}が何かプレイするのを待っています...", "ждём, когда {player} начнёт играть..."; [] [player])
            }
            (Some(_), None) if self.fetching => {
                tr!("getting the map...", "譜面を取得中...", "получаем карту...").into()
            }
            (Some(_), None) => tr!(
                "looking for the map...",
                "譜面を探しています...",
                "ищем карту..."
            )
            .into(),
            (Some(_), Some(_)) => tr!("loading...", "読み込み中...", "загрузка...").into(),
        }
    }
}

struct Toast {
    text: String,
    lasts: Duration,
    until: Option<Instant>,
}

impl Toast {
    fn new(text: String, lasts: Duration) -> Toast {
        Toast {
            text,
            lasts,
            until: None,
        }
    }
}

pub(crate) const STARTUP_CHECK_TIMEOUT: Duration = Duration::from_millis(1800);
pub(crate) const STARTUP_CHECK_LABEL_DELAY: Duration = Duration::from_millis(250);
pub(crate) const RESTART_FADE: Duration = Duration::from_millis(350);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StartupUpdatePhase {
    Checking { started: Instant },
    Downloading { version: String },
}

#[derive(Clone, Debug)]
pub(crate) struct StartupUpdate {
    pub(crate) phase: StartupUpdatePhase,
}

impl StartupUpdate {
    pub(crate) fn checking(now: Instant) -> Self {
        Self {
            phase: StartupUpdatePhase::Checking { started: now },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RestartReason {
    Update,
    Renderer,
}

#[derive(Clone, Debug)]
pub(crate) struct Restarting {
    pub(crate) started: Instant,
    pub(crate) skip_splash: bool,
    pub(crate) from_startup: bool,
    pub(crate) reason: RestartReason,
}

struct FrameStats {
    last: Instant,
    frames: u32,
    window_start: Instant,
    fps: f64,
    worst_ms: f64,
    worst_acc: f64,
}

type SetCheck = (u32, Receiver<Result<(bool, Vec<PathBuf>), String>>);
type Board = Result<Vec<online::OnlineScore>, String>;
type BoardFetch = ((u64, bool), Receiver<Board>);
type LovedCall = (Receiver<Result<online::Reply, String>>, LovedAsk);

#[derive(Clone, Debug, PartialEq)]
enum LovedAsk {
    Maps,
    Sets,
    Change(u32, bool, Option<String>),
}
#[derive(Clone, Debug, PartialEq)]
enum EpicAsk {
    List,
    Change(online::EpicMap, bool),
}
type EpicCall = (EpicAsk, Result<online::Reply, String>);

#[derive(Default)]
struct EpicFx {
    spectrum: player::Spectrum,
    burst: epic::Burst,
}

type CustomKnown = (
    std::collections::HashMap<PathBuf, u32>,
    Vec<u32>,
    Option<Vec<u32>>,
);
type HostTransfer = (
    std::sync::mpsc::Sender<Option<Vec<u8>>>,
    Arc<std::sync::atomic::AtomicU64>,
);

type SimKey = (std::path::PathBuf, u64, u32, u64, mods::Mods, u64);

#[derive(Default)]
struct EmptySlots {
    ids: Arc<std::collections::HashMap<String, u32>>,
    pictures: Arc<std::collections::HashMap<String, (u32, f32)>>,
    colours: Arc<std::collections::HashMap<String, [f32; 3]>>,
}

struct State {
    cfg: Config,
    library: Vec<Entry>,
    library_indices: library_indices::LibraryIndices,
    select: Select,
    scene: Scene,
    play: Option<Box<Play>>,
    calibration_over: bool,
    behind: Option<Scene>,
    audio: Option<Engine>,
    toast: Option<Toast>,
    ime_preedit: String,
    drag_hover: Option<Instant>,
    stats: FrameStats,
    status: String,
    modifiers_shift: bool,
    modifiers_ctrl: bool,
    modifiers_alt: bool,
    modifiers_super: bool,
    volume: volume::Overlay,
    volume_save_at: Option<Instant>,
    splash: Option<splash::Splash>,
    main_menu: Option<menu::Menu>,
    pub(crate) journey: journey::Journey,
    menu_shift: Option<menu_shift::Shift>,
    song_routes: menu_notes::Drift,
    song_routes_drain: Option<(f64, f32)>,
    play_icon_at: Option<([f32; 2], f32)>,
    dice_roll: Option<Instant>,
    menu_eggs: eggs::MenuEggs,
    again: ura::Again,
    screen_fade: Option<f32>,
    shown_scene: Option<screens::screen::SceneKind>,
    menu_notes: menu_notes::Notes,
    pub(crate) season_date: Option<(u8, u8)>,
    pub(crate) event_clock: Option<u64>,
    music_seeked: Option<Instant>,
    guide: guide::Tour,
    reset_armed: Option<Instant>,
    player: Option<Box<player::Player>>,
    music_paused: bool,
    media: Option<media::Media>,
    media_told: Option<(usize, bool)>,
    window_handle: Option<usize>,
    updater: update::Updater,
    startup_update: Option<StartupUpdate>,
    restarting: Option<Restarting>,
    update_ready_notified: bool,
    hits: Vec<hit::HitBox>,
    input_focus: Option<text_input::Field>,
    text_input: text_input::TextInput,
    input_regions: Vec<text_input::Region>,
    input_drag: bool,
    input_engaged: bool,
    browse: browse::Browse,
    downloads: Vec<download::Job>,
    set_check: Option<SetCheck>,
    set_check_due: Option<(u32, Instant)>,
    #[cfg(target_os = "android")]
    imports_checked: Instant,
    #[cfg(target_os = "android")]
    keyboard: android::Keyboard,
    songs_dir: PathBuf,
    map_bin: map_trash::Bin,
    custom_dir: PathBuf,
    tja_dir: Option<PathBuf>,
    tja_imports: Vec<Job<(String, Result<PathBuf, String>)>>,
    preview_remote: bool,
    host_transfer: Option<HostTransfer>,
    host_map_asked: bool,
    host_asked_at: Option<Instant>,
    auto_fetched: Option<u64>,
    scores: Vec<scores::ScoreRow>,
    pp_backfill: Job<Vec<(PathBuf, f64)>>,
    pp_backfill_started: bool,
    submits: Vec<screens::results::Submission>,
    score_outbox: score_outbox::Outbox,
    resend_at: Instant,
    submit_keys: bool,
    tja_boards: bool,
    journey_supported: bool,
    wanted_charts: wanted_charts::WantedChartsSync,
    play_marks: bool,
    last_man_ghosts: bool,
    last_man_cheers: bool,
    last_man_open: Option<(u32, u64)>,
    last_man_rejoin: Option<last_man::Rejoin>,
    play_mark: Option<Receiver<Option<String>>>,
    pp_prepared: Job<Option<pp::Prepared>>,
    pub(crate) tja_lobby_files: bool,
    me: Option<(f64, Option<u32>)>,
    me_relax: Option<(f64, Option<u32>)>,
    me_for: String,
    me_fetch: Job<Result<online::Profile, String>>,
    me_due: Option<Instant>,
    total_follow: Option<(String, bool, Instant)>,
    board_online: bool,
    board_scope: BoardScope,
    board_scope_open: bool,
    column_preview: bool,
    profile: Option<profile::View>,
    medals: Option<medals::View>,
    unlock: medals::Unlock,
    changelog: Option<changelog::View>,
    pending_changelog: Option<changelog::View>,
    terms: Option<terms::View>,
    terms_kept: Option<u32>,
    online_boards: std::collections::HashMap<(u64, bool), (Instant, Board)>,
    board_fetch: Option<BoardFetch>,
    sim_pp: Option<(SimKey, Option<f64>)>,
    sim_pp_job: Job<(SimKey, Option<f64>)>,
    pending_replay: Option<scores::Replay>,
    pending_mods: Mods,
    mod_select: Option<usize>,
    universe_setup: Option<mod_setup::multiverse::Setup>,
    shapeshift_setup: Option<mod_setup::shapeshift::Setup>,
    random_setup: Option<String>,
    preset_naming: Option<String>,
    preset_deleting: Option<usize>,
    tact_setup: Option<mod_setup::tact::Setup>,
    od_setup: Option<mod_setup::od_override::Setup>,
    leaderboard: Vec<PathBuf>,
    board_scroll: usize,
    board_for: (u64, bool, bool, BoardScope, Option<mods::Mods>),
    board_max: usize,
    board_rect: Option<[f32; 4]>,
    select_scale: f32,
    select_left: f32,
    split_drag: Option<(hit::Hit, f32, f32)>,
    split_click: Option<(hit::Hit, Instant)>,
    online_leaderboard: Vec<online::OnlineScore>,
    export: Option<video::Export>,
    bg_changed: Option<Instant>,
    sprites_upload: Option<Arc<render::Atlas>>,
    avatars: avatars::Avatars,
    pictures: pictures::Pictures,
    card_pictures: card_pictures::CardPictures,
    admin: bool,
    server_move: Job<Option<(String, String)>>,
    trusted_server: fn(&str) -> bool,
    mapping_sessions: bool,
    mapping_join: Option<Box<mapping_sessions::MappingJoin>>,
    left_mapping: Option<editor::view::collab::LeftSession>,
    skin_loader: Option<skin::Loader>,
    skin_names_job: Job<Vec<String>>,
    skin_names: Vec<String>,
    skin_choice_step: i32,
    skin_preview_pending: bool,
    skin_key: Option<(skin::Key, std::sync::Weak<render::Atlas>)>,
    skin_map: Option<PathBuf>,
    skin_map_seen: Option<PathBuf>,
    focused: bool,
    pads: usize,
    right_scroll: bool,
    settings_level: Option<usize>,
    scrollbar_drag: bool,
    right_press: Option<(f32, f32, Option<hit::Hit>)>,
    list_drag: Option<ListDrag>,
    focus_seen: bool,
    mapinfo: Option<mapinfo::MapInfo>,
    mapinfo_sorted: bool,
    song_dirs: Vec<PathBuf>,
    osudb_rx: Job<Option<osudb::OsuDb>>,
    collections: Vec<collections::Collection>,
    collections_read: bool,
    db_status: std::collections::HashMap<PathBuf, u8>,
    set_status: std::collections::HashMap<u32, Option<String>>,
    set_status_tx: mpsc::Sender<(u32, Option<String>)>,
    set_status_rx: Receiver<(u32, Option<String>)>,
    pp_verdict: std::collections::HashMap<u32, bool>,
    pp_verdict_tx: mpsc::Sender<(u32, Option<bool>)>,
    pp_verdict_rx: Receiver<(u32, Option<bool>)>,
    verdict_asked: std::collections::HashMap<u32, Instant>,
    status_cache: setstatus::Cache,
    status_saved: Instant,
    status_resorted: Instant,
    status_new: bool,
    status_sweep_due: Option<Instant>,
    loved_call: Option<LovedCall>,
    loved_asked: bool,
    epic_call: Job<EpicCall>,
    epic_asked: bool,
    epic_fx: EpicFx,
    custom_call: Job<CustomKnown>,
    custom_asked: Option<Instant>,
    folder_watch: Option<folder_watch::Watch>,
    editor_back: Option<Box<editor::view::View>>,
    test_auto: bool,
    playing: Option<(f64, Option<online::PlayedMap>)>,
    play_attempt: Option<LiveAttempt>,
    session_play_ms: f64,
    last_key: (KeyCode, Instant),
    retry_hold: Option<(KeyCode, Instant)>,
    pending_restart: Option<RestartDelay>,
    menu_screen_seen: Option<u8>,
    menu_changed_at: Option<Instant>,
    replay_speed: f64,
    replay_speed_wanted: f64,
    replay_speed_rx: Job<ReplayMusic>,
    select_zone: drum_nav::Zone,
    select_rows: drum_nav::Rows,
    status_wait: Option<(u32, Instant)>,
    lobby_lookup: Job<Result<download::SetInfo, String>>,
    custom_move: Job<screens::select::move_custom::MoveJob>,
    custom_move_looked: bool,
    score_link: Option<ScoreLink>,
    set_link: Option<SetLink>,
    scene_kind: Option<screens::screen::SceneKind>,
    scene_since: Instant,
    scrubbing: Option<(Instant, f64)>,
    auto: bool,
    shots: Option<debug::ShotPlan>,
    pending_screen_shots: Vec<&'static str>,
    exit_when_done: bool,
    quit: bool,
    quit_asked: bool,
    support: Option<support::Note>,
    quit_asked_at: Option<Instant>,
    confirm: Option<ConfirmModal>,
    crash: Option<String>,
    crash_sent: bool,
    screenshot_due: bool,
    smooth: Option<debug::Smoothness>,
    frame_acquired: Option<Instant>,
    pace_shift_ms: f64,
    seen_refresh_ms: Option<f64>,
    started: Instant,
    want_size: Option<(u32, u32)>,
    touch_used: bool,
    touch_drum_key: bool,
    pad_drum: Option<usize>,
    touch_mouse: Option<u64>,
    touch_flash: [Option<Instant>; 4],
    surface_swap: Option<(Option<wgpu::Surface<'static>>, u32, u32)>,
    present: PresentChoice,
    present_modes: Vec<PresentChoice>,
    refresh_hz: f64,
    settings_ui: SettingsUi,
    fullscreen: bool,
    adapter: String,
    input_script: Option<debug::InputScript>,
    wall_shots: Vec<f64>,
    mp: Option<multiplayer::Session>,
    mp_connecting: Option<multiplayer::Connecting>,
    mp_menu: multiplayer::Menu,
    mp_status: String,
    picking_lobby_map: bool,
    pick_to_edit: bool,
    guessr: Option<mapguessr::Guessr>,
    discord: Option<discord::Presence>,
    map_offsets: std::collections::HashMap<u64, f64>,
    play_offset: f64,
    social: social::Social,
    stream: Option<(usize, usize, Instant)>,
    presence: Option<discord::Activity>,
    presence_at: Option<Instant>,
    empty_slots: EmptySlots,
    scan: library_refresh::LibraryScan,
    folder_pick: Job<Result<Option<PathBuf>, String>>,
    folder_pick_for: Item,
    data_move: Option<DataMove>,
    play_when_scanned: bool,
    wheel_acc: f32,
    mouse: (f64, f64),
    grip: Option<(Grip, (f64, f64), Area)>,
    hover: Option<Grip>,
    window_w: f32,
    window_h: f32,
    real_window: (f32, f32),
    letterbox: Option<[u32; 4]>,
    mob: mobile::Ui,
    backgrounded: bool,
    #[cfg(target_os = "android")]
    music_service: bool,
    #[cfg(target_os = "android")]
    may_turn: bool,
    #[cfg(target_os = "android")]
    media_sent: Option<((PathBuf, bool, i64), f64, Instant)>,
    safe_insets: Option<[u32; 2]>,
    #[cfg(target_os = "android")]
    safe_asked: Option<Instant>,
    frame_clip: Option<(std::ops::Range<usize>, Area)>,
    preview: preview::Preview,
    stars: stars::Stars,
    potentials: pp::Potentials,
    hasher: library::Hasher,
    grades: scores::Grades,
    bg_brightness: f32,
    idle: idle::Idle,
    readout_rect: Option<[f32; 4]>,
    clicked_key: bool,
    replay_bar: Option<[f32; 4]>,
    replay_scrub: Option<Instant>,
    replay_bar_grow: f32,
    last_shot: Option<Arc<(u32, u32, Vec<u8>)>>,
    shot_upload: Option<(Receiver<Result<u128, String>>, ShotTo)>,
    shot_view: Option<ShotView>,
    mouse_moved_at: Instant,
    mouse_moved_from: (f64, f64),
    guides: Vec<layout::Guide>,
    hud_sample: Option<Box<game::Play>>,
    resolutions: Vec<(u32, u32)>,
    monitor_modes: Vec<(u32, u32)>,
    monitor_size: (u32, u32),
    window_request: Option<(u32, u32)>,
    want_attention: bool,
    window_resized_at: Option<Instant>,
}

struct ListDrag {
    from_y: f32,
    hit: hit::Hit,
    moved: bool,
}

const DRAG_START: f32 = 5.0;

struct DataMove {
    rx: Receiver<Result<(), String>>,
    done: Arc<std::sync::atomic::AtomicU64>,
    total: Arc<std::sync::atomic::AtomicU64>,
    to: Option<PathBuf>,
}

struct ExportView {
    size: (u32, u32),
    tx: std::sync::mpsc::SyncSender<Vec<u8>>,
    brightness: f32,
    clear: [f64; 3],
    blended: bool,
    last: bool,
}

struct ScoreLink {
    fetch: Job<Result<online::OnlineScore, String>>,
    score: Option<online::OnlineScore>,
    downloading: Option<Instant>,
}

const SCORE_LINK_WAIT: Duration = Duration::from_secs(300);

struct SetLink {
    custom: bool,
    id: u32,
    stage: SetLinkStage,
}

enum SetLinkStage {
    Local,
    Remote(Job<Result<Option<download::SetInfo>, String>>),
}

#[cfg(test)]
impl SetLink {
    fn is_busy(&self) -> bool {
        match &self.stage {
            SetLinkStage::Local => false,
            SetLinkStage::Remote(job) => job.is_busy(),
        }
    }
}

const AUDIO_BUFFERS: [u32; 6] = [64, 128, 256, 512, 1024, 2048];

const MIN_WINDOW: (f64, f64) = (640.0, 360.0);

const VSYNC_FRAMES: f64 = 2.0;

enum ShotTo {
    Friend(String),
    Lobby,
    Global,
}

struct ShotView {
    rx: Job<Result<shots::Pixels, String>>,
}

impl State {
    fn call_player_back(&mut self, sfx: audio::Sfx) {
        if !self.cfg.lobby_alerts {
            return;
        }
        if let Some(a) = &self.audio {
            a.sfx_at(sfx, 1.0);
        }
        if !self.focused {
            self.want_attention = true;
        }
    }

    fn toast(&mut self, text: String) {
        self.toast = Some(Toast::new(text, Duration::from_millis(1500)));
    }

    fn mid_song(&self) -> bool {
        self.in_song() || self.behind_settings().is_some_and(|prev| prev.plays_song())
    }

    fn idle_allowed(&self) -> bool {
        (self.scene.is_select() || self.scene.idle_allowed())
            && !self.quit_asked
            && self.confirm.is_none()
            && self.crash.is_none()
            && !self.startup_blocking()
            && self.settings_ui.binding.is_none()
    }

    fn idle_entry(&self) -> Option<&Entry> {
        let entry = match &self.player {
            Some(p) => p.list.entry(),
            None => self.offset_entry(),
        }?;
        self.library.get(entry)
    }

    fn idle_song(&self) -> Option<(String, String)> {
        let e = self.idle_entry()?;
        Some((e.meta.title.clone(), e.meta.artist.clone()))
    }

    fn in_song(&self) -> bool {
        self.scene.in_song()
    }

    fn frame_cap(&self) -> u32 {
        if !self.focused && (self.cfg.fps_cap == 0 || self.cfg.fps_cap > UNFOCUSED_FPS) {
            return UNFOCUSED_FPS;
        }
        let menu = self
            .game()
            .is_some_and(|game| game.paused().is_some() && game.resuming().is_none());
        let screen = (self.refresh_hz.round() as u32).max(30);
        if menu && (self.cfg.fps_cap == 0 || self.cfg.fps_cap > screen) {
            screen
        } else {
            self.cfg.fps_cap
        }
    }

    fn wanted_present(&self) -> PresentChoice {
        if self.watching() || self.calibration_run() == Some(true) {
            return PresentChoice::Fifo;
        }
        if self.cfg.menu_vsync && !self.player_plays() {
            PresentChoice::Fifo
        } else {
            self.cfg.present
        }
    }

    fn player_plays(&self) -> bool {
        if self.scene.song_play().is_some() {
            self.game().is_some_and(|game| {
                game.replay().is_none() && !self.auto && !game.mods().has(mods::Mod::Autoplay)
            })
        } else {
            self.scene.holds_game()
        }
    }

    fn vsync_lead(&self) -> f64 {
        if !self.cfg.vsync_compensation || self.present != PresentChoice::Fifo {
            return 0.0;
        }
        VSYNC_FRAMES * self.refresh_ms() + self.cfg.vsync_tune_ms
    }

    fn visual_offset(&self) -> f64 {
        let player_offset = if self.calibration_run() == Some(true) {
            0.0
        } else {
            self.cfg.visual_offset_ms
        };
        let pace = if self.cfg.vsync_compensation && self.present == PresentChoice::Fifo {
            self.pace_shift_ms
        } else {
            0.0
        };
        player_offset + self.vsync_lead() + pace
    }

    fn refresh_ms(&self) -> f64 {
        self.seen_refresh_ms
            .unwrap_or(1000.0 / self.refresh_hz.clamp(24.0, 1000.0))
    }

    fn stop_audio(&mut self) {
        if let Some(a) = &self.audio {
            a.stop();
        }
        self.preview.invalidate_audio();
    }

    fn cached_track(&self, entry: usize, rate: f64, keep_pitch: bool) -> Option<Arc<Track>> {
        self.preview
            .cached_track(&self.library[entry], rate, keep_pitch)
    }

    fn play_speed(&self) -> (f64, bool) {
        self.cfg.mods.speed(self.cfg.rate, self.cfg.rate_keep_pitch)
    }

    fn load_with(&mut self, entry: usize, rate: f64, mods: Mods) -> Job<Loaded> {
        self.load(entry, (rate, self.cfg.rate_keep_pitch), mods, true, None)
    }

    fn load_text(&mut self, entry: usize, text: String) -> Job<Loaded> {
        let mods = Self::test_mods(self.test_auto);
        self.load(
            entry,
            (1.0, self.cfg.rate_keep_pitch),
            mods,
            true,
            Some(text),
        )
    }

    fn load_replay(
        &mut self,
        entry: usize,
        replay: &scores::Replay,
        may_stream: bool,
    ) -> Job<Loaded> {
        self.load(
            entry,
            (replay.rate, replay.keep_pitch),
            Mods::from_list(&replay.mods),
            may_stream,
            None,
        )
    }

    fn load(
        &mut self,
        entry: usize,
        (rate, keep_pitch): (f64, bool),
        mods: Mods,
        may_stream: bool,
        text: Option<String>,
    ) -> Job<Loaded> {
        let (rate, keep_pitch) = mods.speed(rate, keep_pitch);
        let cached = self
            .cached_track(entry, rate, keep_pitch)
            .filter(|t| may_stream || t.stream.is_none());
        self.pending_mods = mods;
        if cached.is_none()
            && self.preview.release_long_music()
            && let Some(a) = &self.audio
        {
            a.stop();
        }
        self.spawn_loader(entry, (rate, keep_pitch), mods, cached, may_stream, text)
    }

    fn preview_rate(&self) -> (f64, bool) {
        let lobby_rate = self.mp.as_ref().and_then(|s| {
            s.map
                .as_ref()
                .filter(|_| {
                    let playing = s.playing_entry();
                    playing.is_some() && playing == self.preview_target()
                })
                .map(|m| m.rate)
        });
        let lobby = self.behind_settings().is_some_and(|back| back.room_lobby())
            || self.scene.over_lobby()
            || self.scene.in_room()
            || self.scene.spectating();
        if let Some(p) = &self.player {
            return p.rate();
        }
        let in_journey = self.scene.screen_is::<screens::journey::JourneyScreen>()
            || self
                .behind_settings()
                .is_some_and(|back| back.screen_is::<screens::journey::JourneyScreen>());
        if in_journey && !lobby {
            return self.journey_play_speed(0);
        }
        let (rate, keep_pitch) = self.play_speed();
        if lobby && let Some((map, _)) = self.last_man_preview_map() {
            return (map.rate, keep_pitch);
        }
        (lobby_rate.filter(|_| lobby).unwrap_or(rate), keep_pitch)
    }

    fn playfield_size(&self) -> (u32, u32) {
        let a = self.cfg.playfield_area;
        (
            (a.w * self.window_w).round() as u32,
            (a.h * self.window_h).round() as u32,
        )
    }

    fn playfield_label(&self) -> String {
        let a = self.cfg.playfield_area;
        let (pw, ph) = self.playfield_size();
        let kind = if a.is_full() {
            tr!(" (full screen)", " (全画面)", " (весь экран)")
        } else if self.current_preset().is_some() {
            ""
        } else {
            tr!(" (custom)", " (カスタム)", " (свой)")
        };
        format!("{pw}x{ph}{kind}")
    }

    fn start_loading(&mut self, entry: usize) {
        self.start_loading_from(entry, None);
    }

    fn folder_changed(&mut self, news: folder_watch::Changes) {
        let mut added = Vec::new();
        let mut changed = Vec::new();
        let mut unreadable = Vec::new();
        for path in news.changed {
            let Some(meta) = beatmap::read_meta_file(&path) else {
                unreadable.push(path);
                continue;
            };
            let entry = Entry::new(path.clone(), meta);
            match self.library.iter().position(|e| e.path == path) {
                Some(i) => {
                    let old = &self.library[i];
                    if (old.size, old.modified) != (entry.size, entry.modified) {
                        changed.push((i, path.clone(), entry.modified, entry.size));
                        self.library[i] = entry;
                        self.invalidate_library_indices();
                    }
                    self.select.gone.remove(&path);
                    self.select.edited.remove(&path);
                }
                None => added.push(entry),
            }
        }
        for path in news.gone {
            if self.library.iter().any(|e| e.path == path) {
                self.select.gone.insert(path);
            }
        }
        self.maps_rewritten(changed);
        added.sort_by(|a, b| a.path.cmp(&b.path));
        let paths: Vec<PathBuf> = added.iter().map(|e| e.path.clone()).collect();
        let n = paths.len();
        self.append_maps(added);
        if n > 0 {
            self.select.pin(&self.library, paths);
            self.toast(if n == 1 {
                tr!(
                    "picked up 1 new map from the song folder",
                    "曲フォルダから譜面を1つ追加しました",
                    "из папки песни подхвачена 1 новая карта"
                )
                .to_string()
            } else {
                tr!("picked up {n} new maps from the song folder", "曲フォルダから譜面を{n}個追加しました", "из папки песни подхвачено новых карт: {n}"; [] [n])
            });
        }
        for path in unreadable {
            let file = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.toast(tr!("{file} isn't a taiko map the game can read", "{file}は読み込めない譜面です", "{file} — не читается как карта"; [] [file]));
        }
        self.select.refilter(&self.library);
    }

    fn map_renamed(&mut self, from: &Path, to: PathBuf) {
        if let Some(e) = self.library.iter_mut().find(|e| e.path == from) {
            e.path = to.clone();
            self.invalidate_library_indices();
        }
        self.select.gone.remove(from);
        let (from, to) = (
            from.to_string_lossy().into_owned(),
            to.to_string_lossy().into_owned(),
        );
        if self.cfg.editor_recent.contains(&from) {
            for p in &mut self.cfg.editor_recent {
                if *p == from {
                    p.clone_from(&to);
                }
            }
            self.cfg.save();
        }
    }

    fn entry_for(&mut self, path: &Path) -> Option<usize> {
        if let Some(i) = self.library.iter().position(|e| e.path == path) {
            return Some(i);
        }
        let meta = beatmap::read_meta_file(path)?;
        let start = self.library.len();
        self.append_maps(vec![library::Entry::new(path.to_path_buf(), meta)]);
        (self.library.len() > start).then_some(start)
    }

    fn open_editor(&mut self, entry: usize) {
        if self.library[entry].is_tja() {
            self.toast(
                tr!(
                    "TJA charts can't be opened in the editor",
                    "TJA譜面はエディターで開けません",
                    "TJA-чарты нельзя открыть в редакторе"
                )
                .into(),
            );
            return;
        }
        let path = self.library[entry].path.clone();
        self.open_editor_at(path, entry);
    }

    fn open_editor_at(&mut self, path: PathBuf, entry: usize) {
        match editor::view::View::open(path.clone(), entry) {
            Ok(mut view) => {
                self.cfg.editor_opened(&path);
                self.cfg.save();
                self.stop_audio();
                self.preview.show_background_for(&self.library[entry]);
                let (rx, rate) = self.spawn_track_loader(entry, 1.0);
                view.set_track_loader(rx, rate);
                view.left_pan = self.cfg.editor_left_pan;
                view.ed.follow_timing = self.cfg.editor_follow_timing;
                view.set_snap_presets(&self.cfg.editor_snap_presets, &self.cfg.editor_snap_active);
                if let Some(at) = std::env::var("TAIKO_EDIT_AT")
                    .ok()
                    .and_then(|v| v.parse::<f64>().ok())
                {
                    view.set_time(at);
                }
                if !self.cfg.editor_tour_done {
                    view.start_tour();
                }
                self.main_menu = None;
                self.scene = MapEditor::scene(Box::new(view));
            }
            Err(e) => self.toast(format!("can't open the map: {e}")),
        }
    }

    fn new_difficulty(&mut self, entry: usize) {
        let path = self.library[entry].path.clone();
        self.new_difficulty_from(&path, entry, false);
    }

    pub(crate) fn new_difficulty_from(&mut self, path: &Path, entry: usize, keep_notes: bool) {
        match editor::new_difficulty(path, keep_notes) {
            Ok(new) => {
                self.toast(format!(
                    "made {}",
                    new.file_name().and_then(|n| n.to_str()).unwrap_or("it")
                ));
                self.open_editor_at(new, entry);
            }
            Err(e) => self.toast(format!("can't make a difficulty: {e}")),
        }
    }

    fn spawn_track_loader(
        &self,
        entry: usize,
        speed: f64,
    ) -> (Receiver<editor::view::TrackResult>, f64) {
        let path = self.library[entry].path.clone();
        let rate = self.audio.as_ref().map(|a| a.rate);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = (|| {
                let meta = beatmap::read_meta_file(&path).ok_or("can't read the map")?;
                let audio_path = path.parent().unwrap_or(&path).join(&meta.audio_file);
                match rate {
                    Some(sr) => {
                        let track = audio::decode_shared(&audio_path, sr)?;
                        Ok(audio::with_rate(track, sr, speed, true))
                    }
                    None => Ok(Arc::new(Track {
                        samples: Vec::new(),
                        rate: speed,
                        stream: None,
                    })),
                }
            })();
            let _ = tx.send(result);
        });
        (rx, rate.map_or(48000.0, |r| r as f64))
    }

    fn drum_slot(&self, code: KeyCode) -> Option<usize> {
        if code == config::NO_KEY {
            self.pad_drum
        } else {
            self.cfg.keys.iter().position(|&key| key == code)
        }
    }

    fn chord(&self, key: KeyCode) -> keys::Chord {
        keys::Chord {
            key,
            ctrl: self.modifiers_ctrl,
            shift: self.modifiers_shift,
            alt: self.modifiers_alt,
            super_key: self.modifiers_super,
        }
    }

    pub(crate) fn editor_keys_changed(&mut self) {
        let keys = self.editor_keys();
        if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
            view.keys_changed(keys);
        }
    }

    fn editor_keys(&self) -> editor::view::Keys {
        editor::view::Keys {
            shift: self.modifiers_shift,
            ctrl: self.modifiers_ctrl,
            alt: self.modifiers_alt,
        }
    }

    fn export_frame(&mut self, c: &mut Canvas) -> Option<ExportView> {
        let scroll = self.cfg.scroll_speed;
        let kiai = self.cfg.kiai_effects;
        let brightness = if self.preview.has_background {
            1.0 - self.cfg.bg_dim
        } else {
            0.0
        };
        let ex = self.export.as_mut()?;
        if ex.frame >= ex.frames {
            // Closing ffmpeg's input lets it finish the file.
            ex.encoder.tx = None;
            return None;
        }
        let tx = ex.encoder.tx.clone()?;
        let (w, h) = ex.size;
        system_font::set_pixel_scale(h as f32 / render::VIRTUAL_HEIGHT);
        system_font::select(&self.cfg.ui_font);
        system_font::begin_frame();
        ex.game.view.kiai_effects = kiai;
        let t = ex.game.speed().map(ex.view_time());
        ex.game.set_time(t);
        ex.game.view.hud = self.cfg.hud;
        ex.game.view.hidden = self.cfg.hud.off;
        c.clear(render::VIRTUAL_HEIGHT * w as f32 / h as f32);
        ex.game.draw_playfield(c, scroll);
        if ex.settings.hud {
            ex.game.draw_hud(c);
        }
        let blended = ex.views() > 1;
        let last = ex.advance();
        Some(ExportView {
            size: (w, h),
            tx,
            brightness,
            clear: self.backdrop(true),
            blended,
            last,
        })
    }

    fn song_layout_is_default(&self) -> bool {
        let d = Config::default();
        (self.cfg.song_list_share - d.song_list_share).abs() < 1e-4
    }

    fn reset_song_layout(&mut self) {
        let d = Config::default();
        self.cfg.song_list_share = d.song_list_share;
        self.cfg.song_preview_size = d.song_preview_size;
        self.cfg.save();
    }

    fn start_loading_from(&mut self, entry: usize, from: Option<f64>) {
        self.start_loading_slice(entry, from, None);
    }

    pub(crate) fn start_loading_slice(&mut self, entry: usize, from: Option<f64>, to: Option<f64>) {
        let (rx, mut label) = self.begin_load(entry, from, false);
        if let Some(t) = to {
            let at = fmt_time(t);
            label.push_str(&format!("  (to {at})"));
        }
        self.scene = Loading::scene_slice(rx, label, entry, from, to);
    }

    pub(crate) fn begin_load(
        &mut self,
        entry: usize,
        from: Option<f64>,
        keep_audio: bool,
    ) -> (Job<Loaded>, String) {
        let mut label = self.play_begins(entry, from, keep_audio);
        let test = self.editor_back.as_ref().map(|v| v.ed.chart.to_text());
        let rx = match test {
            Some(text) => {
                label = format!("TEST  {label}");
                match text {
                    Ok(text) => self.load_text(entry, text),
                    Err(e) => Job::spawn(move || Err(e)),
                }
            }
            None => {
                let rate = if self.journey.in_play {
                    self.journey_rate_for(0)
                } else {
                    self.cfg.rate
                };
                self.load_with(entry, rate, self.cfg.mods)
            }
        };
        (rx, label)
    }

    pub(crate) fn play_begins(
        &mut self,
        entry: usize,
        from: Option<f64>,
        keep_audio: bool,
    ) -> String {
        self.pending_replay = None;
        if self.editor_back.is_none() {
            self.record_play(entry);
            if self.again.start(&self.library[entry].path) {
                ura::report(&self.cfg, ura::Event::Again);
            }
        }
        if keep_audio {
            self.preview.invalidate_audio();
        } else {
            self.stop_audio();
        }
        self.preview.show_background_for(&self.library[entry]);
        let mut label = self.library[entry].label();
        audiolog::line(&format!(
            "play {label} audio={} global_offset={} map_offset={} visual_offset={} present={} fps_cap={}",
            self.library[entry].meta.audio_file,
            self.cfg.offset_ms,
            self.map_offset(Some(entry)),
            self.cfg.visual_offset_ms,
            self.cfg.present.name(),
            self.cfg.fps_cap
        ));
        if let Some(t) = from {
            let at = fmt_time(t);
            label.push_str(&tr!("  (from {at})", "  ({at}から)", "  (с {at})"; [] [at]));
        }
        label
    }

    #[cfg(test)]
    fn retry_from(&mut self, entry: usize, from: Option<f64>) {
        self.retry_slice(entry, from, None);
    }

    pub(crate) fn retry_slice(&mut self, entry: usize, from: Option<f64>, to: Option<f64>) {
        if !self.cfg.instant_restart {
            if self
                .pending_restart
                .as_ref()
                .is_some_and(|r| r.released.is_some())
            {
                self.pending_restart = None;
            }
            if self.pending_restart.is_none() {
                self.retry_hold = None;
                self.pending_restart = Some(RestartDelay {
                    entry,
                    from,
                    to,
                    at: None,
                    held: None,
                    released: None,
                });
            }
            return;
        }
        self.retry_now_slice(entry, from, to);
    }

    fn retry_now_slice(&mut self, entry: usize, from: Option<f64>, to: Option<f64>) {
        if self.journey.marathon.is_some() && self.journey.in_play {
            if self.cfg.journey_hardcore {
                return;
            }
            if let Some(m) = &mut self.journey.marathon {
                m.combo_broken();
            }
        }
        self.pending_restart = None;
        self.start_loading_slice(entry, from, to);
        if let Some(l) = self.scene.screen_mut::<Loading>() {
            l.retry = true;
        }
    }

    fn restart_delay_progress(&self, now: Instant) -> Option<f32> {
        self.pending_restart.as_ref().map(|r| {
            if let Some((at, alpha)) = r.released {
                (alpha - now.saturating_duration_since(at).as_secs_f32() / 0.5).max(0.0)
            } else {
                r.at.map_or(0.0, |at| {
                    (now.saturating_duration_since(at).as_secs_f32() / 2.0).min(1.0)
                })
            }
        })
    }

    fn cancel_restart(&mut self) {
        self.cancel_restart_at(Instant::now());
    }

    fn cancel_restart_at(&mut self, now: Instant) {
        let alpha = self.restart_delay_progress(now).unwrap_or(0.0);
        if let Some(r) = self
            .pending_restart
            .as_mut()
            .filter(|r| r.released.is_none())
        {
            r.released = Some((now, alpha));
        }
    }

    fn poll_restart_delay(&mut self, now: Instant) {
        let Some(r) = self.pending_restart.as_mut() else {
            return;
        };
        r.at.get_or_insert(now);
        let target = (r.entry, r.from, r.to);
        let still_here = self
            .scene
            .song_play()
            .is_some_and(|(e, f)| (e, f, self.scene.song_play_end()) == target)
            || self
                .scene
                .screen_as::<ResultsScreen>()
                .is_some_and(|s| (s.entry, s.from, s.to) == target);
        if !still_here {
            self.pending_restart = None;
            return;
        }
        if r.released.is_some() {
            if self.restart_delay_progress(now) == Some(0.0) {
                self.pending_restart = None;
            }
            return;
        }
        if self.restart_delay_progress(now).is_some_and(|p| p >= 1.0) {
            self.retry_now_slice(target.0, target.1, target.2);
        }
    }

    fn start_test_play(&mut self, entry: usize, from: Option<f64>) {
        if entry >= self.library.len() {
            if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
                view.status = "this map isn't in your songs yet: save it first".into();
            }
            return;
        }
        let Some(editor) = self.scene.take_screen::<MapEditor>() else {
            return;
        };
        self.editor_back = Some(editor.view);
        self.test_auto = false;
        self.start_loading_from(entry, from);
    }

    fn test_mods(auto: bool) -> Mods {
        let mut mods = Mods::default();
        mods.toggle(if auto {
            mods::Mod::Autoplay
        } else {
            mods::Mod::NoFail
        });
        mods
    }

    fn test_banner(auto: bool) -> String {
        if auto {
            "TEST PLAY  -  AUTO".into()
        } else {
            "TEST PLAY".into()
        }
    }

    fn toggle_test_auto(&mut self) {
        let (true, Some(game)) = (self.scene.is_play(), self.play.as_deref_mut()) else {
            return;
        };
        self.test_auto = !self.test_auto;
        game.set_mods(Self::test_mods(self.test_auto));
        game.view.banner = Some(Self::test_banner(self.test_auto));
        if !self.test_auto {
            if game.held() {
                game.toggle_held(sound(&self.audio));
            }
            self.replay_scrub = None;
            self.replay_bar = None;
            self.replay_speed_wanted = 1.0;
        }
    }

    fn back_to_editor(&mut self) -> bool {
        let Some(view) = self.editor_back.take() else {
            return false;
        };
        self.test_auto = false;
        if let Some(a) = &self.audio {
            a.stop();
        }
        self.preview.invalidate_audio();
        self.scene = MapEditor::scene(view);
        true
    }

    fn preview_target(&self) -> Option<usize> {
        if let Some(entry) = self
            .player
            .as_ref()
            .and_then(|p| p.list.entry())
            .filter(|_| self.on_menu())
        {
            return Some(entry);
        }
        let lobby = if self.scene.settings() {
            self.behind.as_ref().is_some_and(|back| back.room_lobby())
        } else {
            self.scene.over_lobby() || self.scene.in_room() || self.scene.spectating()
        };
        if lobby && self.mp.as_ref().is_some_and(|room| room.last_man.is_some()) {
            return self.last_man_preview_map().and_then(|(_, entry)| entry);
        }
        let lobby_map = self
            .mp
            .as_ref()
            .and_then(|s| s.playing_entry())
            .filter(|_| lobby);
        lobby_map.or_else(|| self.select.selected())
    }

    fn apply_volume(&self) {
        if let Some(a) = &self.audio {
            let (music, fx) = self.cfg.volumes();
            a.set_volume(music, fx);
            a.set_focus(self.focus_level());
        }
    }

    fn focus_level(&self) -> f32 {
        if self.focused || mobile::active() || self.player.is_some() {
            1.0
        } else {
            self.cfg.unfocused_volume
        }
    }

    #[cfg(test)]
    fn heard_volumes(&self) -> (f32, f32) {
        let (music, fx) = self.cfg.volumes();
        let left = self.focus_level();
        (music * left, fx * left)
    }

    fn music_goes_on(&self) -> bool {
        !self.in_song() && !self.loading_song()
    }

    fn loading_song(&self) -> bool {
        self.scene.loads_song()
    }

    fn set_background(&mut self, background: bool) {
        self.backgrounded = background;
        let music_goes_on = self.music_goes_on();
        let game_paused = self.scene.is_play() && self.game().is_some_and(|g| g.paused().is_some());
        let music_paused = self.music_paused;
        let Some(a) = &mut self.audio else { return };
        if background {
            if !music_goes_on {
                a.set_paused(true);
            }
        } else {
            a.on_resume();
            if !game_paused && !music_paused {
                a.set_paused(false);
            }
        }
    }

    fn spawn_loader(
        &self,
        entry: usize,
        (speed, keep_pitch): (f64, bool),
        mods: Mods,
        cached: Option<Arc<Track>>,
        may_stream: bool,
        text: Option<String>,
    ) -> Job<Loaded> {
        let path = self.library[entry].path.clone();
        self.spawn_loader_at(path, (speed, keep_pitch), mods, cached, may_stream, text)
    }

    fn spawn_loader_at(
        &self,
        path: PathBuf,
        (speed, keep_pitch): (f64, bool),
        mods: Mods,
        cached: Option<Arc<Track>>,
        may_stream: bool,
        text: Option<String>,
    ) -> Job<Loaded> {
        let rate = self.audio.as_ref().map(|a| a.rate);
        Job::spawn(move || {
            (|| {
                let map = match &text {
                    Some(text) => beatmap::from_text(text)?,
                    None => beatmap::load(&path)?,
                };
                let audio_path = path.parent().unwrap_or(&path).join(&map.meta.audio_file);
                let speed = game::speed_for(&map, mods, speed);
                let cached = cached.filter(|_| speed.is_constant());
                let track = match (cached, rate) {
                    (Some(track), _) => track,
                    (None, Some(rate)) => {
                        let streamed = if may_stream {
                            stream::open(&audio_path, rate, speed, keep_pitch)?
                        } else {
                            None
                        };
                        if let Some(track) = streamed {
                            return Ok((map, track));
                        }
                        let track = audio::decode_shared(&audio_path, rate)?;
                        if speed.is_constant() {
                            audio::with_rate(track, rate, speed.r0, keep_pitch)
                        } else {
                            Arc::new(audio::change_speed(
                                audio::owned(track),
                                rate,
                                &speed,
                                keep_pitch,
                            ))
                        }
                    }
                    (None, None) => Arc::new(Track {
                        samples: Vec::new(),
                        rate: speed.r0,
                        stream: None,
                    }),
                };
                Ok((map, track))
            })()
        })
    }

    pub(crate) fn playing_journey(&self) -> bool {
        self.journey.active && self.journey.in_play
    }

    fn show_select(&mut self) {
        if self.back_to_editor() {
            return;
        }
        if self.journey.active && self.journey.marathon.is_some() {
            self.marathon_end();
            return;
        }
        if self.journey.active && self.journey.in_play {
            self.journey.in_play = false;
            self.journey.playing_cached = None;
            self.journey.skip_intro_next = false;
            self.journey.shown_at = Instant::now();
            self.stop_audio();
            self.report_smoothness();
            self.scene = screens::journey::JourneyScreen::scene();
            self.journey_preview_current();
            return;
        }
        // Any explicit return to Song Select ends an active Journey session so normal plays
        // never inherit from_journey or Journey results bindings.
        self.journey.stop();
        self.stop_audio();
        self.report_smoothness();
        self.column_preview = true;
        self.board_scope_open = false;
        self.scene = SongSelect::scene();
    }

    fn report_smoothness(&mut self) {
        if let (Some(sm), true) = (&mut self.smooth, self.scene.is_play()) {
            eprintln!(
                "--- smoothness ({}) ---\n{}",
                self.present.name(),
                sm.report()
            );
            *sm = debug::Smoothness::default();
        }
    }

    fn refresh_status(&mut self) {
        let audio_desc = self
            .audio
            .as_ref()
            .map(|a| a.description.clone())
            .unwrap_or_else(|| tr!("no audio", "音声なし", "нет звука").into());
        let config = config::config_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| tr!("not saved", "保存されません", "не сохраняется").into());
        let (adapter, hz) = (&self.adapter, self.refresh_hz);
        self.status = tr!("{adapter}  |  {audio_desc}  |  {hz:.0} Hz  |  config: {config}", "{adapter}  |  {audio_desc}  |  {hz:.0} Hz  |  設定: {config}", "{adapter}  |  {audio_desc}  |  {hz:.0} Гц  |  конфиг: {config}"; [] [adapter, audio_desc, hz, config]);
    }

    fn menu_screen(&self) -> Option<u8> {
        if self.scene.select_screen() {
            Some(if self.on_menu() { 0 } else { 1 })
        } else {
            self.scene.menu_screen()
        }
    }

    fn glitch_between_menus(&mut self, canvas: &mut Canvas, now: Instant) {
        let screen = self.menu_screen();
        let was = std::mem::replace(&mut self.menu_screen_seen, screen);
        if was.is_some() && screen.is_some() && was != screen {
            self.menu_changed_at = Some(now);
        }
        if !self.cfg.menu_glitch || !self.cfg.animations {
            return;
        }
        let ms = self
            .menu_changed_at
            .map(|at| now.saturating_duration_since(at).as_secs_f32() * 1000.0);
        canvas.glitch = ms.and_then(menu::screen_glitch);
    }

    fn on_menu(&self) -> bool {
        self.main_menu.is_some()
            && self.scene.is_select()
            && self.mp.is_none()
            && !self.picking_lobby_map
    }

    fn menu_key(&mut self, code: KeyCode, at: Instant) {
        if self.modifiers_ctrl || self.main_menu.as_ref().is_none_or(menu::Menu::is_leaving) {
            return;
        }
        let drum = self.cfg.keys.iter().position(|&k| k == code);
        if let (Some(k), Some(m)) = (drum, self.main_menu.as_mut()) {
            let (kat, side) = (k == 0 || k == 3, if k < 2 { -1 } else { 1 });
            m.drum(kat, side);
            if kat && self.menu_eggs.kat(side, at) {
                ura::report(&self.cfg, ura::Event::Flip);
            }
        }
        match (code, drum) {
            (KeyCode::Escape, _) => self.ask_quit(),
            (KeyCode::ArrowLeft, _) | (_, Some(0)) => self.menu_step(-1),
            (KeyCode::ArrowRight, _) | (_, Some(3)) => self.menu_step(1),
            (KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space, _) | (_, Some(1 | 2)) => {
                self.menu_hit()
            }
            _ => {}
        }
    }

    fn player_key(&mut self, code: KeyCode, text: Option<&str>) {
        let Some(p) = &mut self.player else { return };
        if p.searching {
            let mut filter = p.list.filter.clone();
            match code {
                KeyCode::Escape => {
                    p.searching = false;
                    filter.clear();
                }
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    p.searching = false;
                    let first = p.list.shown.first().copied();
                    if let Some(track) = first {
                        self.music_play(track);
                    }
                    return;
                }
                KeyCode::Backspace => {
                    filter.pop();
                }
                _ => filter.extend(
                    text.into_iter()
                        .flat_map(str::chars)
                        .filter(|c| !c.is_control()),
                ),
            }
            p.search(filter);
            return;
        }
        if self.modifiers_ctrl {
            if code == KeyCode::KeyF {
                p.searching = true;
            }
            return;
        }
        match (code, self.cfg.keys.iter().position(|&k| k == code)) {
            (KeyCode::Escape, _) if p.folders_open => p.folders_open = false,
            (KeyCode::Escape, _) => self.close_player(),
            (KeyCode::KeyL, _) => {
                let now = p.list.now();
                self.music_favourite(now);
            }
            (KeyCode::Tab, _) => p.folders_open = !p.folders_open,
            (KeyCode::BracketLeft, _) => p.step_rate(-1, self.modifiers_shift),
            (KeyCode::BracketRight, _) => p.step_rate(1, self.modifiers_shift),
            (KeyCode::ArrowUp, _) => p.scroll_by(-1),
            (KeyCode::ArrowDown, _) => p.scroll_by(1),
            (KeyCode::ArrowLeft, _) => self.music_seek_by(-MUSIC_SEEK_MS),
            (KeyCode::ArrowRight, _) => self.music_seek_by(MUSIC_SEEK_MS),
            (_, Some(0)) => self.music_control(player::Control::Prev),
            (_, Some(3)) => self.music_control(player::Control::Next),
            (KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space, _) | (_, Some(1 | 2)) => {
                self.music_control(player::Control::Toggle)
            }
            _ => {}
        }
    }

    fn music_control(&mut self, control: player::Control) {
        match control {
            player::Control::Prev => self.music_step(-1),
            player::Control::Next => self.music_step(1),
            player::Control::Toggle => self.set_music_paused(!self.music_paused),
            player::Control::Open => {
                self.player = Some(Box::new(player::Player::new(
                    &self.library,
                    self.select.selected(),
                )));
                if self.media.is_none() && !cfg!(test) {
                    self.media = Some(media::Media::start(self.window_handle));
                }
                self.apply_volume();
            }
            player::Control::Shuffle => {
                if let Some(p) = &mut self.player {
                    p.list.toggle_shuffle(fresh_seed());
                }
            }
            player::Control::Repeat => {
                if let Some(p) = &mut self.player {
                    p.list.cycle_repeat();
                }
            }
            player::Control::Favourite => {
                if let Some(now) = self.player.as_ref().map(|p| p.list.now()) {
                    self.music_favourite(now);
                }
            }
            player::Control::PlayMap => {
                self.select.filter.clear();
                self.select.refilter(&self.library);
                self.close_player();
                self.main_menu = None;
            }
        }
    }

    fn music_favourite(&mut self, track: usize) {
        if let Some(p) = &mut self.player {
            p.list.toggle_favourite(track, fresh_seed());
            playlist::save_favourites(&p.list.favourites);
            self.select.favourites = p.list.favourites.clone();
        }
    }

    fn close_player(&mut self) {
        let Some(p) = self.player.take() else { return };
        if let Some(e) = p.list.entry().and_then(|i| self.library.get(i)) {
            self.select.select_path(&self.library, &e.path);
        }
        self.media_told = None;
        if let Some(m) = &self.media {
            m.stopped();
        }
        self.apply_volume();
    }

    fn music_play(&mut self, track: usize) {
        self.set_music_paused(false);
        if let Some(p) = &mut self.player {
            p.list.play(track);
        }
    }

    fn music_volume_to_pointer(&mut self) {
        let (vx, _) = self.mouse_virtual();
        if let Some((left, w)) = self.player.as_ref().map(|p| p.volume_bar) {
            self.cfg.music_volume = ((vx - left) / w).clamp(0.0, 1.0);
            self.apply_volume();
        }
    }

    fn poll_media(&mut self) {
        let Some(media) = &self.media else { return };
        let keys: Vec<media::Key> = media.keys.try_iter().collect();
        if self.on_menu() {
            for key in keys {
                match key {
                    media::Key::Toggle => self.set_music_paused(!self.music_paused),
                    media::Key::Play => self.set_music_paused(false),
                    media::Key::Pause => self.set_music_paused(true),
                    media::Key::Next => self.music_step(1),
                    media::Key::Prev => self.music_step(-1),
                }
            }
        }
        let Some((p, media)) = self.player.as_ref().zip(self.media.as_ref()) else {
            return;
        };
        let state = (p.list.now(), !self.music_paused);
        if self.media_told != Some(state) {
            if self.media_told.is_none_or(|t| t.0 != state.0)
                && let Some(e) = p.list.entry().and_then(|i| self.library.get(i))
            {
                media.song(e.meta.title.clone(), e.meta.artist.clone());
            }
            media.playing(state.1);
            self.media_told = Some(state);
        }
    }

    fn set_music_paused(&mut self, paused: bool) {
        self.music_paused = paused;
        if let Some(a) = &self.audio {
            a.set_paused(paused);
        }
    }

    fn music_step(&mut self, by: i32) {
        self.set_music_paused(false);
        self.preview.from_top = false;
        if let Some(p) = &mut self.player {
            if by < 0 {
                p.list.prev();
            } else if !p.list.next() {
                self.set_music_paused(true);
            }
            return;
        }
        let was = self.select.selected();
        self.select.jump_songs(by, &self.library);
        if self.select.selected() == was {
            self.select
                .jump_songs(-by * self.library.len() as i32, &self.library);
        }
    }

    fn music_seek_by(&mut self, ms: f64) {
        if let Some((at, _)) = self
            .preview
            .music_times(self.audio.as_ref(), Instant::now())
        {
            self.preview.seek_music(at + ms, self.audio.as_ref());
        }
    }

    fn music_seek_to_pointer(&mut self) {
        let (vx, _) = self.mouse_virtual();
        if let Some((left, w, len)) = self.player.as_ref().map(|p| p.timeline) {
            let at = ((vx - left) / w).clamp(0.0, 1.0) as f64 * len;
            self.preview.seek_music(at, self.audio.as_ref());
        }
    }

    fn menu_step(&mut self, by: i32) {
        if let Some(m) = &mut self.main_menu {
            m.step(by);
            self.sfx(audio::Sfx::Kat);
        }
    }

    fn menu_click(&mut self, i: usize) {
        let Some(m) = self.main_menu.as_mut().filter(|m| !m.is_leaving()) else {
            return;
        };
        m.pick(i);
        self.menu_hit();
    }

    fn menu_hit(&mut self) {
        let Some(m) = &mut self.main_menu else { return };
        let sound = match m.hit() {
            menu::Item::Play | menu::Item::Journey | menu::Item::Editor => audio::Sfx::BigDon,
            _ => audio::Sfx::Don,
        };
        self.sfx(sound);
    }

    fn sfx(&self, sound: audio::Sfx) {
        if let Some(a) = &self.audio {
            a.sfx(sound);
        }
    }

    fn menu_open(&mut self, item: menu::Item) {
        let shifts = item == menu::Item::Play && self.camera_moves();
        if !matches!(item, menu::Item::Exit) && !shifts {
            self.screen_fade = Some(0.0);
        }
        match item {
            menu::Item::Play => self.leave_menu_for_songs(shifts),
            menu::Item::Journey => self.open_journey(),
            menu::Item::Multiplayer => self.open_multiplayer(),
            menu::Item::Download => self.open_download(),
            menu::Item::Editor => self.open_editor_home(),
            menu::Item::Settings => self.open_settings(),
            menu::Item::Exit => self.ask_quit(),
        }
    }

    pub(crate) fn known_hash_of(&mut self, i: usize) -> Option<u64> {
        let hash = self.library.get(i)?.known_hash();
        if hash.is_none() {
            self.hasher.want(&self.library, i);
        }
        hash
    }

    pub(crate) fn row_grade<'a>(
        library: &'a [library::Entry],
        grades: &'a scores::Grades,
        unknown: &'a std::cell::RefCell<Vec<usize>>,
    ) -> impl Fn(&library::Entry) -> Option<&'static str> + 'a {
        move |e| match e.known_hash() {
            Some(hash) => grades.get(hash),
            None => {
                if let Some(i) = library::index_in(library, e) {
                    unknown.borrow_mut().push(i);
                }
                None
            }
        }
    }

    pub(crate) fn selected_potential(&mut self, rate: f64) -> Option<[f64; 3]> {
        let i = self.select.selected()?;
        let (mods, scroll) = (self.cfg.mods, self.cfg.scroll_speed);
        let path = &self.library.get(i)?.path;
        if self.preview.settling_on(i) {
            self.potentials.known(path, rate, mods, scroll)
        } else {
            self.potentials.get(path, rate, mods, scroll)
        }
    }

    pub(crate) fn simulated_pp(&mut self, i: usize, sim: preview::PpSim, rate: f64) -> Option<f64> {
        let notes = self.preview.notes()?;
        let e = self.library.get(i)?;
        let key: SimKey = (
            e.path.clone(),
            sim.accuracy.to_bits(),
            sim.misses,
            rate.to_bits(),
            self.cfg.mods,
            self.cfg.scroll_speed.to_bits(),
        );
        if let Some(done) = self.sim_pp_job.poll() {
            self.sim_pp = Some(done);
        }
        if let Some((k, pp)) = &self.sim_pp
            && *k == key
        {
            return *pp;
        }
        let meanwhile = self
            .sim_pp
            .as_ref()
            .filter(|(k, _)| k.0 == key.0)
            .and_then(|(_, pp)| *pp);
        if self.sim_pp_job.is_busy() {
            return meanwhile;
        }
        let (great, ok, miss) = sim.counts(notes);
        let play = pp::Play {
            great,
            ok,
            miss,
            max_combo: great + ok,
            rate,
            mods: self.cfg.mods,
            scroll_speed: self.cfg.scroll_speed,
            seed: 0,
            half: Default::default(),
        };
        let path = e.path.clone();
        self.sim_pp_job = Job::spawn(move || (key, pp::play_pp(&path, &play)));
        meanwhile
    }

    fn camera_moves(&self) -> bool {
        self.cfg.animations && menu_shift::animated() && !self.cfg.legacy_menu
    }

    fn leave_menu_for_songs(&mut self, shifts: bool) {
        let left = self.main_menu.take();
        self.column_preview = true;
        self.board_scope_open = false;
        if !shifts {
            self.menu_shift = None;
            return;
        }
        if let Some(m) = &left {
            self.song_routes = m.routes_at();
        }
        self.song_routes_drain = None;
        let from = self.menu_shift.take().filter(|s| !s.into_songs);
        self.menu_shift = Some(menu_shift::Shift::into_songs(
            left,
            menu::Item::Play,
            from.as_ref(),
        ));
    }

    fn back_to_menu(&mut self) {
        let shifts = self.camera_moves();
        let (left, from) = match self.menu_shift.take() {
            Some(mut s) if shifts && s.into_songs => (s.menu.take(), Some(s)),
            _ => (None, None),
        };
        let mut m = left.map_or_else(menu::Menu::new, |m| *m);
        if shifts {
            m.resume(self.song_routes);
            self.menu_shift = Some(menu_shift::Shift::back(from.as_ref()));
            let playing = self.preview.playing_time();
            self.song_routes_drain = self
                .menu_notes
                .time(playing, Instant::now())
                .map(|t| (t, 0.0));
        }
        self.main_menu = Some(m);
    }

    fn is_krokodil(&self) -> bool {
        self.mp_menu
            .account
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case("krokodil_koban"))
    }

    fn game(&self) -> Option<&Play> {
        if self.scene.holds_game() {
            self.play.as_deref()
        } else {
            None
        }
    }

    fn calibration_run(&self) -> Option<bool> {
        self.scene.calibration()
    }

    fn drop_finished_play(&mut self) {
        let mut scene = &self.scene;
        for _ in 0..4 {
            if scene.holds_game() {
                return;
            } else if let Some(back) = scene.back_scene() {
                scene = back;
            } else if scene.settings()
                && let Some(behind) = &self.behind
            {
                scene = behind;
            } else {
                break;
            }
        }
        self.play = None;
        self.play_mark = None;
        self.pp_prepared = Job::idle();
    }

    pub(crate) fn clear_pending_play(&mut self) {
        self.play_mark = None;
        self.pp_prepared = Job::idle();
        self.pending_mods = Mods::NONE;
    }

    fn playing(&self) -> bool {
        self.game().is_some_and(|game| game.paused().is_none())
    }

    fn set_window(&mut self, w: f32, h: f32) {
        self.real_window = (w, h);
        self.window_w = w;
        self.window_h = h;
    }

    fn sync_letterbox(&mut self) -> Option<[u32; 4]> {
        let (w, h) = self.real_window;
        let on = self.cfg.letterbox && self.fullscreen;
        let safe = self.safe_area();
        self.letterbox = safe.or(layout::letterbox(
            (w as u32, h as u32),
            self.cfg.letterbox_size,
            self.cfg.letterbox_pos,
        )
        .filter(|_| on));
        let (gw, gh) = self
            .letterbox
            .map_or((w, h), |[_, _, gw, gh]| (gw as f32, gh as f32));
        if (gw, gh) != (self.window_w, self.window_h) {
            (self.window_w, self.window_h) = (gw, gh);
            self.refresh_presets();
        }
        self.letterbox.filter(|_| safe.is_none())
    }

    fn safe_area(&mut self) -> Option<[u32; 4]> {
        #[cfg(target_os = "android")]
        if self
            .safe_asked
            .is_none_or(|at| at.elapsed() > Duration::from_millis(500))
        {
            self.safe_asked = Some(Instant::now());
            if let Some(insets) = android::safe_insets() {
                self.safe_insets = Some(insets);
            }
        }
        let [side, edge] = self.safe_insets?;
        let (w, h) = (self.real_window.0 as u32, self.real_window.1 as u32);
        let (x, y) = (side.next_multiple_of(2), edge.next_multiple_of(2));
        (w > 2 * x + 320 && h > 2 * y + 240).then(|| [x, y, (w - 2 * x) & !1, (h - 2 * y) & !1])
    }

    fn to_game(&self, x: f64, y: f64) -> (f64, f64) {
        self.letterbox
            .map_or((x, y), |[gx, gy, ..]| (x - gx as f64, y - gy as f64))
    }

    fn window_px(&self) -> (f32, f32) {
        if self.letterbox.is_some() {
            self.real_window
        } else {
            (self.window_w, self.window_h)
        }
    }

    fn letterbox_sizes(&self) -> Vec<(u32, u32)> {
        let (mw, mh) = self.monitor_size;
        let sizes = layout::presets(&self.monitor_modes, mw, mh);
        layout::group_presets(&sizes, self.monitor_size)
            .into_iter()
            .flat_map(|(_, l)| l)
            .collect()
    }

    fn button_key(&mut self, code: KeyCode, window: Option<&Window>) {
        self.clicked_key = true;
        self.key_inner(code, false, None, Instant::now(), window);
        self.clicked_key = false;
    }

    fn browse_songs_folder(&mut self) {
        self.browse_folder(Item::SongsFolder);
    }

    fn browse_folder(&mut self, item: Item) {
        if self.folder_pick.is_busy() {
            return;
        }
        self.folder_pick_for = item;
        let current = if item == Item::DataFolder {
            config::data_dir()
        } else if item == Item::TjaFolder {
            self.tja_dir.clone()
        } else {
            self.cfg
                .songs_folder
                .clone()
                .or_else(|| self.song_dirs.first().cloned())
        };
        let start = current
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_default();
        self.folder_pick = Job::spawn(move || library::pick_folder(&start));
        self.select.picking_folder = true;
    }

    fn poll_folder_pick(&mut self) {
        let picked = match self.folder_pick.poll_ended() {
            Some(Some(picked)) => picked,
            None => return,
            Some(None) => Ok(None),
        };
        self.select.picking_folder = false;
        let item = self.folder_pick_for;
        match picked {
            Ok(Some(dir)) => {
                let done = match item {
                    Item::DataFolder => self.move_data_to(Some(dir)),
                    Item::TjaFolder => self.set_tja_folder(Some(dir)),
                    _ => self.set_songs_folder(Some(dir)),
                };
                if let Err(e) = done {
                    self.toast(e);
                }
            }
            Ok(None) => {}
            Err(e) => {
                if !self.in_settings() {
                    self.open_settings();
                }
                self.start_edit(item);
                self.toast(tr!("{e}: type the folder's path", "{e}: フォルダのパスを入力してください", "{e}: введите путь к папке"; [] [e]));
            }
        }
    }

    fn move_data_to(&mut self, target: Option<PathBuf>) -> Result<(), String> {
        if self.behind_settings().is_some_and(|prev| !prev.is_select()) {
            return Err(tr!(
                "move the game data from song select",
                "ゲームデータは選曲画面で移動してください",
                "переносите данные из выбора песни"
            )
            .into());
        }
        if self.data_move.is_some() {
            return Err(tr!(
                "the game data is already on its way",
                "ゲームデータはもう移動中です",
                "данные уже переносятся"
            )
            .into());
        }
        let target = target.map(|t| {
            if t.file_name().is_some_and(|n| n == "taiko-rs") {
                t
            } else {
                t.join("taiko-rs")
            }
        });
        if target == self.cfg.data_folder {
            return Err(tr!(
                "the game data is there already",
                "ゲームデータはもうそこにあります",
                "данные уже там"
            )
            .into());
        }
        if let Some(t) = &target {
            if !t.parent().is_some_and(std::path::Path::is_dir) {
                let dir = t.parent().unwrap_or(t).display();
                return Err(
                    tr!("{dir} isn't a folder", "{dir}はフォルダではありません", "{dir} — не папка"; [] [dir]),
                );
            }
            std::fs::create_dir_all(t).map_err(|e| format!("{}: {e}", t.display()))?;
        }
        let (done, total) = (
            Arc::new(std::sync::atomic::AtomicU64::new(0)),
            Arc::new(std::sync::atomic::AtomicU64::new(0)),
        );
        let (tx, rx) = mpsc::channel();
        let (from, to) = (self.cfg.data_folder.clone(), target.clone());
        let (d, t) = (done.clone(), total.clone());
        std::thread::spawn(move || {
            let _ = tx.send(config::move_data(from.as_deref(), to.as_deref(), &d, &t));
        });
        self.data_move = Some(DataMove {
            rx,
            done,
            total,
            to: target,
        });
        Ok(())
    }

    fn poll_data_move(&mut self) {
        let Some(m) = &self.data_move else { return };
        let result = match m.rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => {
                let (done, total) = (
                    m.done.load(Ordering::Relaxed) as f64,
                    m.total.load(Ordering::Relaxed) as f64,
                );
                let mb = |b: f64| b / 1e6;
                let (done, total) = (mb(done), mb(total));
                self.toast(tr!("moving the game data: {done:.0} of {total:.0} MB", "ゲームデータを移動中: {total:.0} MB中{done:.0} MB", "перенос данных: {done:.0} из {total:.0} МБ"; [] [done, total]));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => Err(tr!(
                "the move stopped",
                "移動が止まりました",
                "перенос прервался"
            )
            .into()),
        };
        let Some(m) = self.data_move.take() else {
            return;
        };
        match result {
            Ok(()) => {
                self.cfg.data_folder = m.to;
                config::set_data_folder(self.cfg.data_folder.clone());
                self.set_custom_dir(config::custom_dir());
                self.cfg.save();
                let _ = self.set_songs_folder(self.cfg.songs_folder.clone());
                let at = config::data_dir().map(|d| d.display().to_string()).unwrap_or_default();
                self.toast(tr!("game data moved to {at}", "ゲームデータを{at}に移動しました", "данные перенесены в {at}"; [] [at]));
            }
            Err(e) => self.toast(tr!("couldn't move the game data: {e}", "ゲームデータを移動できませんでした: {e}", "не удалось перенести данные: {e}"; [] [e])),
        }
    }

    fn set_tja_folder(&mut self, folder: Option<PathBuf>) -> Result<(), String> {
        if let Some(f) = folder.as_ref().filter(|f| !f.is_dir()) {
            let dir = f.display();
            return Err(
                tr!("{dir} isn't a folder", "{dir}はフォルダではありません", "{dir} — не папка"; [] [dir]),
            );
        }
        self.cfg.tja_folder = folder.clone();
        self.cfg.save();
        self.tja_dir = crate::tja_maps::folder_for(folder.as_deref());
        self.refresh_library(false);
        Ok(())
    }

    fn set_songs_folder(&mut self, folder: Option<PathBuf>) -> Result<(), String> {
        if self.behind_settings().is_some_and(|prev| prev.is_play()) {
            return Err(tr!(
                "change the Songs folder from song select",
                "Songsフォルダは選曲画面で変えてください",
                "меняйте папку Songs в выборе песни"
            )
            .into());
        }
        let folder = folder.map(|f| library::picked_songs(&f));
        if let Some(f) = folder.as_ref().filter(|f| !f.is_dir()) {
            let dir = f.display();
            return Err(
                tr!("{dir} isn't a folder", "{dir}はフォルダではありません", "{dir} — не папка"; [] [dir]),
            );
        }
        self.cfg.songs_folder = folder.clone();
        self.cfg.save();
        library::set_songs_folder(folder);
        let inputs = song_inputs(&self.cfg);
        let song_dirs: Vec<PathBuf> = inputs.iter().filter(|p| p.is_dir()).cloned().collect();
        let same_folders = song_dirs == self.song_dirs && !self.library.is_empty();
        self.songs_dir = download_dir(&inputs);
        self.song_dirs = song_dirs;
        self.toast(match (&self.cfg.songs_folder, self.song_dirs.first()) {
            (Some(dir), _) => {
                let dir = dir.display();
                tr!("scanning {dir}", "{dir}をスキャン中", "сканируем {dir}"; [] [dir])
            }
            (None, Some(dir)) => {
                let dir = dir.display();
                tr!("found {dir}", "見つけた: {dir}", "найдена {dir}"; [] [dir])
            }
            (None, None) => tr!(
                "no osu! Songs folder found",
                "osu!のSongsフォルダが見つかりません",
                "папка Songs osu! не найдена"
            )
            .into(),
        });
        if same_folders {
            self.refresh_library(false);
            return Ok(());
        }
        self.scan.restart(library::with_custom(
            inputs,
            &self.custom_dir,
            self.tja_dir.as_deref(),
        ));
        self.select.scanning = Some(library::ScanShown::default());
        Ok(())
    }

    fn draw_left_session(&mut self, c: &mut Canvas) {
        let Some(left) = &self.left_mapping else {
            return;
        };
        let menus = self.scene.is_select() || self.in_settings();
        if !menus
            || !self.mapping_ok()
            || self.startup_blocking()
            || self.changelog.is_some()
            || self.player.is_some()
        {
            return;
        }
        let joining = self.mapping_join.is_some();
        let title = &left.title;
        let text = if joining {
            tr!("going back to the mapping session {title}...", "マッピングセッション {title} に戻っています...", "возвращаюсь в совместный маппинг {title}..."; [] [title])
        } else {
            tr!("You're in the mapping session {title}  ·  click to go back", "マッピングセッション {title} に参加中  ·  クリックで戻る", "Ты в совместном маппинге {title}  ·  нажми, чтобы вернуться"; [] [title])
        };
        let text = Canvas::fit(7.0, (c.width - 120.0).max(100.0), &text);
        let (y, h) = if mobile::active() {
            (38.0, 30.0)
        } else {
            (20.0, 16.0)
        };
        let w = Canvas::text_width(7.0, &text) + 34.0;
        let x = (c.width - w) / 2.0;
        let hover = c.hovered(x, y, w - 14.0, h);
        c.round_rect(
            [x, y],
            [w, h],
            5.0,
            rgba(if hover { 0x3b3478 } else { 0x26224a }, 0.97),
            rgba(0x8b7cff, 1.0),
            1.0,
        );
        c.circle(
            x + 8.0,
            y + h / 2.0,
            2.5,
            rgba(0x8b7cff, 1.0),
            rgba(0, 0.0),
            0.0,
        );
        c.text(
            x + 14.0,
            y + (h - 7.0) / 2.0 + 1.0,
            7.0,
            rgba(0xffffff, 1.0),
            &text,
        );
        c.hit(x, y, w - 14.0, h, hit::Hit::BackToSession);
        let close_hover = c.hovered(x + w - 14.0, y, 14.0, h);
        c.text(
            x + w - 11.0,
            y + (h - 7.0) / 2.0 + 0.5,
            7.0,
            rgba(if close_hover { 0xffffff } else { 0xa8a0d8 }, 1.0),
            "x",
        );
        c.hit(x + w - 14.0, y, 14.0, h, hit::Hit::ForgetSession);
    }

    fn draw_update(&mut self, c: &mut Canvas) {
        let menus = (self.scene.is_select() || self.in_settings()) || self.scene.update_corner();
        let account_only = !menus && self.scene.account_corner();
        if (menus || account_only)
            && !self.mobile_bar()
            && !self.startup_blocking()
            && self.changelog.is_none()
            && self.player.is_none()
            && self.guide.page.is_none()
        {
            let badge = match self.updater.status() {
                update::Status::Available { name, .. } => {
                    Canvas::text_width(7.0, &update_badge(&name)) + 20.0
                }
                update::Status::Downloading => Canvas::text_width(7.0, &updating_badge(1.0)) + 20.0,
                update::Status::Installed => {
                    Canvas::text_width(7.0, &restart_update_badge()) + 20.0
                }
                _ => 0.0,
            };
            let (chip_y, chip_h, chip_pad) = if mobile::active() {
                (0.0, 34.0, 28.0)
            } else {
                (2.0, 14.0, 14.0)
            };
            let chip_text = chip_y + (chip_h - 7.0) / 2.0 + 1.0;
            let right = c.width - 8.0 - badge;
            let x = if account_only {
                right + 6.0
            } else {
                let label = tr!("what's new", "更新内容", "что нового");
                let w = Canvas::text_width(7.0, label) + chip_pad;
                let x = right - w;
                let hover = c.hovered(x, chip_y, w, chip_h);
                c.round_rect(
                    [x, chip_y],
                    [w, chip_h],
                    4.0,
                    rgba(if hover { 0x2a2a38 } else { 0x1d1d27 }, 0.95),
                    rgba(0x3a3a4e, 1.0),
                    1.0,
                );
                c.text(
                    x + chip_pad / 2.0,
                    chip_text,
                    7.0,
                    rgba(if hover { 0xffffff } else { 0xc8c8d8 }, 1.0),
                    label,
                );
                c.hit(x, chip_y, w, chip_h, hit::Hit::Changelog);
                x
            };
            let relax = self.cfg.mods.relax();
            let me = if relax { self.me_relax } else { self.me };
            let (name, rest) = match (&self.mp_menu.account, me) {
                (Some(name), Some((pp, rank))) => (
                    name.clone(),
                    format!(
                        "  {}{pp:.0} pp{}",
                        if relax { "RX " } else { "" },
                        rank.map(|r| format!("  #{r}")).unwrap_or_default()
                    ),
                ),
                (Some(name), None) => (name.clone(), String::new()),
                (None, _) => (
                    tr!("log in", "ログイン", "войти").to_string(),
                    String::new(),
                ),
            };
            let pic = if self.mp_menu.account.is_some() {
                12.0
            } else {
                0.0
            };
            let name_w = social::styled_name_width(&name, 7.0);
            let aw = name_w + Canvas::text_width(7.0, &rest) + 14.0 + pic;
            let ax = x - 6.0 - aw;
            let hover = c.hovered(ax, chip_y, aw, chip_h);
            c.round_rect(
                [ax, chip_y],
                [aw, chip_h],
                4.0,
                rgba(if hover { 0x2a2a38 } else { 0x1d1d27 }, 0.95),
                rgba(
                    if self.mp_menu.account.is_some() {
                        accent()
                    } else {
                        0x3a3a4e
                    },
                    1.0,
                ),
                1.0,
            );
            if pic > 0.0 {
                c.avatar(&name, ax + 9.0, chip_y + chip_h / 2.0, 4.5, accent(), 1.0);
            }
            let white = rgba(0xffffff, 1.0);
            let nw = social::styled_name(c, ax + 7.0 + pic, chip_text, 7.0, &name, white, name_w);
            c.text(
                ax + 7.0 + pic + nw,
                chip_text,
                7.0,
                rgba(0xff8ad8, 1.0),
                &rest,
            );
            c.hit(ax, chip_y, aw, chip_h, hit::Hit::Account);
        }
        let text = match self.updater.status() {
            update::Status::Available { name, .. } => update_badge(&name),
            update::Status::Downloading => updating_badge(self.updater.progress()),
            update::Status::Installed => restart_update_badge(),
            _ => return,
        };
        if self.in_song() || self.startup_blocking() {
            return;
        }
        let w = Canvas::text_width(7.0, &text) + 14.0;
        let x = c.width - 8.0 - w;
        let hover = c.hovered(x, 2.0, w, 14.0);
        c.round_rect(
            [x, 2.0],
            [w, 14.0],
            4.0,
            rgba(if hover { 0x2f8f4a } else { 0x1f6b36 }, 0.95),
            rgba(0x86E05A, 1.0),
            1.0,
        );
        c.text(x + 7.0, 5.5, 7.0, rgba(0xffffff, 1.0), &text);
        c.hit(x, 2.0, w, 14.0, hit::Hit::Update);
    }

    fn request_skin_names(&mut self) {
        if self.skin_names_job.is_idle() {
            self.skin_names_job =
                Job::spawn(|| skin::list().into_iter().map(|(name, _)| name).collect());
        }
    }

    fn poll_skin_names(&mut self) {
        let Some(names) = self.skin_names_job.poll() else {
            return;
        };
        let changed = names != self.skin_names;
        self.skin_names = names;
        let step = std::mem::take(&mut self.skin_choice_step);
        if step != 0 {
            let current = self
                .skin_names
                .iter()
                .position(|name| name == &self.cfg.skin);
            let index = (current.map_or(0, |i| i as i32 + 1) as i64 + i64::from(step))
                .rem_euclid(self.skin_names.len() as i64 + 1);
            let name = if index == 0 {
                String::new()
            } else {
                self.skin_names[index as usize - 1].clone()
            };
            if name != self.cfg.skin {
                self.cfg.skin = name;
                self.skin_preview_pending = true;
                self.load_skin();
                self.cfg.save();
            }
        }
        if changed
            && let Some(list) = self
                .settings_ui
                .choices
                .as_ref()
                .filter(|list| matches!(list.item, Item::Skin | Item::SkinPart(_)))
        {
            let item = list.item;
            let search = list.search.clone();
            let selected = list
                .selected()
                .and_then(|index| list.names.get(index))
                .cloned();
            self.show_choices(item);
            if let Some(list) = &mut self.settings_ui.choices {
                if let Some(index) = list
                    .names
                    .iter()
                    .position(|name| Some(name) == selected.as_ref())
                {
                    list.cursor = index;
                }
                list.set_search(search);
                self.mob.reset_choices_scroll();
            }
        }
    }

    fn load_skin(&mut self) {
        self.request_skin(true);
    }

    fn request_skin(&mut self, reload: bool) {
        self.skin_loader
            .get_or_insert_with(skin::Loader::new)
            .request(
                skin::Key {
                    main: self.cfg.skin.clone(),
                    parts: self.cfg.skin_parts.clone(),
                    rate: self.audio.as_ref().map(|a| a.rate),
                    map_dir: self.skin_map.clone(),
                },
                reload,
            );
    }

    fn poll_skin(&mut self) {
        if let Some(ready) = self.skin_loader.as_ref().and_then(skin::Loader::poll)
            && self.skin_key.as_ref().is_none_or(|(key, image)| {
                *key != ready.key || !image.ptr_eq(&Arc::downgrade(&ready.assets.images))
            })
        {
            self.skin_key = Some((ready.key, Arc::downgrade(&ready.assets.images)));
            self.sprites_upload = Some(ready.assets.images.clone());
            skin::apply_map_spinner_warning(ready.assets.map_spinner);
            if let (Some(audio), Some(sounds)) = (&self.audio, &ready.assets.sounds) {
                audio.set_hitsounds(sounds.clone());
                if self.skin_preview_pending {
                    audio.sfx(audio::Sfx::Don);
                }
            }
            self.skin_preview_pending = false;
        }
    }

    fn follow_map_skin(&mut self) {
        let entry = if let Some((entry, _)) = self.scene.song_play() {
            Some(entry)
        } else if self.scene.select_screen() || self.scene.map_from_song_select() {
            self.preview_target()
        } else if self.scene.settings() {
            match self.behind.as_ref() {
                Some(b) if b.is_play() => b.song_play().map(|p| p.0),
                Some(b) if b.is_select() => self.preview_target(),
                _ => None,
            }
        } else {
            None
        };
        let dir = entry
            .and_then(|e| self.library.get(e))
            .and_then(|e| e.path.parent())
            .filter(|dir| self.cfg.map_skins && !self.select.map_skin_off(dir));
        if dir == self.skin_map_seen.as_deref() {
            return;
        }
        let dir = dir.map(Path::to_path_buf);
        self.skin_map_seen = dir.clone();
        self.skin_map = dir;
        self.request_skin(false);
    }

    fn picture_dir(&self) -> Option<PathBuf> {
        if let Some(e) = self.scene.screen_as::<MapEditor>() {
            return e.view.ed.path.parent().map(Path::to_path_buf);
        }
        let entry = if self.scene.previews_remote() {
            return self
                .browse
                .shown
                .and_then(|i| self.browse.remote.get(i))
                .and_then(|e| e.path.parent())
                .map(Path::to_path_buf);
        } else if let Some((entry, _)) = self.scene.song_play() {
            entry
        } else if self.scene.in_match() {
            self.scene
                .map_entry()
                .or_else(|| self.mp.as_ref()?.playing_entry())?
        } else if self.scene.spectating() {
            self.mp.as_ref()?.map_entry?
        } else if self.scene.watching() {
            self.scene.watched_map()?
        } else if self.scene.settings() {
            match self.behind.as_ref() {
                Some(b) if b.is_play() => b.song_play()?.0,
                _ => return None,
            }
        } else {
            return None;
        };
        self.library
            .get(entry)
            .and_then(|e| e.path.parent())
            .map(Path::to_path_buf)
    }

    fn open_custom_folder(&mut self) {
        let dir = self.custom_dir.clone();
        let _ = std::fs::create_dir_all(&dir);
        if !services::system::open_folder(&dir) {
            let dir = dir.display();
            self.toast(tr!(
                "taiko.rs's maps are in {dir}",
                "taiko.rsの譜面は{dir}にあります",
                "карты taiko.rs лежат в {dir}"; [] [dir]
            ));
        }
    }

    fn open_skins_folder(&mut self) {
        let Some(dir) = skin::own_dir() else { return };
        let _ = std::fs::create_dir_all(&dir);
        let opener = if cfg!(windows) {
            "explorer"
        } else {
            "xdg-open"
        };
        if std::process::Command::new(opener)
            .arg(&dir)
            .spawn()
            .is_err()
        {
            let dir = dir.display();
            self.toast(
                tr!("skins go in {dir}", "スキンは{dir}に置きます", "скины кладутся в {dir}"; [] [dir]),
            );
        }
    }

    fn append_maps(&mut self, fresh: Vec<Entry>) {
        let start = self.library.len();
        self.library.extend(fresh);
        self.library_indices.extend(&self.library, start);
        self.journey.invalidate_library_index();
        self.apply_cached_statuses();
        self.status_sweep_due = Some(Instant::now() + Duration::from_secs(10));
        if let Some(info) = &self.mapinfo {
            info.extend(
                self.library[start..]
                    .iter()
                    .enumerate()
                    .map(|(k, e)| (start + k, e.path.clone(), e.modified, e.size))
                    .collect(),
            );
            self.mapinfo_sorted = false;
        }
        self.list_collections();
        self.select.refilter(&self.library);
    }

    fn file_drag(&mut self, drag: FileDrag) {
        match drag {
            FileDrag::Hover => {
                self.drag_hover.get_or_insert_with(Instant::now);
            }
            FileDrag::Left => self.drag_hover = None,
            FileDrag::Drop(paths) => {
                self.drag_hover = None;
                for path in paths {
                    if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>()
                        && path
                            .file_name()
                            .is_some_and(|n| pictures::is_picture(&n.to_string_lossy()))
                    {
                        view.drop_picture(&path);
                        continue;
                    }
                    if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>()
                        && path
                            .file_name()
                            .is_some_and(|n| pictures::is_video(&n.to_string_lossy()))
                    {
                        view.drop_video(&path);
                        continue;
                    }
                    if self.scene.screen_mut::<EditorHome>().is_some() {
                        let rate = self.audio.as_ref().map(|a| a.rate);
                        let out = match self.scene.screen_mut::<EditorHome>() {
                            Some(h) => h.home.dropped(path, rate),
                            _ => editor::home::Out::None,
                        };
                        self.home_out(out);
                        continue;
                    }
                    if editor::home::is_audio(&path)
                        && self.scene.is_select()
                        && !self.picking_lobby_map
                        && self.mp.is_none()
                    {
                        self.open_editor_home();
                        let rate = self.audio.as_ref().map(|a| a.rate);
                        if let Some(h) = self.scene.screen_mut::<EditorHome>() {
                            h.home.dropped(path, rate);
                        }
                        continue;
                    }
                    let name = path
                        .file_stem()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if library::is_map_archive(&path) {
                        self.import_osz(path, &name, false);
                    } else if crate::tja_maps::is_tja_file(&path)
                        || crate::tja_maps::holds_tja(&path)
                    {
                        self.import_tja(&path, &name);
                    } else {
                        let file = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        self.toast(tr!("{file} isn't a map: drop .osz, .olz or .rsz files", "{file}は譜面ではありません: .osz、.olz、.rszファイルをドロップしてください", "{file} — не карта: бросайте файлы .osz, .olz или .rsz"; [] [file]));
                    }
                }
            }
        }
    }

    fn import_tja(&mut self, from: &Path, name: &str) {
        let Some(root) = self.tja_dir.clone() else {
            return;
        };
        let (from, name) = (from.to_path_buf(), name.to_string());
        self.tja_imports.push(Job::spawn(move || {
            let result = crate::tja_maps::import(&from, &root);
            (name, result)
        }));
    }

    fn poll_tja_imports(&mut self) {
        let mut done = Vec::new();
        self.tja_imports.retain_mut(|job| match job.poll_ended() {
            None => true,
            Some(result) => {
                done.extend(result);
                false
            }
        });
        for (name, result) in done {
            match result {
                Ok(_) => {
                    self.toast(tr!("{name} added to the TJA charts", "{name}をTJA譜面に追加しました", "{name} добавлен в TJA-чарты"; [] [name]));
                    self.refresh_library(false);
                }
                Err(e) => self.toast(tr!("can't add {name}: {e}", "{name}を追加できません: {e}", "не получилось добавить {name}: {e}"; [] [name, e])),
            }
        }
    }

    fn open_archive(&mut self, path: PathBuf) {
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.import_osz(path, &name, false);
    }

    fn import_osz(&mut self, archive: PathBuf, name: &str, temporary: bool) {
        let maps = match download::archive_maps(&archive) {
            Ok(maps) if !maps.is_empty() => maps,
            result => {
                if temporary {
                    let _ = std::fs::remove_file(&archive);
                }
                self.toast(match result {
                    Err(e) => format!("{name}: {e}"),
                    Ok(_) => tr!("{name} has no maps in it", "{name}には譜面がありません", "в {name} нет карт"; [] [name]),
                });
                return;
            }
        };
        let pending: std::collections::HashSet<u64> = self
            .downloads
            .iter()
            .flat_map(|j| j.maps.iter().copied())
            .collect();
        let (fresh, home) = library::osz_news(&self.library, &self.select.gone, &pending, &maps);
        let stale = home.is_some_and(|home| {
            self.select.custom_folder.contains_key(home)
                && self
                    .library
                    .iter()
                    .filter(|e| {
                        e.path.parent() == Some(home) && !self.select.gone.contains(&e.path)
                    })
                    .any(|e| !maps.iter().any(|m| m.1 == e.hash()))
        });
        if fresh == 0 && !stale {
            if temporary {
                let _ = std::fs::remove_file(&archive);
            }
            let here = home.map(|home| {
                main_maps(
                    self.library
                        .iter()
                        .filter(|e| e.path.parent() == Some(home)),
                )
            });
            self.reveal_maps(here.unwrap_or_default());
            self.toast(tr!("{name} is already in your songs", "{name}はもう曲の中にあります", "{name} уже есть среди ваших песен"; [] [name]));
            return;
        }
        let legacy_home = home.is_some_and(|d| !d.starts_with(&self.custom_dir));
        let own_home = home
            .filter(|d| d.starts_with(&self.custom_dir))
            .map(Path::to_path_buf);
        let own =
            !legacy_home && (library::is_rsz(&archive) || download::is_custom_archive(&archive));
        let root = if own {
            self.custom_dir.clone()
        } else {
            self.songs_dir.clone()
        };
        let folder = home
            .filter(|d| d.parent() == Some(root.as_path()))
            .and_then(|d| d.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        self.toast(
            tr!("importing {name}...", "{name}を取り込み中...", "добавляем {name}..."; [] [name]),
        );
        if let Some(id) = download::archive_manifest(&archive)
            .and_then(|m| m.id.map(|id| (id, m)))
            .filter(|_| !legacy_home)
        {
            let (id, manifest) = id;
            let install = custom::store::Install {
                id,
                version: manifest.version,
                updated: manifest.updated,
                origin: Some(custom::Origin::Site),
                name: download::safe_folder_name(name),
                folder: own_home,
            };
            let job = download::import_custom(
                archive,
                name,
                self.custom_dir.clone(),
                install,
                temporary,
                maps.into_iter().map(|m| m.1).collect(),
            );
            self.downloads.push(job);
            return;
        }
        let job = download::import(
            archive,
            folder.as_deref().unwrap_or(name),
            root,
            temporary,
            maps.into_iter().map(|m| m.1).collect(),
            own.then_some(custom::Origin::Import),
        );
        self.downloads.push(job);
    }

    fn draw_drag_hover(&self, canvas: &mut Canvas, now: Instant) {
        let Some(since) = self.drag_hover else { return };
        let a = (now.saturating_duration_since(since).as_secs_f32() / 0.12).min(1.0);
        let (w, h) = (canvas.width, render::VIRTUAL_HEIGHT);
        canvas.rect(0.0, 0.0, w, h, rgba(0x000000, 0.6 * a));
        canvas.round_rect(
            [24.0, 24.0],
            [w - 48.0, h - 48.0],
            16.0,
            rgba(0x000000, 0.0),
            rgba(accent(), 0.9 * a),
            2.5,
        );
        let drop = tr!(
            "Drop .osz, .olz or .rsz maps to add them",
            ".osz、.olz、.rszの譜面をドロップで追加",
            "Бросьте карты .osz, .olz или .rsz, чтобы добавить"
        );
        canvas.text_centered(
            w / 2.0,
            h / 2.0 - 22.0,
            18.0,
            rgba(0xffffff, a),
            &Canvas::fit(18.0, w - 64.0, drop),
        );
        let dir = self.songs_dir.display();
        let to = Canvas::fit(
            9.0,
            w - 96.0,
            &tr!("into {dir}", "追加先: {dir}", "в {dir}"; [] [dir]),
        );
        canvas.text_centered(w / 2.0, h / 2.0 + 14.0, 9.0, rgba(0x9a9ab0, a), &to);
    }

    fn show_in_folder(&mut self, path: &std::path::Path) {
        use std::process::Command;
        #[cfg(windows)]
        let opened = {
            // Explorer wants `/select,"C:\full\path"`: the whole argument quoted (as `arg` would,
            // since video names have spaces) or a relative or forward-slashed path opens Documents.
            use std::os::windows::process::CommandExt;
            let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
            let mut arg = std::ffi::OsString::from("/select,\"");
            arg.push(full.as_os_str());
            arg.push("\"");
            Command::new("explorer").raw_arg(arg).spawn().is_ok()
        };
        #[cfg(not(windows))]
        let opened = if cfg!(target_os = "macos") {
            Command::new("open").arg("-R").arg(path).spawn().is_ok()
        } else {
            let uri = file_uri(path);
            let selected = Command::new("dbus-send")
                .args([
                    "--session",
                    "--print-reply",
                    "--dest=org.freedesktop.FileManager1",
                    "--type=method_call",
                    "/org/freedesktop/FileManager1",
                    "org.freedesktop.FileManager1.ShowItems",
                ])
                .arg(format!("array:string:{uri}"))
                .arg("string:")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            selected
                || path
                    .parent()
                    .is_some_and(|dir| Command::new("xdg-open").arg(dir).spawn().is_ok())
        };
        if !opened {
            self.toast(tr!("the video is in {}", "動画は{}にあります", "видео в {}"; [path.parent().unwrap_or(path).display()] []));
        }
    }

    fn toggle_fullscreen(&mut self, window: Option<&Window>) {
        self.fullscreen = window.map_or(!self.fullscreen, |w| w.fullscreen().is_none());
        if let Some(w) = window {
            w.set_fullscreen(self.fullscreen.then_some(Fullscreen::Borderless(None)));
        }
        self.cfg.fullscreen = self.fullscreen;
        self.cfg.save();
    }

    #[cfg(test)]
    fn leave_calibration(&mut self, apply: bool) {
        if let Some(run) = self.scene.screen_mut::<screens::calibration::Calibration>() {
            let back = run.take_back();
            self.stop_audio();
            self.scene = back;
            return;
        }
        if self.scene.calibrating() {
            let key = if apply {
                KeyCode::Enter
            } else {
                KeyCode::Escape
            };
            self.screen_key(screens::screen::Key {
                code: key,
                repeat: false,
                text: None,
                at: Instant::now(),
                window: None,
            });
        } else {
            self.stop_audio();
        }
    }

    fn apply_live_offset(&mut self) {
        if self.cfg.hotkeys.get(keys::Hotkey::ApplyOffset).is_none() {
            return;
        }
        let Some(entry) = self.song_entry() else {
            return;
        };
        let (true, Some(game)) = (self.scene.plays_song(), self.play.as_deref()) else {
            return;
        };
        match game.offset_suggestion(self.play_offset) {
            Some(h) if !h.significant => {
                let text = tr!("offset already within +-{:.1} ms of your hits", "オフセットはもう叩きの±{:.1} ms以内です", "смещение уже в пределах +-{:.1} мс от ударов"; [h.estimate.margin_ms] []);
                self.toast(text);
            }
            Some(h) if self.modifiers_shift => {
                let was = self.cfg.shown_offset();
                let shown = game.suggested_shown_offset(h.estimate.suggested_offset);
                self.cfg.set_shown_offset(shown);
                self.cfg.save();
                self.refresh_play_offset();
                self.toast(tr!("offset {:+.0} ms for all maps (was {was:+.0})", "全譜面のオフセット {:+.0} ms (前は{was:+.0})", "смещение {:+.0} мс для всех карт (было {was:+.0})"; [self.cfg.shown_offset()] [was]));
            }
            Some(h) => {
                let was = self.map_offset(Some(entry));
                let map = (self.cfg.offset_ms - h.estimate.suggested_offset) * self.song_rate();
                self.set_map_offset(entry, map);
                self.toast(tr!("this map: offset {map:+.0} ms (was {was:+.0})", "この譜面: オフセット {map:+.0} ms (前は{was:+.0})", "эта карта: смещение {map:+.0} мс (было {was:+.0})"; [] [map, was]));
            }
            None => self.toast(
                tr!(
                    "need at least 10 hits for a suggestion",
                    "提案には10回以上叩く必要があります",
                    "для подсказки нужно хотя бы 10 ударов"
                )
                .into(),
            ),
        }
    }

    fn song_entry(&self) -> Option<usize> {
        if let Some(entry) = self.scene.map_entry() {
            Some(entry)
        } else if self.scene.in_room() && !self.scene.room_lobby() {
            self.mp.as_ref().and_then(|s| s.playing_entry())
        } else {
            None
        }
    }

    fn offset_entry(&self) -> Option<usize> {
        if self.scene.spectating() {
            self.mp.as_ref().and_then(|s| s.map_entry)
        } else if self.scene.room_lobby() {
            self.mp.as_ref().and_then(|s| s.playing_entry())
        } else if self.scene.watching() {
            self.scene.watched_map()
        } else if self.scene.select_screen() || self.scene.map_from_song_select() {
            self.select.selected()
        } else {
            self.song_entry()
        }
    }

    fn map_offset(&self, entry: Option<usize>) -> f64 {
        if self.map_offsets.is_empty() {
            return 0.0;
        }
        entry
            .and_then(|i| self.library.get(i))
            .and_then(|e| self.map_offsets.get(&e.hash()))
            .copied()
            .unwrap_or(0.0)
    }

    fn set_map_offset(&mut self, entry: usize, ms: f64) {
        let Some(e) = self.library.get(entry) else {
            return;
        };
        let ms = ms.round();
        if ms == 0.0 {
            self.map_offsets.remove(&e.hash());
        } else {
            self.map_offsets.insert(e.hash(), ms);
        }
        config::save_map_offsets(&self.map_offsets);
        self.refresh_play_offset();
    }

    fn song_rate(&self) -> f64 {
        let rate = match &self.scene {
            _ if self.scene.plays_song() && self.play.is_some() => {
                self.play.as_ref().map_or(1.0, |game| game.speed().r0)
            }
            _ => self
                .cfg
                .mods
                .rate_override()
                .map_or(self.cfg.rate, |(rate, _)| rate),
        };
        rate.max(0.01)
    }

    fn set_offset_scale(&mut self, scale: config::OffsetScale) {
        self.cfg.set_offset_scale(scale);
        self.cfg.save();
        self.refresh_play_offset();
    }

    fn refresh_play_offset(&mut self) {
        self.follow_latency();
        let was = self.play_offset;
        let offset = self.map_offset(self.offset_entry());
        self.play_offset = self.cfg.offset_ms - offset / self.song_rate();
        if self.play_offset != was {
            audiolog::line(&format!(
                "offset total={} global={}",
                self.play_offset, self.cfg.offset_ms
            ));
        }
        self.preview.map_offset = offset;
        if self.scene.plays_song()
            && let Some(game) = self.play.as_deref_mut()
        {
            game.set_shown_offset(self.cfg.shown_offset());
            game.set_latency(self.cfg.offset_latency_ms);
        }
    }

    fn follow_latency(&mut self) {
        let Some(audio) = &self.audio else { return };
        let (latency, _) = audio.latencies_ms();
        self.apply_latency(latency, audio.latency_settled());
    }

    fn apply_latency(&mut self, latency: f64, settled: bool) {
        let moved = (latency - self.cfg.offset_latency_ms).abs() > 0.01;
        if (moved || (settled && self.cfg.offset_pending)) && self.cfg.set_latency(latency, settled)
        {
            self.cfg.save();
        }
    }

    fn restart_map(&mut self) {
        if let Some((entry, from)) = self.scene.song_play() {
            let to = self.scene.song_play_end();
            self.retry_slice(entry, from, to);
        } else if let Some(r) = self.scene.screen_as::<ResultsScreen>().filter(|r| !r.gone) {
            let (entry, from, to) = (r.entry, r.from, r.to);
            self.retry_slice(entry, from, to);
        }
    }

    fn toggle_preview_held(&mut self) {
        self.preview.held = !self.preview.held;
        if let Some(a) = &self.audio {
            a.set_paused(self.preview.held);
        }
    }

    fn hold_retry(&mut self) {
        if !self.cfg.instant_restart {
            self.restart_map();
            return;
        }
        self.retry_hold.get_or_insert(self.last_key);
    }

    #[cfg(test)]
    pub(crate) fn key_released(&mut self, code: KeyCode) {
        self.key_released_at(code, Instant::now());
    }

    pub(crate) fn key_released_at(&mut self, code: KeyCode, now: Instant) {
        if self.scene.is_play()
            && let Some(k) = self.drum_slot(code)
            && let Some(game) = self.play.as_deref_mut()
        {
            game.release(k, now, self.play_offset);
        }
        if self.pending_restart.as_ref().is_some_and(|r| {
            r.held
                .is_some_and(|c| c.key == code || c.uses_modifier(code))
        }) {
            self.cancel_restart_at(now);
        }
        if self.retry_hold.is_some_and(|(key, _)| {
            key == code
                || self
                    .cfg
                    .hotkeys
                    .get(keys::Hotkey::QuickRetry)
                    .is_some_and(|chord| chord.uses_modifier(code))
        }) {
            self.retry_hold = None;
        }
    }

    fn retry_progress(&self, now: Instant) -> Option<f32> {
        let (_, at) = self.retry_hold?;
        let held = now.saturating_duration_since(at).as_secs_f64() * 1000.0;
        Some((held / RETRY_HOLD_MS).min(1.0) as f32)
    }

    fn poll_retry(&mut self, now: Instant) {
        if !self.scene.is_play() {
            self.retry_hold = None;
        }
        if self.retry_progress(now).is_some_and(|t| t >= 1.0) {
            self.retry_hold = None;
            self.restart_map();
            if let Some(r) = self.pending_restart.as_mut() {
                r.held = self.cfg.hotkeys.get(keys::Hotkey::QuickRetry);
                r.at = Some(now);
            }
        }
    }

    fn pause_key(&mut self, code: KeyCode) {
        let marathon = self.journey.marathon.is_some() && self.journey.in_play;
        let hardcore_marathon = marathon && self.cfg.journey_hardcore;
        if code == KeyCode::KeyO {
            self.apply_live_offset();
            return;
        }
        if code == KeyCode::Backquote {
            if !hardcore_marathon {
                self.hold_retry();
            }
            return;
        }
        if code == KeyCode::KeyR && self.modifiers_ctrl {
            if !hardcore_marathon {
                self.restart_map();
            }
            return;
        }
        let (Some((entry, from)), Some(game)) = (self.scene.song_play(), self.play.as_deref_mut())
        else {
            return;
        };
        if game.resuming().is_some() {
            if code == KeyCode::Escape {
                game.cancel_resume();
            }
            return;
        }
        let delay = Duration::from_millis(self.cfg.resume_delay_ms as u64);
        let item_count = if hardcore_marathon { 3 } else { PAUSE_ITEMS };
        let cursor = game.paused().unwrap_or(0).min(item_count - 1);
        match code {
            KeyCode::ArrowUp => game.set_pause_cursor((cursor + item_count - 1) % item_count),
            KeyCode::ArrowDown => game.set_pause_cursor((cursor + 1) % item_count),
            KeyCode::Escape => game.resume_after(delay, sound(&self.audio)),
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => match cursor {
                0 => game.resume_after(delay, sound(&self.audio)),
                1 if hardcore_marathon => self.open_settings(),
                2 if hardcore_marathon => self.marathon_end(),
                1 if marathon => self.marathon_skip_map(),
                2 if marathon => {
                    let to = self.scene.song_play_end();
                    self.retry_now_slice(entry, from, to);
                }
                4 if marathon => self.marathon_end(),
                1 => {
                    let (e, f, t) = (entry, from, self.scene.song_play_end());
                    self.retry_now_slice(e, f, t);
                }
                2 => self.open_dropdown(),
                3 => self.open_settings(),
                _ => self.show_select(),
            },
            _ => {}
        }
    }

    fn handle_global_key(&mut self, key: KeyCode, window: Option<&Window>) -> bool {
        let step = if self.modifiers_shift { 5.0 } else { 1.0 };
        match key {
            KeyCode::Minus | KeyCode::Equal | KeyCode::NumpadSubtract | KeyCode::NumpadAdd
                if self.player.as_ref().is_some_and(|p| p.searching)
                    || (self.scene.is_select()
                        && self.select.searching
                        && !self.modifiers_ctrl)
                    || self.settings_search_takes_text() =>
            {
                return false;
            }
            KeyCode::Minus | KeyCode::NumpadSubtract | KeyCode::Equal | KeyCode::NumpadAdd
                if self.modifiers_ctrl =>
            {
                let d = if matches!(key, KeyCode::Minus | KeyCode::NumpadSubtract) {
                    -step
                } else {
                    step
                };
                self.cfg.visual_offset_ms += d;
                self.cfg.save();
                self.toast(tr!("visual offset {:+.0} ms (notes drawn earlier)", "表示オフセット {:+.0} ms (ノーツを早めに描画)", "смещение картинки {:+.0} мс (ноты раньше)"; [self.cfg.visual_offset_ms] []));
                return true;
            }
            KeyCode::Minus | KeyCode::NumpadSubtract | KeyCode::Equal | KeyCode::NumpadAdd => {
                let d = if matches!(key, KeyCode::Minus | KeyCode::NumpadSubtract) {
                    -step
                } else {
                    step
                };
                match self.song_entry() {
                    Some(entry) => {
                        let ms = self.map_offset(Some(entry)) + d;
                        self.set_map_offset(entry, ms);
                        let text = tr!("this map: offset {ms:+.0} ms (total {:+.0})", "この譜面: オフセット {ms:+.0} ms (合計 {:+.0})", "эта карта: смещение {ms:+.0} мс (всего {:+.0})"; [self.cfg.shown_of_play(self.play_offset)] [ms]);
                        self.toast(text);
                    }
                    None => {
                        self.cfg.set_shown_offset(self.cfg.shown_offset() + d);
                        self.cfg.save();
                        self.refresh_play_offset();
                        self.toast(tr!("offset {:+.0} ms (all maps)", "オフセット {:+.0} ms (全譜面)", "смещение {:+.0} мс (все карты)"; [self.cfg.shown_offset()] []));
                    }
                }
                return true;
            }
            KeyCode::F3 | KeyCode::F4 if self.mid_song() => {
                self.toast(scroll_in_select().into());
                return true;
            }
            KeyCode::F3 => {
                self.cfg.scroll_speed = config::step_scroll_speed(self.cfg.scroll_speed, -1.0)
            }
            KeyCode::F4 => {
                self.cfg.scroll_speed = config::step_scroll_speed(self.cfg.scroll_speed, 1.0)
            }
            KeyCode::F7 => {
                self.cfg.present = self.step_present(1);
                self.cfg.save();
                let note = if self.cfg.menu_vsync && !self.player_plays() {
                    tr!(
                        " (menus stay on vsync)",
                        " (メニューは垂直同期のまま)",
                        " (меню остаются с vsync)"
                    )
                } else {
                    ""
                };
                let text = tr!("gameplay present mode: {}{note}", "プレイ中の表示モード: {}{note}", "режим вывода в игре: {}{note}"; [self.cfg.present.name()] [note]);
                self.toast(text);
                return true;
            }
            KeyCode::F8 => {
                let i = FPS_CAPS
                    .iter()
                    .position(|&c| c == self.cfg.fps_cap)
                    .unwrap_or(0);
                self.cfg.fps_cap = FPS_CAPS[(i + 1) % FPS_CAPS.len()];
                let mut text = if self.cfg.fps_cap == 0 {
                    tr!(
                        "fps cap: unlimited",
                        "FPSの上限: 無制限",
                        "ограничение FPS: нет"
                    )
                    .to_string()
                } else {
                    tr!("fps cap: {}", "FPSの上限: {}", "ограничение FPS: {}"; [self.cfg.fps_cap] [])
                };
                if self.present == PresentChoice::Fifo {
                    text.push_str(tr!(
                        " (mailbox/immediate only)",
                        " (mailbox/immediateのみ)",
                        " (только mailbox/immediate)"
                    ));
                }
                self.toast(text);
                self.cfg.save();
                return true;
            }
            KeyCode::F10 => {
                self.cfg.show_fps = self.cfg.show_fps.step(1);
                self.cfg.save();
                return true;
            }
            KeyCode::F11 => {
                self.toggle_fullscreen(window);
                return true;
            }
            KeyCode::F12 => {
                self.screenshot_due = true;
                return true;
            }
            KeyCode::KeyQ if self.modifiers_ctrl => {
                self.ask_quit();
                return true;
            }
            KeyCode::KeyU if self.modifiers_ctrl && !self.modifiers_shift && !self.in_song() => {
                self.update_now();
                return true;
            }
            _ => return false,
        }
        self.toast(tr!("scroll speed {:.2}x", "スクロール速度 {:.2}x", "скорость прокрутки {:.2}x"; [self.cfg.scroll_speed] []));
        self.cfg.save();
        true
    }

    pub(crate) fn watching_play(&self, game: &Game) -> bool {
        game.replay().is_some() || self.auto || game.mods().has(mods::Mod::Autoplay)
    }

    pub(crate) fn seek_play(&mut self, t: f64) {
        let Some(game) = self.play.as_deref_mut() else {
            return;
        };
        if game.replay().is_none() && (self.auto || game.mods().has(mods::Mod::Autoplay)) {
            game.set_autoplay_style(self.cfg.autoplay);
            game.seek_autoplay(t, sound(&self.audio), self.play_offset);
        } else {
            game.seek(t, sound(&self.audio), self.play_offset);
        }
    }

    fn replay_seek_to_pointer(&mut self, grabbed: bool) -> bool {
        let Some([x, y, w, h]) = self.replay_bar else {
            return false;
        };
        let (vx, vy) = self.mouse_virtual();
        if !grabbed && !(vx >= x - 6.0 && vx <= x + w + 6.0 && vy >= y && vy <= y + h) {
            return false;
        }
        let (true, Some(game)) = (self.scene.is_play(), self.play.as_deref()) else {
            return false;
        };
        let (start, end) = game.span();
        let t = start + ((vx - x) / w.max(1.0)).clamp(0.0, 1.0) as f64 * (end - start);
        self.seek_play(t);
        true
    }

    fn cursor_hidden(&self, now: Instant) -> bool {
        let playing = if self.scene.holds_game() {
            self.game().is_some_and(|game| game.paused().is_none())
        } else if self.scene.watching() {
            !self.social.open
        } else {
            false
        };
        if self.idle.amount() >= 1.0 {
            return true;
        }
        playing
            && self.grip.is_none()
            && self.replay_scrub.is_none()
            && self.settings_ui.dropdown.is_none()
            && now.saturating_duration_since(self.mouse_moved_at) >= Duration::from_secs(1)
    }

    fn area_editable(&self) -> bool {
        self.scene.is_play() || self.scene.area_editable()
    }

    fn refresh_presets(&mut self) {
        self.resolutions = layout::presets(
            &self.monitor_modes,
            self.window_w as u32,
            self.window_h as u32,
        );
    }

    fn current_preset(&self) -> Option<(u32, u32)> {
        let a = self.cfg.playfield_area;
        self.preset_list().into_iter().find(|&(w, h)| {
            let p = layout::preset_area(w, h, self.window_w, self.window_h);
            (p.w - a.w).abs() * self.window_w < 1.5 && (p.h - a.h).abs() * self.window_h < 1.5
        })
    }

    fn window_sizes(&self) -> Vec<(u32, u32)> {
        let (mw, mh) = self.monitor_size;
        let sizes = layout::presets(&self.monitor_modes, mw, mh.saturating_sub(60));
        layout::group_presets(&sizes, self.monitor_size)
            .into_iter()
            .flat_map(|(_, l)| l)
            .collect()
    }

    fn screen_size(&self) -> (u32, u32) {
        (self.window_w as u32, self.window_h as u32)
    }

    fn preset_groups(&self) -> Vec<(&'static str, Vec<(u32, u32)>)> {
        let saved = &self.cfg.saved_presets;
        let others: Vec<(u32, u32)> = self
            .resolutions
            .iter()
            .copied()
            .filter(|r| !saved.contains(r))
            .collect();
        let mut groups = layout::group_presets(&others, self.screen_size());
        if !saved.is_empty() {
            groups.insert(0, (settings::SAVED, saved.clone()));
        }
        groups
    }

    fn fits_window(&self, (w, h): (u32, u32)) -> bool {
        w <= self.window_w as u32 && h <= self.window_h as u32
    }

    fn preset_list(&self) -> Vec<(u32, u32)> {
        self.preset_groups()
            .into_iter()
            .flat_map(|(_, l)| l)
            .collect()
    }

    fn apply_preset(&mut self, (w, h): (u32, u32)) {
        if !self.fits_window((w, h)) {
            self.toast(tr!("{w}x{h} doesn't fit this window", "{w}x{h}はこのウィンドウに収まりません", "{w}x{h} не помещается в окно"; [] [w, h]));
            return;
        }
        if let Some(old) = self.current_preset() {
            let a = self.cfg.playfield_area;
            self.cfg.preset_spots.retain(|(s, _)| *s != old);
            self.cfg.preset_spots.push((old, (a.x, a.y)));
        }
        let mut area = layout::preset_area(w, h, self.window_w, self.window_h);
        if let Some(&(_, (x, y))) = self.cfg.preset_spots.iter().find(|(s, _)| *s == (w, h)) {
            area = Area { x, y, ..area }.clamped();
        }
        self.cfg.playfield_area = area;
        self.cfg.save();
        self.toast(tr!("playfield {w}x{h}", "プレイフィールド {w}x{h}", "поле {w}x{h}"; [] [w, h]));
    }

    fn cycle_preset(&mut self, dir: i32) {
        let list: Vec<(u32, u32)> = self
            .preset_list()
            .into_iter()
            .filter(|&r| self.fits_window(r))
            .collect();
        if list.is_empty() {
            self.toast(
                tr!(
                    "no smaller resolutions fit this window",
                    "このウィンドウに収まる、より小さい解像度はありません",
                    "меньших разрешений для этого окна нет"
                )
                .into(),
            );
            return;
        }
        let n = list.len() as i32;
        let i = match self
            .current_preset()
            .and_then(|p| list.iter().position(|&r| r == p))
        {
            Some(i) => (i as i32 + dir).rem_euclid(n),
            None => {
                if dir > 0 {
                    0
                } else {
                    n - 1
                }
            }
        } as usize;
        self.apply_preset(list[i]);
    }

    fn open_dropdown(&mut self) {
        let list = self.preset_list();
        let cursor = self
            .current_preset()
            .and_then(|p| list.iter().position(|&r| r == p))
            .unwrap_or(0);
        self.settings_ui.dropdown = Some(Dropdown::new(cursor));
    }

    fn dropdown_key(&mut self, code: KeyCode) {
        if let Some(dd) = &mut self.settings_ui.dropdown {
            dd.show_cursor();
        }
        let list = self.preset_list();
        let n = list.len();
        let saved = self.cfg.saved_presets.len();
        let shift = self.modifiers_shift;
        let Some(dd) = &mut self.settings_ui.dropdown else {
            return;
        };
        if let Some((_, text)) = &mut dd.editing {
            match code {
                KeyCode::Escape => dd.editing = None,
                KeyCode::Backspace => settings::caret_backspace(text, &mut dd.caret),
                KeyCode::ArrowLeft
                | KeyCode::ArrowRight
                | KeyCode::Home
                | KeyCode::End
                | KeyCode::Delete => {
                    settings::caret_nav(text, &mut dd.caret, code);
                }
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    if let Some((index, text)) = dd.editing.take() {
                        self.finish_preset_edit(index, text);
                    }
                }
                _ => {
                    if let Some(ch) = size_char(code) {
                        settings::caret_insert(
                            text,
                            &mut dd.caret,
                            ch.encode_utf8(&mut [0; 4]),
                            11,
                        );
                    }
                }
            }
            return;
        }
        let on_saved = dd.cursor < saved;
        match code {
            KeyCode::ArrowUp if shift && on_saved => self.preset_action(PresetAction::Up),
            KeyCode::ArrowDown if shift && on_saved => self.preset_action(PresetAction::Down),
            KeyCode::KeyS => self.preset_action(PresetAction::SaveCurrent),
            KeyCode::KeyA | KeyCode::Insert => self.preset_action(PresetAction::Add),
            KeyCode::KeyE | KeyCode::F2 => self.preset_action(PresetAction::Edit),
            KeyCode::Delete => self.preset_action(PresetAction::Delete),
            KeyCode::ArrowUp => dd.cursor = dd.cursor.saturating_sub(1),
            KeyCode::ArrowDown => dd.cursor = (dd.cursor + 1).min(n.saturating_sub(1)),
            KeyCode::PageUp => dd.cursor = dd.cursor.saturating_sub(8),
            KeyCode::PageDown => dd.cursor = (dd.cursor + 8).min(n.saturating_sub(1)),
            KeyCode::Home => dd.cursor = 0,
            KeyCode::End => dd.cursor = n.saturating_sub(1),
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                let pick = list.get(dd.cursor).copied();
                self.settings_ui.dropdown = None;
                if let Some(p) = pick {
                    self.apply_preset(p);
                }
            }
            KeyCode::Escape | KeyCode::Backspace | KeyCode::Tab => self.settings_ui.dropdown = None,
            _ => {}
        }
    }

    fn preset_action(&mut self, action: PresetAction) {
        let saved = self.cfg.saved_presets.len();
        let size = self.playfield_size();
        let Some(dd) = &mut self.settings_ui.dropdown else {
            return;
        };
        dd.show_cursor();
        let i = dd.cursor;
        match action {
            PresetAction::SaveCurrent => {
                if let Some(at) = self.cfg.saved_presets.iter().position(|&p| p == size) {
                    dd.cursor = at;
                    self.toast(tr!("{}x{} is already saved", "{}x{}はもう保存されています", "{}x{} уже сохранён"; [size.0, size.1] []));
                    return;
                }
                self.cfg.saved_presets.push(size);
                dd.cursor = saved;
                self.toast(
                    tr!("saved {}x{}", "{}x{}を保存しました", "сохранён {}x{}"; [size.0, size.1] []),
                );
            }
            PresetAction::Add => {
                dd.editing = Some((None, String::new()));
                dd.caret = 0;
                return;
            }
            PresetAction::Edit if i < saved => {
                let (w, h) = self.cfg.saved_presets[i];
                let text = format!("{w}x{h}");
                dd.caret = text.chars().count();
                dd.editing = Some((Some(i), text));
                return;
            }
            PresetAction::Delete if i < saved => {
                let (w, h) = self.cfg.saved_presets.remove(i);
                self.toast(
                    tr!("removed {w}x{h}", "{w}x{h}を削除しました", "удалён {w}x{h}"; [] [w, h]),
                );
            }
            PresetAction::Up if i > 0 && i < saved => {
                self.cfg.saved_presets.swap(i, i - 1);
                dd.cursor = i - 1;
            }
            PresetAction::Down if i + 1 < saved => {
                self.cfg.saved_presets.swap(i, i + 1);
                dd.cursor = i + 1;
            }
            _ => return,
        }
        let n = self.preset_list().len();
        if let Some(dd) = &mut self.settings_ui.dropdown {
            dd.cursor = dd.cursor.min(n.saturating_sub(1));
        }
        self.cfg.save();
    }

    fn finish_preset_edit(&mut self, index: Option<usize>, text: String) {
        let Some(size) = layout::parse_size(&text) else {
            self.toast(
                tr!(
                    "type a size like 1280x720",
                    "1280x720のようにサイズを入力",
                    "введите размер вроде 1280x720"
                )
                .into(),
            );
            if let Some(dd) = &mut self.settings_ui.dropdown {
                dd.caret = text.chars().count();
                dd.editing = Some((index, text));
            }
            return;
        };
        let saved = &mut self.cfg.saved_presets;
        let cursor = match saved.iter().position(|&p| p == size) {
            Some(at) if Some(at) != index => {
                self.toast(tr!("{}x{} is already saved", "{}x{}はもう保存されています", "{}x{} уже сохранён"; [size.0, size.1] []));
                at
            }
            _ => match index {
                Some(i) => {
                    saved[i] = size;
                    i
                }
                None => {
                    saved.push(size);
                    saved.len() - 1
                }
            },
        };
        self.cfg.save();
        if let Some(dd) = &mut self.settings_ui.dropdown {
            dd.cursor = cursor;
        }
    }

    fn mouse_virtual(&self) -> (f32, f32) {
        let k = render::VIRTUAL_HEIGHT / self.window_h.max(1.0);
        (self.mouse.0 as f32 * k, self.mouse.1 as f32 * k)
    }

    fn mouse_select(&self) -> (f32, f32) {
        let (x, y) = self.mouse_virtual();
        let k = self.select_scale.max(1e-3);
        (x / k - self.select_left, y / k)
    }

    fn turn_volume(&mut self, notches: i32) {
        let changed = self.volume.turn(&mut self.cfg, notches, Instant::now());
        if changed {
            self.apply_volume();
            self.volume_save_at = Some(Instant::now() + Duration::from_millis(250));
        }
        if changed && self.volume.selected == volume::HITSOUNDS && !self.in_song() {
            self.sfx(audio::Sfx::Kat);
        }
    }

    fn wheel(&mut self, notches: i32) {
        if self.idle.input(Instant::now()) {
            return;
        }
        if notches == 0 {
            return;
        }
        if self.layers_wheel(notches) {
            return;
        }
        if self.scene.screen_is::<MapEditor>() && !self.social.open {
            let keys = self.editor_keys();
            let mine = !self.volume.hovering(Instant::now())
                && match self.scene.screen_mut::<MapEditor>() {
                    Some(MapEditor { view, .. }) => view.wheel(notches, keys),
                    None => true,
                };
            if !mine {
                self.turn_volume(notches);
            }
            return;
        }
        if self.scene.screen_mut::<EditorHome>().is_some() && !self.social.open {
            let x = self.mouse_virtual().0;
            let keys = self.editor_keys();
            if let Some(h) = self.scene.screen_mut::<EditorHome>() {
                h.home.wheel(notches, x, keys.ctrl || keys.alt);
            }
            return;
        }
        if let Some(dd) = &mut self.settings_ui.dropdown {
            dd.wheel(notches);
            return;
        }
        if self.scene.screen_is::<Lobby>()
            && self
                .mp
                .as_ref()
                .is_some_and(|s| s.difficulty_menu.is_some())
        {
            self.scroll_lobby_difficulty_menu(-notches * 2);
            return;
        }
        if self.scene.is_select() && self.select.clears_open {
            return;
        }
        if self.scene.is_select() && self.select.lens_ui.is_some() {
            let (vx, vy) = self.mouse_virtual();
            if matches!(self.hit_at(vx, vy), Some(hit::Hit::Lens(_))) {
                return;
            }
        }
        if self.scene.screen_is::<Preview>()
            || self.scene.screen_is::<screens::journey::JourneyScreen>()
        {
            let (vx, vy) = self.mouse_virtual();
            if self.preview_on_top(vx, vy) && self.preview.time_at(vx, vy).is_some() {
                self.preview
                    .seek_by(notches as f64 * 5000.0, self.audio.as_ref());
                return;
            }
        }
        let (vx, vy) = self.mouse_virtual();
        if let Some(h) = self.scene.screen_mut::<HudEdit>()
            && h.ed.wheel(vx, vy, notches, &mut self.cfg)
        {
            return;
        }
        if self.area_editable()
            && (self.cfg.wheel_resizes_playfield || self.scene.wheel_scales_area())
        {
            self.cfg.playfield_area = self.cfg.playfield_area.scaled(1.05f32.powi(notches));
            self.cfg.save();
            let text = tr!("playfield: {}", "プレイフィールド: {}", "поле: {}"; [self.cfg.playfield_area.describe()] []);
            self.toast(text);
            return;
        }
        if let Some(dd) = &mut self.settings_ui.dropdown {
            dd.wheel(notches);
            return;
        }
        let (vx, vy) = self.mouse_virtual();
        if self.scene.screen_is::<ResultsScreen>() {
            return;
        }
        if self.on_menu() {
            if let Some(p) = self.player.as_mut().filter(|p| p.over_list(vx)) {
                p.wheel(notches);
            } else if self.player.is_some() {
                self.music_seek_by(notches as f64 * MUSIC_SEEK_MS);
            } else if !self.main_menu.as_ref().is_some_and(menu::Menu::is_leaving) {
                self.menu_step(-notches.signum());
            }
            return;
        }
        if self.scene.is_select()
            && let Some(hit::Hit::PpSimField(field) | hit::Hit::PpSimStep(field, _)) =
                self.hit_at(vx, vy)
        {
            if let Some(sim) = &mut self.preview.sim {
                for _ in 0..notches.unsigned_abs() {
                    sim.step(field, notches.signum());
                }
            }
            return;
        }
        let on_board = self
            .board_rect
            .is_some_and(|[bx, by, bw, bh]| vx >= bx && vx <= bx + bw && vy >= by && vy <= by + bh);
        if self.scene.is_select() && on_board && self.select.picker.is_none() {
            self.board_scroll = (self.board_scroll as i64 - notches as i64)
                .clamp(0, self.board_max as i64) as usize;
            return;
        }
        if self.scene.select_screen() {
            if self.preview_on_top(vx, vy) && self.preview.time_at(vx, vy).is_some() {
                self.preview
                    .seek_by(notches as f64 * 5000.0, self.audio.as_ref());
            } else if self.select.picker.is_some() {
                let n = self.select.picker_len() as i32;
                self.select.picker = self
                    .select
                    .picker
                    .map(|c| (c as i32 - notches).clamp(0, n - 1) as usize);
            } else {
                self.select.scroll_by(-notches, &self.library);
            }
        } else if self.scene.previews_remote() {
            if self.preview_on_top(vx, vy) && self.preview.time_at(vx, vy).is_some() {
                self.preview
                    .seek_by(notches as f64 * 5000.0, self.audio.as_ref());
            } else {
                self.browse.scroll_by(notches);
            }
        } else if self.scene.settings() {
            if let Some(dd) = &mut self.settings_ui.dropdown {
                dd.wheel(notches);
            } else if let Some(p) = &mut self.settings_ui.choices {
                p.move_cursor(-notches);
            } else {
                self.settings_ui.scroll_by(-notches);
            }
        }
    }

    fn touch_drums(&self) -> bool {
        if self.scene.song_play().is_some() {
            self.game()
                .is_some_and(|game| game.paused().is_none() && !self.watching_play(game))
        } else if self.scene.holds_game() {
            self.game().is_some_and(|game| game.paused().is_none())
        } else {
            false
        }
    }

    fn touch(
        &mut self,
        id: u64,
        phase: TouchPhase,
        x: f64,
        y: f64,
        at: Instant,
        window: Option<&Window>,
    ) {
        self.idle.input(at);
        self.touch_used = true;
        if self.mobile_touch(id, phase, x, y, at, window) {
            return;
        }
        if phase == TouchPhase::Started
            && self.touch_drums()
            && mobile::on_pause_button(self.mouse_at(x, y), self.window_width())
        {
            let code = if self.calibration_run().is_some() {
                KeyCode::Enter
            } else {
                KeyCode::Escape
            };
            self.key(code, false, None, at, window);
            return;
        }
        if phase == TouchPhase::Started && self.touch_drums() {
            let (vx, vy) = self.mouse_at(x, y);
            if let Some(hit) = self.hit_at(vx, vy)
                && (hit == hit::Hit::SkipIntro
                    || (self.calibration_run() == Some(false) && matches!(hit, hit::Hit::Key(_))))
            {
                self.click(hit, window);
                return;
            }
            let col = (x / self.window_w.max(1.0) as f64 * 4.0)
                .floor()
                .clamp(0.0, 3.0) as usize;
            self.touch_flash[col] = Some(at);
            let code = self.cfg.keys[self.cfg.touch_layout.keys()[col]];
            self.touch_drum_key = true;
            self.key(code, false, None, at, window);
            self.touch_drum_key = false;
            return;
        }
        match phase {
            TouchPhase::Started if self.touch_mouse.is_none() => {
                self.touch_mouse = Some(id);
                self.mouse_moved(x, y);
                #[cfg(target_os = "android")]
                self.keyboard_tap();
                self.mouse_button(true, window);
            }
            TouchPhase::Moved if self.touch_mouse == Some(id) => {
                self.mouse_moved(x, y);
            }
            TouchPhase::Ended | TouchPhase::Cancelled if self.touch_mouse == Some(id) => {
                self.mouse_moved(x, y);
                self.mouse_button(false, window);
                self.touch_mouse = None;
            }
            _ => {}
        }
    }

    fn mouse_at(&self, x: f64, y: f64) -> (f32, f32) {
        let k = render::VIRTUAL_HEIGHT / self.window_h.max(1.0);
        (x as f32 * k, y as f32 * k)
    }

    fn window_width(&self) -> f32 {
        render::VIRTUAL_HEIGHT * self.window_w / self.window_h.max(1.0)
    }

    fn draw_touch_zones(&self, c: &mut Canvas, now: Instant) {
        mobile::draw_pause_button(c, self.calibration_run().is_some());
        let col_w = c.width / 4.0;
        let h = render::VIRTUAL_HEIGHT;
        for (col, key) in self.cfg.touch_layout.keys().into_iter().enumerate() {
            let colours = crate::game::note_colours();
            let color = if key == 0 || key == 3 {
                colours.kat()
            } else {
                colours.don()
            };
            let x = col as f32 * col_w;
            let flash = self.touch_flash[col]
                .map(|t| 1.0 - (now.saturating_duration_since(t).as_secs_f32() / 0.15).min(1.0))
                .unwrap_or(0.0);
            if flash > 0.0 {
                c.rect(x, 0.0, col_w, h, rgba(color, 0.10 * flash));
            }
            c.rect(
                x + 2.0,
                h - 6.0,
                col_w - 4.0,
                6.0,
                rgba(color, 0.35 + 0.5 * flash),
            );
        }
    }

    fn mouse_moved(&mut self, x: f64, y: f64) -> CursorIcon {
        let now = Instant::now();
        let mut moved = (x, y) != self.mouse;
        if moved && self.cursor_hidden(now) && self.idle.amount() < 1.0 {
            let (fx, fy) = self.mouse_moved_from;
            moved = (x - fx).hypot(y - fy) >= pointer_wake_px(self.window_px().1);
        }
        if moved {
            self.mouse_moved_at = now;
            self.mouse_moved_from = (x, y);
            self.idle.input(now);
        }
        self.mouse = (x, y);
        if self.text_input_drag() {
            return CursorIcon::Text;
        }
        let (vx, vy) = self.mouse_virtual();
        if self.hit_at(vx, vy).is_none()
            && self
                .input_regions
                .iter()
                .any(|r| Some(r.field) == self.input_focus && r.contains(vx, vy))
        {
            self.hover = None;
            return CursorIcon::Text;
        }
        let width = render::VIRTUAL_HEIGHT * self.window_w / self.window_h.max(1.0);
        self.volume.point(vx, vy, width, Instant::now());
        if moved
            && self.on_menu()
            && self.player.is_none()
            && let Some(hit::Hit::MenuItem(i)) = self.hit_at(vx, vy)
            && let Some(m) = self
                .main_menu
                .as_mut()
                .filter(|m| !m.is_leaving() && !m.is_selected(i))
        {
            m.pick(i);
        }
        if let Some(last) = self.replay_scrub {
            if last.elapsed() >= Duration::from_millis(33) && self.replay_seek_to_pointer(true) {
                self.replay_scrub = Some(Instant::now());
            }
            return CursorIcon::Pointer;
        }
        if let Some([bx, by, bw, bh]) = self.replay_bar {
            let (vx, vy) = self.mouse_virtual();
            if vx >= bx - 6.0 && vx <= bx + bw + 6.0 && vy >= by && vy <= by + bh {
                self.hover = None;
                return CursorIcon::Pointer;
            }
        }
        if let Some((px, py, _)) = self.right_press {
            let (vx, vy) = self.mouse_virtual();
            if !self.right_scroll && ((vx - px).abs() > DRAG_START || (vy - py).abs() > DRAG_START)
            {
                self.right_scroll = true;
            }
        }
        let (_, drag_y) = self.mouse_select();
        if let Some(d) = &mut self.list_drag {
            let dy = drag_y - d.from_y;
            d.moved |= dy.abs() > DRAG_START;
            if d.moved && self.scene.is_select() {
                self.select.drag_to(dy, Instant::now());
                return CursorIcon::NsResize;
            }
        }
        if let Some(i) = self.settings_level {
            self.set_level(i);
            return CursorIcon::EwResize;
        }
        if self.scrollbar_drag {
            if self.scene.is_select() {
                let (_, vy) = self.mouse_select();
                self.select.scroll_to(vy, &self.library);
                return CursorIcon::NsResize;
            }
            self.scrollbar_drag = false;
        }
        if self.right_scroll {
            if self.scene.is_select() {
                let (_, vy) = self.mouse_select();
                self.select.scroll_to(vy, &self.library);
                return CursorIcon::NsResize;
            }
            self.right_scroll = false;
        }
        if let Some((_, from, start)) = self.split_drag {
            if !self.scene.is_select() {
                self.split_drag = None;
            } else {
                let (vx, _) = self.mouse_virtual();
                let width = render::VIRTUAL_HEIGHT * self.window_w / self.window_h.max(1.0);
                if (vx - from).abs() > 3.0 {
                    self.split_click = None;
                }
                let own = width / self.select_scale.max(1e-3) - 2.0 * self.select_left;
                if let Some((min, max)) = self.select.share_range_here(own) {
                    let moved = (vx - from) / self.select_scale.max(1e-3) / own.max(1.0);
                    self.cfg.song_list_share = (start + moved).clamp(min, max);
                }
                return CursorIcon::EwResize;
            }
        }
        let (sw, sh) = (self.window_w.max(1.0) as f64, self.window_h.max(1.0) as f64);
        let (vx, vy) = self.mouse_virtual();
        if self.scene.screen_is::<MapEditor>() && !self.social.open {
            let keys = self.editor_keys();
            if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
                view.mouse_move(vx, vy, keys);
                return view.cursor();
            }
            return CursorIcon::Default;
        }
        if let Some(h) = self.scene.screen_mut::<EditorHome>()
            && h.home.dragging()
        {
            h.home.mouse_move(vx);
            return CursorIcon::Grabbing;
        }
        if let Some(cursor) = self
            .with_screen(|s, state| s.pointer_moved(state, x, y))
            .flatten()
        {
            return cursor;
        }
        if let Some(dd) = &mut self.settings_ui.dropdown {
            if dd.drag_bar(vy) {
                return CursorIcon::Default;
            }
            if dd.button_at(vx, vy).is_some() {
                return CursorIcon::Pointer;
            }
            if let Some(i) = dd.row_at(vx, vy).filter(|_| dd.editing.is_none()) {
                dd.cursor = i;
                return CursorIcon::Pointer;
            }
            return CursorIcon::Default;
        }
        if self.grip.is_none()
            && self
                .readout_rect
                .is_some_and(|r| vx >= r[0] && vx <= r[0] + r[2] && vy >= r[1] && vy <= r[1] + r[3])
        {
            self.hover = None;
            return CursorIcon::Pointer;
        }
        if let Some(ed) = self
            .scene
            .screen_mut::<HudEdit>()
            .map(|h| &mut h.ed)
            .filter(|ed| ed.dragging())
        {
            ed.drag_to(vx, vy, self.modifiers_shift, &mut self.cfg);
            return CursorIcon::Move;
        }
        if let Some((grip, (px, py), from)) = self.grip {
            let raw = layout::drag(from, grip, ((x - px) / sw) as f32, ((y - py) / sh) as f32);
            let (area, guides) = if self.modifiers_shift {
                (raw, Vec::new())
            } else {
                layout::snap(raw, grip, (12.0 / sw) as f32, (12.0 / sh) as f32)
            };
            self.cfg.playfield_area = area;
            self.guides = guides;
            return grip.cursor();
        }
        if self.scrubbing.is_none()
            && let Some(hit) = self
                .hit_at(vx, vy)
                .filter(|h| !matches!(h, hit::Hit::Preview))
        {
            if let (hit::Hit::PauseItem(i), true, Some(game)) =
                (hit, self.scene.is_play(), self.play.as_deref_mut())
            {
                game.set_pause_cursor(i);
            }
            self.hover = None;
            return match hit {
                hit::Hit::SplitList => CursorIcon::EwResize,
                _ if self.is_text_field(hit) => CursorIcon::Text,
                _ => CursorIcon::Pointer,
            };
        }
        if let Some(drag) = self.player.as_ref().and_then(|p| p.drag) {
            match drag {
                player::Drag::Volume => self.music_volume_to_pointer(),
                player::Drag::Timeline
                    if self
                        .music_seeked
                        .is_none_or(|t| t.elapsed() >= Duration::from_millis(33)) =>
                {
                    self.music_seeked = Some(Instant::now());
                    self.music_seek_to_pointer();
                }
                player::Drag::Timeline => {}
            }
            return CursorIcon::Pointer;
        }
        if !self.on_menu()
            && (self.in_song_select() || self.scene.screen_is::<screens::journey::JourneyScreen>())
        {
            if let Some((last, at)) = self.scrubbing {
                if last.elapsed() >= Duration::from_millis(33) {
                    let t = self.preview.time_at(vx, vy).filter(|&t| t != at);
                    if let Some(t) = t {
                        self.preview.seek(t, self.audio.as_ref());
                    }
                    self.scrubbing = Some((Instant::now(), t.unwrap_or(at)));
                }
                return CursorIcon::Pointer;
            }
            let on_box = self.scene.is_select() && self.preview.box_at(vx, vy);
            if self.preview_on_top(vx, vy)
                && (self.preview.time_at(vx, vy).is_some()
                    || self.preview.play_button_at(vx, vy)
                    || self.preview.end_button_at(vx, vy)
                    || on_box)
            {
                self.hover = None;
                return CursorIcon::Pointer;
            }
        }
        if !self.area_editable() {
            self.hover = None;
            let (vx, vy) = self.mouse_virtual();
            if let Some(dd) = &mut self.settings_ui.dropdown {
                if dd.drag_bar(vy) {
                    return CursorIcon::Default;
                }
                if let Some(i) = dd.row_at(vx, vy) {
                    dd.cursor = i;
                    return CursorIcon::Pointer;
                }
            }
            return CursorIcon::Default;
        }
        self.hover = if self.cursor_hidden(now) {
            None
        } else {
            layout::hit(self.cfg.playfield_area, x, y, sw, sh)
        };
        self.hover
            .map(|g| g.cursor())
            .unwrap_or(CursorIcon::Default)
    }

    fn mouse_left(&mut self) {
        self.hover = None;
    }

    fn middle_button(&mut self, pressed: bool) {
        if self.pointer_dialog_open() {
            return;
        }
        if self.scene.screen_is::<MapEditor>() && !self.social.open {
            let (vx, vy) = self.mouse_virtual();
            if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
                view.middle(pressed, vx, vy);
            }
        }
    }

    fn right_button(&mut self, pressed: bool) {
        if self.pointer_dialog_open() {
            self.right_press = None;
            return;
        }
        if self.scene.is_select() && self.select.clears_open {
            return;
        }
        if pressed {
            if self.idle.input(Instant::now()) {
                self.idle.swallow_right = true;
                return;
            }
        } else if std::mem::take(&mut self.idle.swallow_right) {
            return;
        }
        if self.scene.screen_is::<MapEditor>() && !self.social.open {
            if pressed {
                let (vx, vy) = self.mouse_virtual();
                if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
                    view.right_click(vx, vy);
                }
            }
            return;
        }
        if self.mod_select.is_some() {
            if pressed && self.customization_tab().is_none() {
                let (vx, vy) = self.mouse_virtual();
                match self.hit_at(vx, vy) {
                    Some(hit::Hit::ModToggle(i)) => {
                        self.mod_select = Some(i);
                        self.toggle_favourite(mods::ALL[i]);
                    }
                    Some(hit::Hit::ModPreset(k))
                        if self.preset_naming.is_none() && self.preset_deleting.is_none() =>
                    {
                        self.preset_deleting = Some(k);
                    }
                    _ => {}
                }
            }
            return;
        }
        if self.on_menu() {
            return;
        }
        if pressed
            && self.mp.as_ref().is_some_and(|s| s.mapguessr)
            && self.scene.screen_is::<Lobby>()
            && !self.social.open
            && let (vx, vy) = self.mouse_virtual()
            && self.hit_at(vx, vy) == Some(hit::Hit::Key(KeyCode::BracketRight))
        {
            self.guessr_key(KeyCode::BracketLeft);
            return;
        }
        let free = !self.startup_blocking()
            && self.select.picker.is_none()
            && self.settings_ui.dropdown.is_none();
        let (vx, vy) = self.mouse_virtual();
        if pressed {
            self.select.menu = None;
            self.right_scroll = false;
            let over_lobby = self
                .scene
                .screen_as::<Preview>()
                .is_some_and(screens::screen::Screen::over_lobby);
            if free
                && !self.social.open
                && !self.on_menu()
                && self.in_song_select()
                && !self.picking_lobby_map
                && !over_lobby
                && self.preview_on_top(vx, vy)
                && let Some(t) = self.preview.time_at(vx, vy)
                && let Some(e) = self.preview_target().and_then(|i| self.library.get(i))
            {
                self.preview.set_end_marker(e, t);
                return;
            }
            self.right_press =
                (free && self.scene.is_select()).then(|| (vx, vy, self.hit_at(vx, vy)));
            return;
        }
        let press = self.right_press.take();
        if std::mem::take(&mut self.right_scroll) || !self.scene.is_select() {
            return;
        }
        match press {
            Some((x, y, Some(hit::Hit::SongRow(row)))) => {
                let skin = self.menu_has_skin(row);
                let previous = self.menu_previous(row);
                self.select.menu = Some(ui::SongMenu {
                    cursor: None,
                    previous,
                    row,
                    header: false,
                    skin,
                    x,
                    y,
                })
            }
            Some((x, y, Some(hit::Hit::SongHeader(row)))) => {
                let skin = self.menu_has_skin(row);
                let previous = self.menu_previous(row);
                self.select.menu = Some(ui::SongMenu {
                    cursor: None,
                    previous,
                    row,
                    header: true,
                    skin,
                    x,
                    y,
                })
            }
            Some((_, y, Some(hit::Hit::SongScrollbar))) => {
                let y = y / self.select_scale.max(1e-3);
                self.select.scroll_to(y, &self.library);
            }
            Some((_, _, Some(hit::Hit::TextField))) if !self.social.open => {
                self.select.filter.clear();
                self.select.refilter(&self.library);
            }
            _ => {}
        }
    }

    fn menu_previous(&self, row: usize) -> Option<u32> {
        let e = self.select.row_map(row).and_then(|i| self.library.get(i))?;
        let folder = e.path.parent().filter(|_| e.is_own())?;
        custom::store::previous_version(&self.custom_dir, folder)
            .map(|(_, m)| m.version.unwrap_or(0))
    }

    fn menu_has_skin(&self, row: usize) -> bool {
        self.cfg.map_skins
            && self
                .select
                .row_map(row)
                .and_then(|i| self.library.get(i))
                .and_then(|e| e.path.parent())
                .is_some_and(skin::map_has_images)
    }

    fn mouse_button(&mut self, pressed: bool, window: Option<&Window>) {
        if self.text_input_mouse(pressed) {
            return;
        }
        if pressed {
            if self.idle.input(Instant::now()) {
                self.idle.swallow_left = true;
                return;
            }
        } else if std::mem::take(&mut self.idle.swallow_left) {
            return;
        }
        if !pressed
            && self
                .settings_ui
                .dropdown
                .as_mut()
                .is_some_and(Dropdown::release_bar)
        {
            return;
        }
        if !pressed
            && let Some(h) = self.scene.screen_mut::<EditorHome>()
            && h.home.dragging()
        {
            let vx = self.mouse_virtual().0;
            if let Some(h) = self.scene.screen_mut::<EditorHome>() {
                h.home.release(vx, self.audio.as_ref());
            }
            return;
        }
        if self.layers_button(pressed, window) {
            return;
        }
        if self.scene.screen_is::<MapEditor>() && !self.social.open && !self.startup_blocking() {
            let (vx, vy) = self.mouse_virtual();
            if let Some(hit @ (hit::Hit::SocialToggle | hit::Hit::SocialNote(_))) =
                self.hit_at(vx, vy)
            {
                if pressed {
                    self.click(hit, window);
                }
                return;
            }
            let keys = self.editor_keys();
            if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
                if pressed {
                    view.mouse_down(vx, vy, keys, self.audio.as_ref());
                } else {
                    view.mouse_up(vx, vy, keys);
                }
            }
            return;
        }
        if pressed
            && self.replay_bar.is_some()
            && let (vx, vy) = self.mouse_virtual()
            && let Some(hit @ hit::Hit::Key(_)) = self.hit_at(vx, vy)
        {
            self.click(hit, window);
            return;
        }
        if pressed && self.settings_ui.dropdown.is_none() && self.replay_seek_to_pointer(false) {
            self.replay_scrub = Some(Instant::now());
            return;
        }
        if !pressed && self.replay_scrub.take().is_some() {
            self.replay_seek_to_pointer(true);
            return;
        }
        if self.with_screen(|s, state| s.mouse_button(state, pressed)) == Some(true) {
            return;
        }
        if self.on_menu() {
            let (vx, vy) = self.mouse_virtual();
            if let Some(hit) = self.hit_at(vx, vy).filter(|_| pressed) {
                self.click(hit, window);
            }
            if let Some(p) = self.player.as_mut().filter(|_| !pressed)
                && p.drag.take() == Some(player::Drag::Volume)
            {
                self.cfg.save();
            }
            return;
        }
        if self.in_song_select() || self.scene.screen_is::<screens::journey::JourneyScreen>() {
            let (vx, vy) = self.mouse_virtual();
            if pressed {
                if !self.preview_on_top(vx, vy) {
                } else if self.preview.play_button_at(vx, vy) {
                    let lobby = self
                        .scene
                        .screen_as::<Preview>()
                        .is_some_and(screens::screen::Screen::over_lobby);
                    self.preview_button(lobby);
                    return;
                } else if self.preview.end_button_at(vx, vy) {
                    let over_lobby = self
                        .scene
                        .screen_as::<Preview>()
                        .is_some_and(screens::screen::Screen::over_lobby);
                    if !over_lobby
                        && !self.picking_lobby_map
                        && let Some(e) = self.preview_target().and_then(|i| self.library.get(i))
                    {
                        if self.preview.end_marker(e).is_some() {
                            self.preview.clear_end_marker();
                        } else {
                            self.preview.set_end_marker_at_playhead(e);
                        }
                    }
                    return;
                } else if self.scene.is_select() && self.preview.box_at(vx, vy) {
                    self.open_preview();
                    return;
                } else if let Some(t) = self.preview.time_at(vx, vy) {
                    self.preview.seek(t, self.audio.as_ref());
                    self.scrubbing = Some((Instant::now(), t));
                    return;
                }
            } else if let Some((_, at)) = self.scrubbing.take() {
                if let Some(t) = self.preview.time_at(vx, vy).filter(|&t| t != at) {
                    self.preview.seek(t, self.audio.as_ref());
                }
                return;
            }
        }
        if pressed && self.settings_ui.dropdown.is_none() {
            let (vx, vy) = self.mouse_virtual();
            if self
                .readout_rect
                .is_some_and(|r| vx >= r[0] && vx <= r[0] + r[2] && vy >= r[1] && vy <= r[1] + r[3])
            {
                if (self.scene.is_play() || self.calibration_run() == Some(true))
                    && let Some(game) = self.play.as_deref_mut()
                {
                    game.pause(sound(&self.audio));
                }
                self.open_dropdown();
                return;
            }
        }
        if pressed && self.settings_ui.dropdown.is_some() {
            let (vx, vy) = self.mouse_virtual();
            if let Some(dd) = self
                .settings_ui
                .dropdown
                .as_mut()
                .filter(|d| d.editing.is_none() && d.on_bar(vx, vy))
            {
                dd.grab_bar(vy);
                return;
            }
            let dd = self.settings_ui.dropdown.as_ref().unwrap();
            if let Some(action) = dd.button_at(vx, vy) {
                self.preset_action(action);
                return;
            }
            if dd.editing.is_some() {
                let outside = !dd.contains(vx, vy);
                if let Some(dd) = &mut self.settings_ui.dropdown {
                    dd.editing = None;
                }
                if outside {
                    self.settings_ui.dropdown = None;
                }
                return;
            }
            let hit = dd.row_at(vx, vy);
            let inside = dd.contains(vx, vy);
            let pick = hit.and_then(|i| self.preset_list().get(i).copied());
            if hit.is_some() || !inside {
                self.settings_ui.dropdown = None;
            }
            if let Some(p) = pick {
                self.apply_preset(p);
            }
            return;
        }
        if !pressed {
            self.scrollbar_drag = false;
            if self.settings_level.take().is_some() {
                self.cfg.save();
                return;
            }
            if self.split_drag.take().is_some() {
                self.cfg.save();
                return;
            }
            if let Some(d) = self.list_drag.take() {
                if d.moved {
                    self.select.drag_end(&self.library, Instant::now());
                } else {
                    self.click(d.hit, window);
                }
                return;
            }
        }
        if pressed {
            let (vx, vy) = self.mouse_virtual();
            let hit = self.hit_at(vx, vy);
            if self.scene.is_select() {
                self.select.searching = hit == Some(hit::Hit::TextField);
            }
            if self.select.picker.is_some()
                && self.scene.is_select()
                && !matches!(hit, Some(hit::Hit::PickRow(_) | hit::Hit::PickRowMore(_)))
            {
                self.select.picker = None;
                return;
            }
            if self.select.menu.is_some()
                && self.scene.is_select()
                && !matches!(hit, Some(hit::Hit::SongMenu(_)))
            {
                self.select.menu = None;
                return;
            }
            if self.select.lens_ui.is_some()
                && self.scene.is_select()
                && !matches!(
                    hit,
                    Some(
                        hit::Hit::Lens(_)
                            | hit::Hit::SortList
                            | hit::Hit::SongSource(_)
                            | hit::Hit::LensToken(_)
                    )
                )
            {
                self.select.lens_ui = None;
                return;
            }
            if let (true, Some(h @ hit::Hit::SplitList)) = (self.scene.is_select(), hit) {
                let now = Instant::now();
                if self.split_click.take().is_some_and(|(last, at)| {
                    last == h && now.duration_since(at) < Duration::from_millis(400)
                }) {
                    self.reset_song_layout();
                    return;
                }
                self.split_click = Some((h, now));
                self.split_drag = Some((h, vx, self.cfg.song_list_share));
                return;
            }
            if let (true, Some(hit::Hit::SongScrollbar)) = (self.scene.is_select(), hit) {
                self.scrollbar_drag = true;
                self.select.scroll_to(self.mouse_select().1, &self.library);
                return;
            }
            if let (true, Some(h @ (hit::Hit::SongRow(_) | hit::Hit::SongHeader(_)))) =
                (self.scene.is_select(), hit)
            {
                self.list_drag = Some(ListDrag {
                    from_y: self.mouse_select().1,
                    hit: h,
                    moved: false,
                });
                return;
            }
            if self.settings_ui.choices.is_some()
                && !matches!(hit, Some(hit::Hit::ChoiceRow(_) | hit::Hit::ChoiceSearch))
            {
                self.settings_ui.choices = None;
                return;
            }
            if self.settings_ui.editing.take().is_some() {
                return;
            }
            if let Some(ed) = self
                .scene
                .screen_mut::<HudEdit>()
                .map(|h| &mut h.ed)
                .filter(|ed| ed.naming())
            {
                ed.finish_naming(&mut self.cfg);
            }
            if let Some(hit) = hit {
                self.click(hit, window);
                return;
            }
            let (vx, vy) = self.mouse_virtual();
            if let Some(h) = self.scene.screen_mut::<HudEdit>()
                && h.ed.press(vx, vy, &self.cfg)
            {
                return;
            }
            if self.area_editable() {
                let (sw, sh) = (self.window_w as f64, self.window_h as f64);
                if let Some(g) =
                    layout::hit(self.cfg.playfield_area, self.mouse.0, self.mouse.1, sw, sh)
                {
                    self.grip = Some((g, self.mouse, self.cfg.playfield_area));
                }
            }
        } else if self
            .scene
            .screen_mut::<HudEdit>()
            .is_some_and(|h| h.ed.release(&self.cfg))
        {
        } else if self.grip.take().is_some() {
            self.guides.clear();
            self.cfg.save();
        }
    }

    fn simulate_drag(&mut self, corner: bool, dx: f64, dy: f64, hold: bool) {
        let a = self.cfg.playfield_area;
        let (sw, sh) = (self.window_w as f64, self.window_h as f64);
        let (fx, fy) = if corner {
            (a.x + a.w, a.y + a.h)
        } else {
            (a.x + a.w / 2.0, a.y + a.h / 2.0)
        };
        let start = (
            fx as f64 * sw - if corner { 2.0 } else { 0.0 },
            fy as f64 * sh - if corner { 2.0 } else { 0.0 },
        );
        self.mouse_moved(start.0, start.1);
        self.mouse_button(true, None);
        self.mouse_moved(start.0 + dx, start.1 + dy);
        if !hold {
            self.mouse_button(false, None);
        }
    }

    fn step_present(&self, dir: i32) -> PresentChoice {
        let modes = &self.present_modes;
        let at = modes
            .iter()
            .position(|&p| p == self.cfg.present.within(modes))
            .unwrap_or(0) as i32;
        modes
            .get((at + dir).rem_euclid(modes.len().max(1) as i32) as usize)
            .copied()
            .unwrap_or(PresentChoice::Fifo)
    }

    fn restart_for_renderer(&mut self) {
        #[cfg(not(target_os = "android"))]
        self.begin_restart(true, false, RestartReason::Renderer, Instant::now());
        #[cfg(target_os = "android")]
        {
            self.cfg.save();
            config::flush_saves();
            self.toast(
                tr!(
                    "restart taiko.rs to switch the renderer",
                    "レンダラーの切り替えはtaiko.rsの再起動後",
                    "рендер сменится после перезапуска taiko.rs"
                )
                .into(),
            );
        }
    }

    fn note_scene_for_crashes(&self) {
        let screen = if self.scene.select_screen() {
            if self.on_menu() {
                "main menu"
            } else {
                "song select"
            }
        } else if self.scene.song_play().is_some() {
            if self.game().is_some_and(|game| game.replay().is_some()) {
                "watching a replay"
            } else {
                "playing"
            }
        } else {
            self.scene.activity()
        };
        let map = self
            .offset_entry()
            .and_then(|i| self.library.get(i))
            .map(|e| {
                format!(
                    ", map {} [{}] by {}",
                    e.meta.title, e.meta.version, e.meta.creator
                )
            })
            .unwrap_or_default();
        let mods = self.cfg.mods.label();
        let mods = if mods.is_empty() {
            String::new()
        } else {
            format!(", mods {mods}")
        };
        if let Ok(mut s) = CRASH_SCENE.lock() {
            *s = format!("screen: {screen}{map}{mods}");
        }
    }

    fn rebuild_library_indices(&mut self) {
        self.library_indices.rebuild(&self.library);
        self.journey.invalidate_library_index();
    }

    fn invalidate_library_indices(&mut self) {
        self.library_indices.invalidate();
        self.journey.invalidate_library_index();
    }

    fn ensure_library_indices(&mut self) {
        if !self.library_indices.is_current(&self.library) {
            self.rebuild_library_indices();
        }
    }

    fn poll_sorting(&mut self) {
        if let Some(db) = self.osudb_rx.poll() {
            if let Some(db) = db {
                self.apply_osu_db(db);
            }
            self.start_status_sweep();
        }
        let Some(info) = &self.mapinfo else { return };
        let finished = info.finished();
        let needs_info = self.select.sort.needs_info()
            || self.select.tabs.needs_info()
            || search::Query::parse(&self.select.filter).needs_info();
        if finished && !self.mapinfo_sorted {
            self.mapinfo_sorted = true;
            if needs_info {
                self.select.refilter(&self.library);
            }
        }
    }

    fn apply_osu_db(&mut self, db: osudb::OsuDb) {
        let key = |folder: &str, file: &str| (folder.to_lowercase(), file.to_lowercase());
        let mut index: std::collections::HashMap<(String, String), usize> =
            std::collections::HashMap::with_capacity(self.library.len());
        for (i, e) in self.library.iter().enumerate() {
            let Some(folder) = e
                .path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
            else {
                continue;
            };
            let Some(file) = e.path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            index.insert(key(folder, file), i);
        }
        for m in db.by_md5.values() {
            if let Some(&i) = index.get(&key(&m.folder, &m.file)) {
                let path = &self.library[i].path;
                self.db_status.insert(path.clone(), m.status);
                self.select.status.entry(path.clone()).or_insert(m.status);
                if m.last_played > 0 {
                    let t = self.select.played.entry(path.clone()).or_insert(0);
                    *t = (*t).max(m.last_played);
                }
            }
        }
        eprintln!("osu!.db: {} maps", db.by_md5.len());
        let collections_changed = self.show_collections(Some(&db));
        services::workers::run(move || drop((index, db)));
        if collections_changed
            || self.select.lists_by_status()
            || self.select.lists_by_played()
            || self.select.lens_ui.is_some()
        {
            self.select.refilter(&self.library);
        }
    }

    fn record_play(&mut self, entry: usize) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let path = self.library[entry].path.clone();
        if path.starts_with(config::journey_cache_dir()) {
            return;
        }
        if let Some(file) = config::data_dir().map(|d| d.join("plays.tsv")) {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(file)
            {
                let _ = writeln!(f, "{now}\t{}", path.display());
            }
        }
        store::with(|s| s.add_play(&path, now));
        self.select.played.insert(path, now);
    }

    fn open_mod_select(&mut self) {
        let first = self
            .cfg
            .mods
            .iter()
            .next()
            .and_then(|m| mods::ALL.iter().position(|&x| x == m))
            .unwrap_or(0);
        self.mod_select = Some(first);
    }

    fn shown_mods(&self) -> Mods {
        match &self.mp {
            Some(s) if self.host_picks_lobby_mods() => match s.map.as_ref() {
                Some(m) if !s.is_host() => Mods::from_list(&m.mods).playable(),
                Some(m) => self.cfg.mods.lobby(m.defense, m.host_mods),
                None => self.cfg.mods,
            },
            Some(s) if self.in_lobby() && !s.is_host() => {
                let lobby = s
                    .map
                    .as_ref()
                    .map(|m| Mods::from_list(&m.mods).shared())
                    .unwrap_or(Mods::NONE);
                lobby.plus(self.cfg.mods.free())
            }
            _ => self.cfg.mods,
        }
    }

    fn toggle_mod(&mut self, m: mods::Mod) {
        if m.shared() && self.in_lobby() && self.mp.as_ref().is_some_and(|s| !s.is_host()) {
            self.toast(format!(
                "the host picks the speed ({} is theirs to pick)",
                m.acronym()
            ));
            return;
        }
        if self.host_picks_lobby_mods()
            && let Some(s) = self.mp.as_ref()
        {
            if !s.is_host() {
                self.toast(self.host_picks_mods_text().into());
                return;
            }
            if self.lobby_defense().is_some() && !m.defense_ok() {
                self.toast(format!(
                    "{} {}",
                    m.acronym(),
                    tr!(
                        "doesn't work in Defense",
                        "はディフェンスでは使えない",
                        "не работает в Обороне"
                    )
                ));
                return;
            }
        }
        self.cfg.mods.toggle(m);
        self.mods_changed();
    }

    fn mods_changed(&mut self) {
        self.cfg.save();
        self.select.mods_label = self.cfg.mods.label();
        self.update_lobby_map();
        self.send_my_mods();
    }

    fn mod_select_key(&mut self, code: KeyCode) {
        let Some(cur) = self.mod_select else { return };
        match code {
            KeyCode::ArrowLeft => self.mod_select = Some(mods::step(cur, -1, 0)),
            KeyCode::ArrowRight => self.mod_select = Some(mods::step(cur, 1, 0)),
            KeyCode::ArrowUp => self.mod_select = Some(mods::step(cur, 0, -1)),
            KeyCode::ArrowDown => self.mod_select = Some(mods::step(cur, 0, 1)),
            KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter => {
                self.toggle_mod(mods::ALL[cur])
            }
            KeyCode::Backspace | KeyCode::Delete => {
                self.cfg.mods = Mods::NONE;
                self.mods_changed();
            }
            KeyCode::KeyR => {
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos() as u64);
                self.cfg.mods = Mods::shuffle(seed);
                self.mods_changed();
            }
            KeyCode::KeyF => self.toggle_favourite(mods::ALL[cur]),
            KeyCode::KeyS => self.start_preset_naming(),
            _ if preset_key(code).is_some() => self.apply_mod_preset(preset_key(code).unwrap_or(0)),
            KeyCode::KeyC | KeyCode::KeyM => match mods::customizable(self.cfg.mods).first() {
                Some(&m) => self.open_customization(m),
                None => self.toast(
                    "switch on Random, Multiverse, Shapeshift, Tact or OD Override to customize it"
                        .to_string(),
                ),
            },
            KeyCode::Escape | KeyCode::F1 | KeyCode::Tab => self.mod_select = None,
            _ => {}
        }
    }

    fn start_preset_naming(&mut self) {
        if self.cfg.mod_presets.len() >= mods::MAX_PRESETS {
            self.toast(format!(
                "{} presets at most: right-click one to remove it",
                mods::MAX_PRESETS
            ));
            return;
        }
        self.preset_naming = Some(mods::Preset::auto_name(self.cfg.mods, self.cfg.rate));
    }

    fn preset_naming_key(&mut self, code: KeyCode, text: Option<&str>) {
        let Some(name) = &mut self.preset_naming else {
            return;
        };
        match code {
            KeyCode::Escape | KeyCode::F1 => self.preset_naming = None,
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return;
                }
                self.preset_naming = None;
                if self.cfg.mod_presets.len() < mods::MAX_PRESETS {
                    self.cfg.mod_presets.push(mods::Preset {
                        name: name.clone(),
                        mods: self.cfg.mods,
                        rate: self.cfg.rate,
                    });
                    self.cfg.save();
                    self.toast(format!(
                        "preset {} saved: {name}",
                        self.cfg.mod_presets.len()
                    ));
                }
            }
            KeyCode::Backspace => {
                name.pop();
            }
            KeyCode::Delete => name.clear(),
            KeyCode::KeyA if self.modifiers_ctrl => name.clear(),
            _ => {
                if let Some(text) = text {
                    let room = 40usize.saturating_sub(name.chars().count());
                    name.extend(text.chars().filter(|c| !c.is_control()).take(room));
                }
            }
        }
    }

    fn apply_mod_preset(&mut self, k: usize) {
        let Some(p) = self.cfg.mod_presets.get(k).cloned() else {
            return;
        };
        let guest = self.in_lobby() && self.mp.as_ref().is_some_and(|s| !s.is_host());
        if guest && self.host_picks_lobby_mods() {
            self.toast(self.host_picks_mods_text().into());
            return;
        }
        if guest {
            self.cfg.mods = self.cfg.mods.shared().plus(p.mods.free());
        } else {
            self.cfg.mods = p.mods;
            self.cfg.rate = p.rate.clamp(RATE_RANGE.0, RATE_RANGE.1);
        }
        self.mods_changed();
        self.toast(format!("preset {}: {}", k + 1, p.name));
    }

    fn preset_deleting_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::KeyY | KeyCode::Delete => {
                if let Some(k) = self.preset_deleting.take() {
                    self.remove_mod_preset(k);
                }
            }
            KeyCode::Escape | KeyCode::F1 | KeyCode::KeyN | KeyCode::Backspace => {
                self.preset_deleting = None;
            }
            _ => {}
        }
    }

    fn remove_mod_preset(&mut self, k: usize) {
        if k < self.cfg.mod_presets.len() {
            let p = self.cfg.mod_presets.remove(k);
            self.cfg.save();
            self.toast(format!("preset removed: {}", p.name));
        }
    }

    fn toggle_favourite(&mut self, m: mods::Mod) {
        self.cfg.favourite_mods = self.cfg.favourite_mods.flip(m);
        self.cfg.save();
    }

    fn open_customization(&mut self, m: mods::Mod) {
        if m == mods::Mod::Random
            && self.in_lobby()
            && self.mp.as_ref().is_some_and(|s| !s.is_host())
        {
            self.toast("The host picks the Random seed for this lobby".into());
            return;
        }
        self.random_setup = (m == mods::Mod::Random).then(|| self.cfg.random_seed.to_string());
        self.universe_setup = (m == mods::Mod::Multiverse)
            .then(|| mod_setup::multiverse::Setup::new(game::FIRST_FOCUS, 0));
        self.shapeshift_setup =
            (m == mods::Mod::Shapeshift).then(mod_setup::shapeshift::Setup::default);
        self.tact_setup =
            (m == mods::Mod::Tact).then(|| mod_setup::tact::Setup::new(self.cfg.tact));
        self.od_setup = (m == mods::Mod::OdOverride).then_some(mod_setup::od_override::Setup);
    }

    fn customization_tab(&self) -> Option<mods::Mod> {
        if self.random_setup.is_some() {
            Some(mods::Mod::Random)
        } else if self.universe_setup.is_some() {
            Some(mods::Mod::Multiverse)
        } else if self.shapeshift_setup.is_some() {
            Some(mods::Mod::Shapeshift)
        } else if self.tact_setup.is_some() {
            Some(mods::Mod::Tact)
        } else {
            self.od_setup.is_some().then_some(mods::Mod::OdOverride)
        }
    }

    fn customization_key(&mut self, code: KeyCode, text: Option<&str>, repeat: bool) {
        let typing = self.random_setup.is_some()
            || self
                .universe_setup
                .as_ref()
                .is_some_and(|s| s.typing.is_some());
        let tabs = mods::customizable(self.cfg.mods);
        if code == KeyCode::Tab && !typing && tabs.len() > 1 {
            let at = tabs
                .iter()
                .position(|&m| Some(m) == self.customization_tab())
                .unwrap_or(0);
            self.open_customization(tabs[(at + 1) % tabs.len()]);
            return;
        }
        let arrows = matches!(
            code,
            KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight
        );
        if repeat && !typing && !arrows {
            return;
        }
        if let Some(input) = &mut self.random_setup {
            match code {
                KeyCode::Escape | KeyCode::F1 | KeyCode::Tab => self.random_setup = None,
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    if let Ok(seed) = input.parse::<u64>() {
                        self.cfg.random_seed = seed;
                        self.cfg.save();
                        self.random_setup = None;
                        self.update_lobby_map();
                    } else {
                        self.toast("Enter a seed from 0 to 18446744073709551615".into());
                    }
                }
                KeyCode::KeyR => *input = fresh_seed().to_string(),
                KeyCode::Backspace => {
                    input.pop();
                }
                KeyCode::Delete => input.clear(),
                KeyCode::KeyA if self.modifiers_ctrl => input.clear(),
                _ => {
                    if let Some(text) = text {
                        input.extend(
                            text.chars()
                                .filter(char::is_ascii_digit)
                                .take(20usize.saturating_sub(input.len())),
                        );
                    }
                }
            }
        } else if let Some(setup) = &mut self.universe_setup {
            let count = multiverse::clamp_count(self.cfg.multiverse_count);
            let action = setup.key(
                code,
                text,
                self.modifiers_shift,
                &mut self.cfg.universes,
                &mut self.cfg.multiverse_count,
                &mut self.cfg.universe_presets,
                multiverse::first_focus(count),
            );
            self.universe_action(action);
        } else if let Some(setup) = &mut self.shapeshift_setup {
            if matches!(
                code,
                KeyCode::Escape | KeyCode::F1 | KeyCode::Backspace | KeyCode::Tab
            ) {
                self.shapeshift_setup = None;
            } else if setup.key(code, self.modifiers_shift, &mut self.cfg.shapeshift) {
                self.shapeshift_changed();
            }
        } else if let Some(setup) = &mut self.tact_setup {
            if matches!(
                code,
                KeyCode::Escape | KeyCode::F1 | KeyCode::Backspace | KeyCode::Tab
            ) {
                self.tact_setup = None;
            } else if let Some(step) = setup.key(code) {
                self.tact_changed(step);
            }
        } else if let Some(setup) = &self.od_setup {
            if matches!(
                code,
                KeyCode::Escape | KeyCode::F1 | KeyCode::Backspace | KeyCode::Tab
            ) {
                self.od_setup = None;
            } else if let Some(od) = setup.key(code, self.modifiers_shift, self.cfg.od_override) {
                self.cfg.od_override = od;
                od_override::set(od);
                self.cfg.save();
            }
        }
    }

    fn tact_changed(&mut self, step: usize) {
        self.cfg.tact = step.min(tact::STEPS.len() - 1);
        tact::set(self.cfg.tact);
        self.cfg.save();
    }

    fn shapeshift_changed(&mut self) {
        shapeshift::set(self.cfg.shapeshift);
        self.cfg.save();
        self.update_lobby_map();
    }

    fn universe_action(&mut self, action: multiverse::Action) {
        match action {
            multiverse::Action::Changed => {
                multiverse::set(self.cfg.universes);
                multiverse::set_count(self.cfg.multiverse_count);
                self.cfg.save();
                self.update_lobby_map();
            }
            multiverse::Action::Close => self.universe_setup = None,
            multiverse::Action::None => {}
        }
    }

    fn takes_text(&self) -> bool {
        self.social_keys()
            || (self.in_settings()
                && self
                    .settings_ui
                    .choices
                    .as_ref()
                    .is_some_and(Choices::searchable))
            || self.scene.typing()
            || self.settings_ui.editing.is_some()
            || self.player.as_ref().is_some_and(|p| p.searching)
            || self.random_setup.is_some()
            || self.preset_naming.is_some()
            || self.select.naming.is_some()
            || self.scene.typing()
            || self
                .universe_setup
                .as_ref()
                .is_some_and(|u| u.typing.is_some())
            || (self.mod_select.is_none()
                && !self.on_menu()
                && (self.scene.is_select() || self.scene.tab().is_some()))
            || (self.in_settings()
                && self.settings_ui.binding.is_none()
                && self.settings_ui.choices.is_none()
                && self.settings_ui.dropdown.is_none())
    }

    #[cfg(target_os = "android")]
    fn typing_on_its_own(&self) -> bool {
        (self.settings_ui.editing.is_some() && self.in_settings())
            || self
                .settings_ui
                .dropdown
                .as_ref()
                .is_some_and(|d| d.editing.is_some())
            || self.random_setup.is_some()
            || self.preset_naming.is_some()
            || self.select.naming.is_some()
            || self.scene.typing()
            || self
                .universe_setup
                .as_ref()
                .is_some_and(|u| u.typing.is_some())
    }

    fn is_text_field(&self, hit: hit::Hit) -> bool {
        use hit::Hit;
        match hit {
            Hit::TextField
            | Hit::SettingsSearch
            | Hit::ChoiceSearch
            | Hit::LobbyChat
            | Hit::PlayerSearch => true,
            Hit::SettingRow(i) => self.settings_ui.editing.as_ref().is_some_and(|edit| {
                settings::ITEMS
                    .get(i)
                    .is_some_and(|(_, item)| *item == edit.item)
            }),
            Hit::MpRow(i) => {
                self.scene.screen_is::<MpMenu>()
                    && self.mp_menu.rows().get(i).is_some_and(|r| !r.is_action())
            }
            Hit::SocialRow(i) => matches!(
                self.social.rows(self.mp.is_some()).get(i),
                Some(social::Row::AddFriend | social::Row::Search | social::Row::AdminInput)
            ),
            _ => false,
        }
    }

    #[cfg(target_os = "android")]
    fn keyboard_tap(&mut self) {
        let (vx, vy) = self.mouse_virtual();
        let field = self.hit_at(vx, vy).is_some_and(|h| self.is_text_field(h));
        self.keyboard.asked = field;
        if field {
            self.keyboard.wanted = false;
        }
    }

    #[cfg(target_os = "android")]
    fn update_keyboard(&mut self) {
        let field = self.keyboard.asked
            && self.takes_text()
            && !(self.scene.screen_is::<MpMenu>() && self.mp_menu.row().is_action());
        if !field {
            self.keyboard.asked = false;
        }
        let want = field || self.typing_on_its_own();
        if want != self.keyboard.wanted {
            self.keyboard.wanted = want;
            self.keyboard.up = want;
            android::keyboard(want);
        }
    }

    #[cfg(target_os = "android")]
    fn tell_media_controls(&mut self, now: Instant) {
        let Some(e) = self.preview_target().and_then(|i| self.library.get(i)) else {
            return;
        };
        if !self.preview.plays(e) {
            return;
        }
        let paused = self.music_paused;
        let speed = self.preview_rate().0;
        let sent = self.media_sent.as_ref();
        let (at, length) = match self.preview.music_times(self.audio.as_ref(), now) {
            Some(times) => times,
            None => match sent {
                Some(((path, _, length), at, _)) if *path == e.path => (*at, *length as f64),
                _ => return,
            },
        };
        let key = (e.path.clone(), paused, length as i64);
        let expected = sent.map_or(at, |(_, sent_at, when)| {
            let gone = now.saturating_duration_since(*when).as_secs_f64() * 1000.0;
            sent_at + if paused { 0.0 } else { gone * speed }
        });
        let same = sent.is_some_and(|sent| sent.0 == key);
        if same && (at - expected).abs() < 700.0 {
            return;
        }
        let art = e
            .meta
            .background
            .as_ref()
            .and_then(|b| Some(e.path.parent()?.join(b)))
            .filter(|p| p.is_file());
        android::now_playing(&android::NowPlaying {
            title: &e.meta.title,
            artist: &e.meta.artist,
            detail: &e.meta.version,
            art: art.as_deref().and_then(|p| p.to_str()).unwrap_or_default(),
            length_ms: length as i64,
            at_ms: at as i64,
            speed: speed as f32,
            paused,
        });
        self.media_sent = Some((key, at, now));
    }

    #[cfg(target_os = "android")]
    fn soft_keyboard(&mut self, typed: android::Typed, window: Option<&Window>) {
        let at = Instant::now();
        match typed {
            android::Typed::Keys(keys) => {
                for (code, text) in keys {
                    let text = Some(text.as_str()).filter(|t| !t.chars().any(char::is_control));
                    self.key(code, false, text, at, window);
                }
            }
            android::Typed::Key(code) => self.key(code, false, None, at, window),
            android::Typed::Shown(up) => {
                self.keyboard.up = up;
                if !up {
                    self.keyboard.asked = false;
                }
            }
        }
    }

    #[cfg(target_os = "android")]
    fn typing_line(&self) -> Option<(String, String)> {
        if let Some((_, text)) = self
            .settings_ui
            .dropdown
            .as_ref()
            .and_then(|d| d.editing.as_ref())
        {
            return Some(("Size".into(), text.clone()));
        }
        if let Some(e) = self
            .settings_ui
            .editing
            .as_ref()
            .filter(|_| self.in_settings())
        {
            return Some((e.item.label().into(), e.text.clone()));
        }
        if let Some(seed) = &self.random_setup {
            return Some(("Random seed".into(), seed.clone()));
        }
        if let Some(t) = self.universe_setup.as_ref().and_then(|u| u.typing.as_ref()) {
            return Some(match t {
                multiverse::Typing::Colours(s) => ("Colours".into(), s.clone()),
                multiverse::Typing::Name(s) => ("Preset name".into(), s.clone()),
            });
        }
        if self.social_keys() {
            let label = match self.social.row(self.mp.is_some()) {
                social::Row::AddFriend => "Add friend",
                social::Row::Search => "Search players",
                _ => "Message",
            };
            return Some((label.into(), self.social.input.clone()));
        }
        if self.scene.screen_is::<MpMenu>() {
            use multiplayer::Row;
            return match self.mp_menu.row() {
                r @ Row::User => Some((
                    self.mp_menu.field_label(r).unwrap_or_default().into(),
                    self.mp_menu.user.clone(),
                )),
                r @ Row::Password => Some((
                    self.mp_menu.field_label(r).unwrap_or_default().into(),
                    "*".repeat(self.mp_menu.password.chars().count()),
                )),
                r @ Row::Email => Some((
                    self.mp_menu.field_label(r).unwrap_or_default().into(),
                    self.mp_menu.email.clone(),
                )),
                r @ Row::Code => Some((
                    self.mp_menu.field_label(r).unwrap_or_default().into(),
                    self.mp_menu.code.clone(),
                )),
                Row::NewPassword => Some((
                    "Lobby password".into(),
                    "*".repeat(self.mp_menu.new_password.chars().count()),
                )),
                Row::JoinPassword => Some((
                    "Lobby password".into(),
                    "*".repeat(self.mp_menu.join_password.chars().count()),
                )),
                _ => None,
            };
        }
        if let Some(typed) = self
            .mp
            .as_ref()
            .and_then(|s| s.chat_input.as_ref())
            .filter(|_| self.in_lobby() || self.event_chat_open())
        {
            return Some(("Chat".into(), typed.clone()));
        }
        if let Some(typed) = self
            .mp
            .as_ref()
            .and_then(|s| s.edit_password.as_ref())
            .filter(|_| self.in_lobby())
        {
            return Some(("New lobby password".into(), typed.clone()));
        }
        None
    }

    #[cfg(target_os = "android")]
    fn draw_typing(&self, c: &mut Canvas) {
        let Some((label, text)) = self.typing_line() else {
            return;
        };
        c.rect(0.0, 0.0, c.width, 30.0, rgba(0x15151d, 1.0));
        c.rect(0.0, 30.0, c.width, 1.0, rgba(render::accent(), 1.0));
        let lw = c.text(16.0, 10.5, 9.0, rgba(render::accent(), 1.0), &label);
        let x = 16.0 + lw + 12.0;
        c.text(
            x,
            10.0,
            10.0,
            rgba(0xffffff, 1.0),
            &Canvas::fit_end(10.0, c.width - x - 16.0, &format!("{text}_")),
        );
        c.hit(0.0, 0.0, c.width, 31.0, hit::Hit::TextField);
    }

    fn copy_text(&self) -> Option<String> {
        if let Some(seed) = &self.random_setup {
            return Some(seed.clone());
        }
        if let Some(r) = self.scene.screen_as::<ResultsScreen>()
            && r.results.mods.has(mods::Mod::Random)
        {
            return r.results.seed.map(|s| s.to_string());
        }
        if let Some(e) = &self.settings_ui.editing {
            return Some(e.text.clone()).filter(|t| !t.is_empty());
        }
        if self.social_keys() {
            return Some(self.social.input.clone()).filter(|t| !t.is_empty());
        }
        if self.scene.select_screen() {
            if !self.select.filter.is_empty() && self.select.selected().is_none() {
                Some(self.select.filter.clone())
            } else {
                self.select
                    .selected()
                    .and_then(|i| self.library.get(i))
                    .map(Entry::label)
            }
        } else if self.scene.previews_remote() {
            self.browse.selected().map(|s| {
                format!(
                    "{} - {}  https://osu.ppy.sh/beatmapsets/{}",
                    s.artist, s.title, s.id
                )
            })
        } else {
            None
        }
    }

    fn dims_background(&self) -> bool {
        self.scene.is_play() || self.scene.dims_background()
    }

    fn backdrop(&self, in_song: bool) -> [f64; 3] {
        if in_song && self.cfg.bg_dim_black {
            [0.0; 3]
        } else {
            render::clear_colour()
        }
    }

    pub(crate) fn area_backdrop(&self, see_through: bool) -> layout::AreaBackdrop {
        if see_through {
            layout::AreaBackdrop::SeeThrough
        } else if self.dims_background() && self.bg_brightness <= 0.0 {
            layout::AreaBackdrop::Cleared
        } else {
            layout::AreaBackdrop::CoverBg
        }
    }

    fn toggle_map_info(&mut self) {
        self.cfg.show_map_info = !self.cfg.show_map_info;
        self.cfg.save();
    }

    fn cycle_sort(&mut self, dir: i32) {
        self.select.cycle_sort(dir, &self.library);
        self.sort_changed();
    }

    fn sort_changed(&mut self) {
        self.lens_changed();
        self.toast(format!("sorted by {}", self.select.sort.name()));
    }

    fn lens_changed(&mut self) {
        self.select.write_lenses(&mut self.cfg);
        self.cfg.save();
    }

    pub(crate) fn toggle_lens(&mut self) {
        self.select.toggle_lens(&self.library);
    }

    pub(crate) fn background_blur(&self) -> f32 {
        if self.shot_view.is_some() {
            return 0.0;
        }
        let look = !self.select.legacy
            && !self.select.classic
            && !mobile::active()
            && self.scene.is_select();
        let select = match &self.menu_shift {
            Some(shift) if look => menu_shift::phases(shift.t()).cam,
            _ if look && !self.on_menu() => 1.0,
            _ => 0.0,
        };
        self.idle.amount().max(select)
    }

    fn in_song_select(&self) -> bool {
        self.scene.is_select() || self.scene.song_select()
    }

    pub(crate) fn has_open_editor(&self) -> bool {
        self.scene.screen_is::<MapEditor>() || self.editor_back.is_some()
    }

    fn close_requested(&mut self) {
        if self.cfg.alt_f4_leaves_map
            && self.modifiers_alt
            && self.scene.song_play().is_some()
            && self.play.is_some()
            && !self.quit_asked
        {
            self.show_select();
        } else {
            self.ask_quit();
        }
    }

    fn ask_quit(&mut self) {
        if self.quit_asked {
            self.quit = true;
        } else {
            self.quit_asked = true;
            self.quit_asked_at = Some(Instant::now());
        }
    }

    fn quit_slide(&self, now: Instant) -> f32 {
        let Some(at) = self.quit_asked_at.filter(|_| self.cfg.animations) else {
            return 1.0;
        };
        let ms = now.saturating_duration_since(at).as_secs_f32() * 1000.0;
        1.0 - (1.0 - (ms / QUIT_SLIDE_MS).min(1.0)).powi(3)
    }

    pub(crate) fn focus_gained(&mut self, now: Instant) {
        self.focused = true;
        self.focus_seen = true;
        self.apply_volume();
        self.focus_back(now);
    }

    pub(crate) fn focus_lost(&mut self) {
        self.focused = false;
        self.apply_volume();
        self.ime_preedit.clear();
        self.retry_hold = None;
        self.input_drag = false;
        self.cancel_restart();
        self.right_scroll = false;
        self.modifiers_alt = false;
        self.modifiers_ctrl = false;
        self.modifiers_shift = false;
        self.modifiers_super = false;
        if let (true, Some(game), false) =
            (self.scene.is_play(), self.play.as_deref_mut(), self.auto)
        {
            game.pause(sound(&self.audio));
        }
    }

    pub(crate) fn press_from_window(
        &mut self,
        code: KeyCode,
        logical: &winit::keyboard::Key,
        repeat: bool,
        text: Option<&str>,
        at: Instant,
        window: Option<&Window>,
    ) {
        // Only the window with the keyboard focus gets real presses. On Windows winit reports
        // the focus lost when an overlay or a notification only greys the title bar
        // (WM_NCACTIVATE) and never reports it back: dropping presses while "unfocused" lost
        // every key until the next Alt+Tab.
        if !self.focused {
            self.focus_gained(at);
        }
        if self.modifiers_alt && code == KeyCode::Tab {
            return;
        }
        if ime_has_key(logical, &self.ime_preedit) {
            return;
        }
        self.key(code, repeat, text, at, window);
    }

    fn key(
        &mut self,
        code: KeyCode,
        repeat: bool,
        text: Option<&str>,
        at: Instant,
        window: Option<&Window>,
    ) {
        if code == KeyCode::Escape
            && let Some(p) = self.player.as_mut().filter(|p| p.list_open)
        {
            p.list_open = false;
            return;
        }
        if self.idle.input(at) {
            return;
        }
        if code == KeyCode::Escape && self.board_scope_open {
            self.board_scope_open = false;
            return;
        }
        if self.top_layer_key(code, repeat, text, at, window) {
            return;
        }
        if self
            .pending_restart
            .as_ref()
            .is_some_and(|r| r.released.is_none())
            && code == KeyCode::Escape
            && !repeat
        {
            self.cancel_restart_at(at);
            return;
        }
        self.last_key = (code, at);
        let pressed = self.chord(code);
        if self.settings_ui.binding.is_none()
            && !(self.in_song() && self.cfg.keys.contains(&code) && !pressed.modified())
            && (pressed.modified() || !keys::types_text(code))
        {
            let full = keys::Hotkey::Fullscreen.default();
            let action = self.cfg.hotkeys.resolve(pressed, keys::Place::Other);
            if matches!(action, keys::Resolved::As(c) if c == full)
                || (action == keys::Resolved::Same
                    && pressed == full
                    && self.cfg.hotkeys.get(keys::Hotkey::Fullscreen) == Some(full))
            {
                if !repeat {
                    self.toggle_fullscreen(window);
                }
                return;
            }
        }
        if self.text_input_key(code, text, repeat) {
            return;
        }
        if self.hotkey_place(code).is_some()
            && ((self.in_song() && pressed == self.cfg.interface_key)
                || (!self.in_settings()
                    && !(self.scene.editor() || self.scene.keeps_preset_keys())
                    && self.cfg.preset_keys.contains(&pressed)))
        {
            self.key_inner(code, repeat, text, at, window);
            return;
        }
        if self.select_zone_key(pressed, repeat, window) {
            return;
        }
        if let Some(mapped) = self.drum_menu_key(code) {
            if !repeat {
                self.key(mapped, false, None, at, window);
            }
            return;
        }
        if code == KeyCode::Tab
            && !(self.modifiers_shift || self.modifiers_ctrl || self.modifiers_alt)
            && self.scene.is_play()
            && self
                .game()
                .is_some_and(|game| game.view.test_play && game.paused().is_none())
        {
            if !repeat {
                self.toggle_test_auto();
            }
            return;
        }
        let pressed = keys::Chord {
            key: code,
            ctrl: self.modifiers_ctrl,
            shift: self.modifiers_shift,
            alt: self.modifiers_alt,
            super_key: self.modifiers_super,
        };
        match self
            .hotkey_place(code)
            .map(|place| self.cfg.hotkeys.resolve(pressed, place))
        {
            None | Some(keys::Resolved::Same) => self.key_inner(code, repeat, text, at, window),
            Some(keys::Resolved::Nothing) => {}
            Some(keys::Resolved::As(c)) => {
                let held = (
                    self.modifiers_ctrl,
                    self.modifiers_shift,
                    self.modifiers_alt,
                    self.modifiers_super,
                );
                (
                    self.modifiers_ctrl,
                    self.modifiers_shift,
                    self.modifiers_alt,
                    self.modifiers_super,
                ) = (c.ctrl, c.shift, c.alt, c.super_key);
                self.key_inner(c.key, repeat, None, at, window);
                (
                    self.modifiers_ctrl,
                    self.modifiers_shift,
                    self.modifiers_alt,
                    self.modifiers_super,
                ) = held;
            }
        }
        if let Some(r) = self
            .pending_restart
            .as_mut()
            .filter(|r| r.released.is_none() && r.held.is_none())
        {
            r.held = Some(pressed);
            r.at.get_or_insert(at);
        }
    }

    fn select_open(&self) -> bool {
        self.scene.is_select()
            && !self.on_menu()
            && self.mod_select.is_none()
            && self.select.picker.is_none()
            && self.select.lens_ui.is_none()
            && self.customization_tab().is_none()
            && !self.social.open
            && self.profile.is_none()
            && self.medals.is_none()
    }

    fn drum_menu_key(&self, code: KeyCode) -> Option<KeyCode> {
        if !self.cfg.drum_menus || self.chord(code).modified() {
            return None;
        }
        let drum = self.drum_slot(code)?;
        let paused = self.scene.is_play()
            && self
                .game()
                .is_some_and(|game| game.paused().is_some() && game.resuming().is_none());
        let place = if self.select_open() && !self.select.searching {
            drum_nav::Place::Select(self.select_zone)
        } else if self.mod_select.is_some() || (paused && !self.social.open) {
            drum_nav::Place::Menu
        } else {
            return None;
        };
        Some(drum_nav::key_of(drum, place))
    }

    fn select_zone_key(
        &mut self,
        chord: keys::Chord,
        repeat: bool,
        window: Option<&Window>,
    ) -> bool {
        if !self.cfg.drum_menus || !self.select_open() || self.picking_lobby_map {
            return false;
        }
        let code = chord.key;
        if code == KeyCode::Tab && !(chord.ctrl || chord.alt || chord.super_key) {
            if !repeat {
                self.select.searching = false;
                self.select_zone = self.select_zone.tabbed(&self.select_rows, chord.shift);
            }
            return true;
        }
        if chord.modified() {
            return false;
        }
        if self.select.searching {
            if matches!(code, KeyCode::Enter | KeyCode::NumpadEnter) {
                self.select_zone = drum_nav::Zone::List;
            }
            return false;
        }
        let drum_nav::Zone::Row { bottom, at } = self.select_zone else {
            return false;
        };
        match code {
            KeyCode::ArrowLeft => self.select_zone = self.select_zone.moved(&self.select_rows, -1),
            KeyCode::ArrowRight => self.select_zone = self.select_zone.moved(&self.select_rows, 1),
            KeyCode::Escape => self.select_zone = drum_nav::Zone::List,
            KeyCode::Enter | KeyCode::NumpadEnter => match self.select_rows.get(bottom, at) {
                Some(hit::Hit::TextField) => self.select.searching = true,
                Some(hit) => {
                    self.select_zone = drum_nav::Zone::List;
                    self.click(hit, window);
                }
                None => self.select_zone = drum_nav::Zone::List,
            },
            KeyCode::ArrowUp | KeyCode::ArrowDown => {
                self.select_zone = drum_nav::Zone::List;
                return false;
            }
            _ => return false,
        }
        true
    }

    fn hotkey_place(&self, code: KeyCode) -> Option<keys::Place> {
        let busy = self.startup_blocking()
            || self.scene.takes_every_key()
            || self.profile.is_some()
            || self.medals.is_some()
            || self.unlock.showing()
            || self.settings_ui.binding.is_some()
            || self.settings_ui.editing.is_some()
            || self.settings_ui.dropdown.is_some()
            || self.settings_ui.choices.is_some()
            || self.mod_select.is_some()
            || self.customization_tab().is_some();
        let pressed = self.chord(code);
        if busy
            && self.settings_ui.binding.is_none()
            && (pressed.modified() || !keys::types_text(code))
            && matches!(
                self.cfg.hotkeys.resolve(pressed, keys::Place::Other),
                keys::Resolved::As(_)
            )
        {
            return Some(keys::Place::Other);
        }
        let plain = !self.modifiers_ctrl && !self.modifiers_alt && !self.modifiers_super;
        let settings_idle = self.in_settings()
            && self.settings_ui.search.is_empty()
            && !keys::starts_text(code)
            && !keys::is_sign(code);
        if busy
            || (!self.chord(code).modified() && self.in_song() && self.cfg.keys.contains(&code))
            || (plain && self.in_settings() && keys::is_sign(code))
            || (plain && self.takes_text() && keys::types_text(code) && !settings_idle)
        {
            return None;
        }
        Some(if self.scene.select_screen() {
            if !self.on_menu() && self.select.picker.is_none() && self.select.menu.is_none() {
                keys::Place::Select
            } else {
                keys::Place::Other
            }
        } else if self.scene.song_play().is_some() {
            if self.game().is_some_and(|g| g.paused().is_some()) {
                keys::Place::Paused
            } else {
                keys::Place::Play
            }
        } else {
            self.scene.key_place().unwrap_or(keys::Place::Other)
        })
    }

    fn key_inner(
        &mut self,
        code: KeyCode,
        repeat: bool,
        text: Option<&str>,
        at: Instant,
        window: Option<&Window>,
    ) {
        if self.top_layer_key(code, repeat, text, at, window) {
            return;
        }
        self.refresh_play_offset();
        if self.layers_key(code, repeat, text, at, window) {
            return;
        }
        if self.select.naming.is_some() && self.scene.is_select() {
            self.collection_naming_key(code, text);
            return;
        }
        if self.select.deleting.is_some() && self.scene.is_select() {
            self.delete_ask_key(code, repeat);
            return;
        }
        if self.select.moving.is_some() && self.scene.is_select() {
            self.move_ask_key(code, repeat);
            return;
        }
        if self.settings_ui.dropdown.is_some() && !repeat {
            let nav = matches!(
                code,
                KeyCode::ArrowUp
                    | KeyCode::ArrowDown
                    | KeyCode::PageUp
                    | KeyCode::PageDown
                    | KeyCode::Home
                    | KeyCode::End
                    | KeyCode::Enter
                    | KeyCode::NumpadEnter
                    | KeyCode::Space
                    | KeyCode::Escape
                    | KeyCode::Backspace
                    | KeyCode::Tab
                    | KeyCode::KeyS
                    | KeyCode::KeyA
                    | KeyCode::KeyE
                    | KeyCode::F2
                    | KeyCode::Insert
                    | KeyCode::Delete
            );
            let typing = self
                .settings_ui
                .dropdown
                .as_ref()
                .is_some_and(|d| d.editing.is_some());
            if nav || typing {
                self.dropdown_key(code);
                return;
            }
        }
        if self.settings_ui.editing.is_some() && self.in_settings() {
            if !repeat
                || !matches!(
                    code,
                    KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape
                )
            {
                self.edit_key(code, text);
            }
            return;
        }
        if !repeat
            && !self.clicked_key
            && self.in_song()
            && self.settings_ui.binding.is_none()
            && self.chord(code) == self.cfg.interface_key
            && !(self.cfg.keys.contains(&code) && !self.chord(code).modified())
        {
            self.cfg.interface_hidden = !self.cfg.interface_hidden;
            self.cfg.save();
            return;
        }
        if self.settings_ui.binding.is_some() && self.in_settings() {
            if !repeat {
                self.settings_key(code, window);
            }
            return;
        }
        if !repeat
            && !self.clicked_key
            && !self.in_settings()
            && !(self.scene.editor() || self.scene.keeps_preset_keys())
            && self.settings_ui.dropdown.is_none()
            && let Some(i) = self
                .cfg
                .preset_keys
                .iter()
                .position(|&k| k.key != config::NO_KEY && k == self.chord(code))
        {
            self.cycle_preset(if i == 0 { -1 } else { 1 });
            return;
        }
        if self.scene.is_play()
            && let Some(k) = self.drum_slot(code)
            && let Some(game) = self.play.as_deref_mut()
            && game.paused().is_none()
        {
            if !repeat && game.replay().is_none() {
                game.note_device(if self.touch_drum_key {
                    scores::DEVICE_TOUCH
                } else {
                    scores::DEVICE_KEYBOARD
                });
                game.press(k, at, sound(&self.audio), self.play_offset);
            }
            return;
        }
        self.screen_key(screens::screen::Key {
            code,
            repeat,
            text,
            at,
            window,
        });
    }

    fn build_frame(&mut self, canvas: &mut Canvas, now: Instant, width: f32) -> Option<String> {
        if let Some(a) = &mut self.audio {
            a.poll_recovery(now);
        }
        self.drop_finished_play();
        lang::set(self.cfg.language);
        self.poll_skin_names();
        library::set_original_names(self.cfg.original_names);
        system_font::select(&self.cfg.ui_font);
        system_font::begin_frame();
        let last = render::theme();
        render::set_frame_theme(Some(render::Theme {
            accent: self.cfg.accent,
            animations: self.cfg.animations,
            legacy_menu: !self.cfg.main_menu,
            pulse: last.pulse,
            kiai: last.kiai,
            season: season::resolve(self.cfg.seasonal_theme, self.season_date),
            new_year_greeting: season::greeting_for(self.cfg.seasonal_theme, self.season_date),
        }));
        game::set_frame_look(Some(game::Look {
            hide_great: self.cfg.hide_great,
            hit_flash: self.cfg.hit_flash,
            hit_fly_style: self.cfg.hit_fly_style,
            black_lane: self.cfg.black_lane,
            true_notes: self.cfg.true_notes,
            note_colours: self.cfg.note_colours,
            lane_colour: None,
        }));
        self.select.legacy = !self.cfg.main_menu;
        self.select.classic = self.cfg.legacy_menu && !self.select.legacy;
        self.select.to_menu = self.mp.is_none() && !self.picking_lobby_map;
        self.select.covered = self.customization_tab().is_some();
        let in_song = self.in_song();
        if let Some(info) = &self.mapinfo {
            info.hold(in_song);
        }
        let browsing = self.scene.is_select() && !self.on_menu() && self.select.flying();
        self.hasher.hold(in_song);
        self.hasher.take_in(&self.library);
        self.pictures.hold(in_song || browsing);
        self.card_pictures.hold(in_song || browsing);
        self.refresh_play_offset();
        self.follow_map_skin();
        if self.volume_save_at.is_some_and(|at| now >= at) {
            self.volume_save_at = None;
            self.cfg.save();
        }
        if self
            .window_resized_at
            .is_some_and(|t| now.saturating_duration_since(t) > Duration::from_secs(1))
        {
            self.window_resized_at = None;
            self.cfg.save();
        }
        let visual_offset = self.visual_offset();
        let hidden = if self.cfg.interface_hidden {
            self.cfg.interface_hides
        } else {
            hud::Parts::NONE
        }
        .with(self.cfg.hud.off);
        let dt = now.duration_since(self.stats.last).as_secs_f64() * 1000.0;
        self.stats.last = now;
        self.stats.frames += 1;
        self.stats.worst_acc = self.stats.worst_acc.max(dt);
        let span = now.duration_since(self.stats.window_start).as_secs_f64();
        if span >= 0.5 {
            self.stats.fps = self.stats.frames as f64 / span;
            self.stats.worst_ms = self.stats.worst_acc;
            self.stats.frames = 0;
            self.stats.worst_acc = 0.0;
            self.stats.window_start = now;
        }

        // Drop the canvas handles first so `Arc::make_mut` updates slot and colour maps in place.
        canvas.avatar_slots = Arc::clone(&self.empty_slots.ids);
        canvas.picture_slots = Arc::clone(&self.empty_slots.pictures);
        canvas.card_slots = Arc::clone(&self.empty_slots.ids);
        canvas.card_colours = Arc::clone(&self.empty_slots.colours);
        self.avatars.update(&canvas.avatars_wanted);
        let picture_dir = self.picture_dir();
        let mut budget = UPLOAD_BUDGET;
        self.pictures.update_within(
            picture_dir.as_deref(),
            &canvas.pictures_wanted,
            &canvas.pictures_preload,
            &canvas.picture_times,
            &canvas.picture_paths,
            &mut budget,
        );
        self.card_pictures
            .update_within(&canvas.cards_wanted, &mut budget);
        canvas.clear(width);
        canvas.input_editor = self
            .sync_text_input()
            .map(|field| (field, self.text_input.view()));
        canvas.avatar_slots = self.avatars.slots();
        canvas.picture_slots = self.pictures.slots();
        canvas.card_slots = self.card_pictures.slots();
        canvas.card_colours = self.card_pictures.colours();
        canvas.mouse = self.mouse_virtual();
        canvas.dt_ms = (dt as f32).clamp(0.0, 100.0);
        self.mob.begin_frame();
        self.mobile_long_press(now);
        self.glitch_between_menus(canvas, now);
        let idle_allowed = self.idle_allowed();
        self.idle
            .update(now, canvas.dt_ms, idle_allowed, self.cfg.idle_minutes);
        tko::set_calm(self.cfg.calm_maps);
        let kind = self.scene.kind();
        if self.scene_kind != Some(kind) {
            self.scene_kind = Some(kind);
            self.scene_since = now;
            self.note_scene_for_crashes();
        }
        self.frame_clip = None;
        #[cfg(target_os = "android")]
        {
            self.update_keyboard();
            let wanted = self.music_goes_on() && (!self.music_paused || self.backgrounded);
            if wanted != self.music_service {
                self.music_service = wanted;
                android::keep_music(wanted);
            }
            for (what, ms) in android::take_media() {
                match what {
                    0 => self.set_music_paused(!self.music_paused),
                    1 => self.music_step(1),
                    2 => self.music_step(-1),
                    _ => {
                        self.preview.seek_music(ms as f64, self.audio.as_ref());
                        if let Some(sent) = &mut self.media_sent {
                            (sent.1, sent.2) = (ms as f64, now);
                        }
                    }
                }
            }
            self.tell_media_controls(now);
            let upright = self.player.is_some();
            if upright != self.may_turn {
                self.may_turn = upright;
                android::allow_portrait(upright);
            }
        }
        self.poll_scan();
        self.poll_folder_pick();
        self.poll_data_move();
        if self.journey.active && self.scene.is_select() {
            self.journey.stop();
        }
        {
            let browsing = self.scene.previews_remote();
            let in_journey = self.scene.screen_is::<screens::journey::JourneyScreen>();
            let journey_index = if in_journey {
                self.journey.current_library_index(&self.library)
            } else {
                None
            };
            let cached_path = if in_journey {
                self.journey.current().and_then(|q| match &q.source {
                    crate::journey::MapSource::Cached { entry, .. } => Some(entry.path.clone()),
                    _ => None,
                })
            } else {
                None
            };
            if cached_path != self.journey.preview_cached {
                if cached_path.is_some() {
                    self.preview.forget();
                }
                self.journey.preview_cached = cached_path;
            }
            let journey_cached_entry = if in_journey {
                self.journey.current().and_then(|q| match &q.source {
                    crate::journey::MapSource::Cached { entry, .. } => Some(entry.as_ref()),
                    _ => None,
                })
            } else {
                None
            };
            let use_alt_source = browsing || journey_cached_entry.is_some();
            if use_alt_source != self.preview_remote {
                self.preview_remote = use_alt_source;
                self.preview.forget();
            }
            let lobby_preview = !mobile::active()
                && self.scene.room_lobby()
                && self
                    .mp
                    .as_ref()
                    .is_some_and(|s| !s.mapguessr && s.map_entry.is_some());
            let event_preview = (self.scene.screen_is::<Lobby>()
                || self.scene.screen_is::<MpWait>())
                && self
                    .last_man_preview_map()
                    .is_some_and(|(_, entry)| entry.is_some());
            let in_select = self.in_song_select() || in_journey || lobby_preview || event_preview;
            let in_menu = in_select
                || self
                    .scene
                    .screen_as::<ResultsScreen>()
                    .is_some_and(|r| r.results.opened.is_some() && r.results.music.is_none())
                || self.behind_settings().is_some_and(|prev| {
                    prev.is_select()
                        || prev.room_lobby()
                        || prev.screen_is::<Preview>()
                        || prev.screen_is::<screens::journey::JourneyScreen>()
                })
                || self.scene.tab().is_some();
            let (entries, selected): (&[library::Entry], Option<usize>) = if browsing {
                (&self.browse.remote, self.browse.shown)
            } else if let Some(entry) = journey_cached_entry {
                (std::slice::from_ref(entry), Some(0))
            } else if in_journey {
                (&self.library, journey_index)
            } else {
                (&self.library, self.preview_target())
            };
            let rate = self.preview_rate();
            self.preview.kiai_effects = self.cfg.kiai_effects;
            self.preview.hide_drum = !self.cfg.preview_drum;
            self.preview.own_background = self
                .behind_settings()
                .unwrap_or(&self.scene)
                .shows_own_background();
            self.preview.autoplay = self.cfg.autoplay;
            self.preview.player = self.player.is_some();
            self.preview.menu = self.on_menu();
            self.preview.from_top &= self.preview.menu;
            let in_menu = in_menu && !self.startup_blocking();
            self.preview.mods = if event_preview {
                self.last_man_preview_map()
                    .map_or(Mods::NONE, |(map, _)| Mods::from_list(&map.mods))
            } else {
                self.shown_mods()
            };
            self.preview.autoplay_hidden = self.scene.is_select()
                && !self.on_menu()
                && !self.select.legacy
                && !self.select.classic
                && !mobile::active()
                && !self.column_preview;
            self.preview.update(
                now,
                entries,
                selected,
                self.audio.as_ref(),
                in_menu,
                in_select,
                self.play_offset,
                rate,
            );
            self.stars.poll();
            self.stars.set_mods(self.cfg.mods, self.cfg.scroll_speed);
            let play_rate = self.play_speed().0;
            let behind = if self.cfg.legacy_menu {
                self.on_menu()
            } else {
                self.scene.is_select()
            };
            if self.cfg.menu_notes && behind {
                self.ensure_library_indices();
                let playing = self.preview_target();
                let folder_entries = playing
                    .and_then(|i| self.library.get(i))
                    .and_then(|e| e.path.parent())
                    .and_then(|p| self.library_indices.folder_entries(p));
                self.menu_notes.update_in(
                    playing,
                    &self.library,
                    folder_entries,
                    &mut self.stars,
                    play_rate,
                );
            }
            if let (true, Some(i)) = (self.scene.screen_is::<Preview>(), selected) {
                self.stars.request(i, &self.library[i].path, play_rate);
            }
            if self.scene.is_select() {
                self.poll_set_status(now);
                for i in self.select.selected_set() {
                    self.stars.request(i, &self.library[i].path, play_rate);
                }
                let (stars, rate) = (&self.stars, play_rate);
                self.select
                    .sort_selected_set(&self.library, &|i| stars.get(i, rate));
                self.select.remember_selection(&self.library);
            } else if in_journey {
                self.poll_set_status(now);
            }
            let has_bg = self.preview.has_background;
            self.bg_brightness = if !has_bg {
                0.0
            } else if self.dims_background() {
                1.0 - self.cfg.bg_dim
            } else if self.on_menu() {
                if self.player.is_some() { 0.25 } else { 0.5 }
            } else if self.scene.is_select() && !self.select.legacy && !self.select.classic {
                SELECT_BG_BRIGHTNESS
            } else {
                self.scene.background_dim().unwrap_or(0.35)
            };
            self.bg_brightness *= 1.0 - idle::DARKEN * self.idle.amount();
        }
        self.poll_multiplayer(now);
        self.track_play();
        self.poll_retry(now);
        self.poll_restart_delay(now);
        self.poll_replay_speed();
        if self.preview.held && !self.scene.screen_is::<Preview>() {
            self.toggle_preview_held();
        }
        if self.cfg.check_updates {
            self.updater.check_every(UPDATE_CHECK_EVERY);
        }
        self.poll_startup_update(now);
        self.poll_restarting(now);
        if matches!(self.updater.status(), update::Status::Installed) {
            if !self.update_ready_notified
                && self.startup_update.is_none()
                && self.restarting.is_none()
            {
                self.update_ready_notified = true;
                self.toast(
                    tr!(
                        "update ready; press Ctrl+U or click the badge to restart",
                        "アップデート準備完了; Ctrl+Uまたはバッジをクリックして再起動",
                        "обновление готово; нажми Ctrl+U или значок для перезапуска"
                    )
                    .into(),
                );
            }
        } else {
            self.update_ready_notified = false;
        }
        self.poll_downloads();
        self.poll_tja_imports();
        self.journey_poll_saves();
        self.poll_score_link();
        self.poll_set_link();
        self.poll_set_check(now);
        self.poll_sorting();
        self.update_presence();
        if let Some(ex) = &self.export {
            match ex.encoder.done.try_recv() {
                Ok(Ok(path)) => {
                    self.export = None;
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if let Some(v) = self.scene.screen_mut::<VideoEdit>() {
                        v.status = format!("saved \"{name}\" in the videos folder");
                        v.last_video = Some(path);
                    }
                    self.toast("video saved".into());
                }
                Ok(Err(e)) => {
                    self.export = None;
                    if let Some(v) = self.scene.screen_mut::<VideoEdit>() {
                        v.status = format!("export failed: {e}");
                    }
                }
                Err(_) => {}
            }
        }
        self.browse.poll(now);
        let mut next: Option<Scene> = None;
        let mut capture: Option<String> = None;
        if std::mem::take(&mut self.screenshot_due) {
            capture = Some(SCREENSHOT.to_string());
        }
        let preview_target = self.preview_target();
        let lobby_download = self.lobby_download_status();
        let lobby_host = self.mp.as_ref().is_some_and(|s| s.is_host() && !s.in_match);
        let size_label = if self.scene.screen_is::<Preview>() {
            format!("Playfield {}", self.playfield_label())
        } else {
            String::new()
        };
        if self.editor_back.is_some() && self.scene.is_select() {
            let why = std::mem::take(&mut self.status);
            self.back_to_editor();
            if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>()
                && !why.is_empty()
            {
                view.status = why;
            }
        }
        let mut editor_reload: Option<(usize, f64)> = None;
        let mut editor_test: Option<(usize, Option<f64>)> = None;
        let mut test_over = false;
        let mut fail_restart = false;
        let mut editor_folder: Option<PathBuf> = None;
        let mut editor_renamed: Option<(PathBuf, PathBuf)> = None;
        let mut folder_news: Option<folder_watch::Changes> = None;
        let mut editor_new_diff: Option<(PathBuf, usize, bool)> = None;
        let mut editor_open: Option<(PathBuf, usize, Option<String>)> = None;
        let mut home_out: Option<editor::home::Out> = None;
        let elapsed = now.duration_since(self.started).as_secs_f64() * 1000.0;
        if let Some(path) = std::env::var_os("TAIKO_EDIT")
            && self.scene.is_select()
            && !self.library.is_empty()
        {
            static ONCE: AtomicBool = AtomicBool::new(false);
            if !ONCE.swap(true, Ordering::Relaxed) {
                let path = PathBuf::from(path);
                let entry = self
                    .library
                    .iter()
                    .position(|e| e.path == path)
                    .unwrap_or(0);
                self.open_editor_at(path, entry);
            }
        }
        if let Some(spec) = std::env::var_os("TAIKO_HOME")
            && self.scene.is_select()
            && !self.startup_blocking()
        {
            static ONCE: AtomicBool = AtomicBool::new(false);
            if !ONCE.swap(true, Ordering::Relaxed) {
                let spec = spec.to_string_lossy().into_owned();
                let (song, page) = spec.split_once('|').unwrap_or((&spec, ""));
                self.open_editor_home();
                let rate = self.audio.as_ref().map(|a| a.rate);
                if let Some(h) = self.scene.screen_mut::<EditorHome>() {
                    if !song.is_empty() {
                        h.home.dropped(PathBuf::from(song), rate);
                    }
                    h.home.debug_page(page);
                }
            }
        }
        if let Some(mut script) = self.input_script.take() {
            for action in script.due(elapsed) {
                match action {
                    debug::Action::Key(code) => self.key(code, false, None, now, None),
                    debug::Action::Shot => self.screenshot_due = true,
                    debug::Action::Wheel(n) => self.wheel(n),
                    debug::Action::Drag {
                        corner,
                        dx,
                        dy,
                        hold,
                    } => self.simulate_drag(corner, dx, dy, hold),
                    debug::Action::Release => self.mouse_button(false, None),
                    debug::Action::ClickGraph(f) => {
                        if let Some([gx, gy, gw, gh]) = self.preview.graph_rect() {
                            let k = self.window_h as f64 / render::VIRTUAL_HEIGHT as f64;
                            self.mouse = (((gx + gw * f) as f64) * k, ((gy + gh / 2.0) as f64) * k);
                            self.mouse_button(true, None);
                            self.mouse_button(false, None);
                        }
                    }
                    debug::Action::SeekBy(ms) => self.preview.seek_by(ms, self.audio.as_ref()),
                    debug::Action::Click(x, y) => {
                        let k = self.window_h as f64 / render::VIRTUAL_HEIGHT as f64;
                        self.mouse_moved(x as f64 * k, y as f64 * k);
                        self.mouse_button(true, None);
                        self.mouse_button(false, None);
                    }
                    debug::Action::RightDown(x, y) | debug::Action::RightMove(x, y) => {
                        let k = self.window_h as f64 / render::VIRTUAL_HEIGHT as f64;
                        if matches!(action, debug::Action::RightDown(..)) {
                            self.mouse = (x as f64 * k, y as f64 * k);
                            self.right_button(true);
                        } else {
                            self.mouse_moved(x as f64 * k, y as f64 * k);
                        }
                    }
                    debug::Action::RightUp => self.right_button(false),
                    debug::Action::LeftDown(x, y) => {
                        let k = self.window_h as f64 / render::VIRTUAL_HEIGHT as f64;
                        self.mouse_moved(x as f64 * k, y as f64 * k);
                        self.mouse_button(true, None);
                    }
                    debug::Action::LeftMove(x, y) => {
                        let k = self.window_h as f64 / render::VIRTUAL_HEIGHT as f64;
                        self.mouse_moved(x as f64 * k, y as f64 * k);
                    }
                    debug::Action::LeftUp => self.mouse_button(false, None),
                    debug::Action::CtrlKey(code) => {
                        self.modifiers_ctrl = true;
                        self.key(code, false, None, now, None);
                        self.modifiers_ctrl = false;
                    }
                    debug::Action::Type(text) => {
                        for ch in text.chars() {
                            self.key(KeyCode::KeyA, false, Some(&ch.to_string()), now, None);
                        }
                    }
                    debug::Action::ShiftKey(code) => {
                        self.modifiers_shift = true;
                        self.key(code, false, None, now, None);
                        self.modifiers_shift = false;
                    }
                    debug::Action::AltWheel(n) => {
                        self.modifiers_alt = true;
                        self.wheel(n);
                        self.modifiers_alt = false;
                    }
                }
            }
            self.input_script = Some(script);
        }
        if self.wall_shots.last().is_some_and(|&t| elapsed >= t) {
            capture = Some(format!("wall-{:.0}.png", self.wall_shots.pop().unwrap()));
        }
        if self.shots.is_some() && self.stats.frames > 5 {
            let screen = if self.scene.select_screen() {
                Some("select")
            } else if self.scene.screen_is::<ResultsScreen>() {
                Some("results")
            } else {
                None
            };
            if let Some(name) = screen
                && let Some(pos) = self.pending_screen_shots.iter().position(|&s| s == name)
            {
                self.pending_screen_shots.remove(pos);
                capture = Some(format!("{name}.png"));
                if name == "results" && self.exit_when_done {
                    self.quit = true;
                }
            }
        }
        if !(self.scene.is_select()
            || self.in_lobby()
            || self.scene.screen_is::<screens::journey::JourneyScreen>())
        {
            self.mod_select = None;
        }
        if self.pick_to_edit && (self.main_menu.is_some() || !self.scene.is_select()) {
            self.pick_to_edit = false;
        }
        if self.scene.is_play() || self.scene.closes_main_menu() {
            self.main_menu = None;
        }
        if self.guide.after.is_some()
            && self.calibration_run().is_none()
            && !self.scene.calibrating()
        {
            self.guide.page = self.guide.after.take();
        }
        if !self.on_menu() {
            if let Some(m) = &mut self.main_menu {
                m.cancel_leaving();
            }
            self.close_player();
            if self.music_paused
                && self.scene.is_select()
                && self.main_menu.is_none()
                && self.mp.is_none()
                && !self.picking_lobby_map
            {
                self.set_music_paused(false);
            }
        }
        if self.preview.take_finished() {
            match self.player.as_ref().map(|p| p.list.repeat) {
                Some(playlist::Repeat::One) => {
                    self.preview.seek_music(0.0, self.audio.as_ref());
                }
                Some(_) => self.music_step(1),
                None if self.on_menu() => {
                    self.music_step(1);
                    self.preview.from_top = true;
                }
                None => {}
            }
        }
        if let Some(p) = self
            .player
            .as_mut()
            .filter(|p| p.library_len != self.library.len())
        {
            let entry = p.list.entry();
            p.rebuild(&self.library, entry, fresh_seed());
        }
        self.poll_media();
        if let Some(item) = self.main_menu.as_mut().and_then(menu::Menu::ready) {
            self.menu_open(item);
        }
        let on_menu = self.on_menu();
        if !self.scene.is_select() {
            self.menu_shift = None;
            self.select.menu = None;
            self.list_drag = None;
            self.select.cancel_drag();
        }
        // Drawn again below if still watching a replay (after scripted input, which must see the
        // last frame's bar like real input does).
        self.replay_bar = None;
        let scene = self.scene.kind();
        if self.shown_scene.is_some_and(|s| s != scene)
            && !self.in_song()
            && !self.scene.is_play()
            && !self.loading_song()
        {
            self.screen_fade = Some(0.0);
        }
        self.shown_scene = Some(scene);
        let playing = !self.music_paused && !self.in_song();
        let phase = self
            .preview
            .beat()
            .filter(|b| b.1 > 1.0 && playing)
            .map(|(into, len)| (into / len).rem_euclid(1.0) as f32);
        style::set_beat(
            phase,
            playing && self.cfg.kiai_effects && self.preview.kiai(),
        );
        let frame = screens::screen::Frame {
            now,
            preview_target,
            lobby_host,
            size_label: &size_label,
            lobby_download,
            visual_offset,
            hidden,
            on_menu,
            dt,
        };
        if let Some(s) = self.draw_screen(canvas, &frame) {
            next = Some(s);
        }
        if let Some(h) = self.scene.screen_mut::<EditorHome>() {
            home_out = h.out.take();
        }
        if let Some(p) = self.scene.screen_mut::<PlayScreen>() {
            let out = std::mem::take(&mut p.out);
            if out.capture.is_some() {
                capture = out.capture;
            }
            test_over = out.test_over;
            fail_restart = out.fail_restart;
        }
        if let Some(e) = self.scene.screen_mut::<MapEditor>() {
            let out = std::mem::take(&mut e.out);
            editor_reload = out.reload;
            editor_test = out.test;
            editor_folder = out.folder;
            editor_renamed = out.renamed;
            folder_news = out.folder_news;
            editor_new_diff = out.new_diff;
            editor_open = out.open;
        }
        if let Some(ms) = &mut self.screen_fade {
            *ms += canvas.dt_ms;
            let k = (*ms / menu::FADE_MS).min(1.0);
            if k >= 1.0 || !self.cfg.animations {
                self.screen_fade = None;
            } else {
                let w = canvas.width;
                canvas.rect(
                    0.0,
                    0.0,
                    w,
                    render::VIRTUAL_HEIGHT,
                    rgba(0x000000, 1.0 - k * k * (3.0 - 2.0 * k)),
                );
            }
        }
        if self.grip.is_some() {
            layout::draw_guides(canvas, &self.guides);
        }
        if self.touch_used && self.touch_drums() {
            self.draw_touch_zones(canvas, now);
        }
        if self.cfg.show_playfield_size
            && !mobile::active()
            && (self.scene.plays_song() || self.calibration_run().is_some())
        {
            let text = self.playfield_label();
            let tw = Canvas::text_width(7.0, &text);
            canvas.text_right(canvas.width - 8.0, 468.0, 7.0, rgba(0x8a8aa0, 0.85), &text);
            self.readout_rect = Some([canvas.width - 8.0 - tw - 4.0, 464.0, tw + 8.0, 15.0]);
        } else {
            self.readout_rect = None;
        }
        self.draw_mobile_rate(canvas);
        self.draw_layers(app::overlays::DrawPass::Mods, canvas, now);
        if self.settings_ui.dropdown.is_some() {
            let (groups, current, screen) = (
                self.preset_groups(),
                self.current_preset(),
                self.screen_size(),
            );
            let (saved, playfield) = (self.cfg.saved_presets.len(), self.playfield_size());
            if let Some(dd) = &mut self.settings_ui.dropdown {
                dd.draw(canvas, &groups, saved, current, screen, playfield);
            }
        }
        if let Some(file) = editor_folder {
            self.show_in_folder(&file);
        }
        if let Some((from, to)) = editor_renamed {
            self.map_renamed(&from, to);
        }
        if let Some(news) = folder_news {
            self.folder_changed(news);
        }
        if let Some((entry, from)) = editor_test {
            self.start_test_play(entry, from);
        }
        if let Some((path, entry, keep)) = editor_new_diff {
            self.new_difficulty_from(&path, entry, keep);
        }
        if let Some((path, entry, note)) = editor_open {
            self.open_editor_at(path, entry);
            if let (Some(note), Some(MapEditor { view, .. })) =
                (note, self.scene.screen_mut::<MapEditor>())
            {
                view.show_upload_after_keep(note);
            }
        }
        if test_over {
            self.back_to_editor();
        }
        if fail_restart {
            self.stop_audio();
            if let Some((entry, from)) = self.scene.song_play() {
                let to = self.scene.song_play_end();
                self.retry_now_slice(entry, from, to);
            }
        }
        if let Some((entry, speed)) = editor_reload {
            let (rx, rate) = self.spawn_track_loader(entry, speed);
            if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
                view.set_track_loader(rx, rate);
            }
        }
        if let Some(out) = home_out {
            self.home_out(out);
        }
        if std::mem::take(&mut self.calibration_over) {
            self.finish_calibration();
        }
        if let Some(s) = next {
            let results = s.screen_as::<ResultsScreen>();
            let music_on = results.is_some_and(|r| r.results.music.is_some());
            if music_on {
                self.preview.invalidate_audio();
            } else if results.is_some() || s.is_select() {
                self.stop_audio();
            }
            if (results.is_some() || s.is_select())
                && let (Some(sm), true) = (&mut self.smooth, self.scene.is_play())
            {
                eprintln!(
                    "--- smoothness ({}) ---\n{}",
                    self.present.name(),
                    sm.report()
                );
                *sm = debug::Smoothness::default();
            }
            if let (Some(r), true) = (results, self.scene.is_play()) {
                let st = &r.results.stats;
                eprintln!(
                    "result: {:.2}%  great {} ok {} miss {}  max combo {}  UR {:.1}  mean {:+.2} ms  rolls {}  swells {}  big {}",
                    st.accuracy() * 100.0,
                    st.great,
                    st.ok,
                    st.miss,
                    st.max_combo,
                    st.unstable_rate(),
                    st.mean_error(),
                    st.roll_ticks,
                    st.swells,
                    st.strong
                );
            }
            self.scene = s;
            self.drop_finished_play();
        }

        let fade = render::progress(self.scene_since, 160.0);
        if fade < 1.0 {
            canvas.rect(
                0.0,
                0.0,
                canvas.width,
                render::VIRTUAL_HEIGHT,
                rgba(0x121219, 0.85 * (1.0 - fade)),
            );
        }
        if self.cfg.show_fps != config::FpsOverlay::Off && !self.mobile_bar() {
            let fps_text = format!("{:.0} fps", self.stats.fps);
            let fps_w = Canvas::text_width(style::text::BODY, &fps_text);
            let pad = 7.0;
            match self.cfg.show_fps {
                config::FpsOverlay::Off => {}
                config::FpsOverlay::Simple => {
                    canvas.round_rect(
                        [6.0, 6.0],
                        [fps_w + pad * 2.0, 16.0],
                        style::radius::SMALL,
                        rgba(style::tone::PANEL, 0.84),
                        rgba(0, 0.0),
                        0.0,
                    );
                    canvas.text(
                        6.0 + pad,
                        10.0,
                        style::text::BODY,
                        rgba(style::ink::PRIMARY, 0.92),
                        &fps_text,
                    );
                }
                config::FpsOverlay::Detailed => {
                    let mode = match self.present {
                        PresentChoice::Fifo => "vsync".to_string(),
                        p if self.cfg.fps_cap > 0 => {
                            format!("{} cap {}", p.name(), self.cfg.fps_cap)
                        }
                        p => p.name().to_string(),
                    };
                    let extra = format!(
                        "{:.2} ms  worst {:.1} ms  {mode}",
                        1000.0 / self.stats.fps.max(1.0),
                        self.stats.worst_ms
                    );
                    let extra_w = Canvas::text_width(style::text::BODY, &extra);
                    let sep_gap = 6.0;
                    let total_w = pad + fps_w + sep_gap + 1.0 + sep_gap + extra_w + pad;
                    canvas.round_rect(
                        [6.0, 6.0],
                        [total_w, 16.0],
                        style::radius::SMALL,
                        rgba(style::tone::PANEL, 0.86),
                        rgba(0, 0.0),
                        0.0,
                    );
                    let fps_x = 6.0 + pad;
                    canvas.text(
                        fps_x,
                        10.0,
                        style::text::BODY,
                        rgba(style::ink::PRIMARY, 0.92),
                        &fps_text,
                    );
                    let sep_x = fps_x + fps_w + sep_gap;
                    canvas.rect(
                        sep_x,
                        10.0,
                        style::tone::LINE,
                        8.0,
                        rgba(style::tone::EDGE, 0.9),
                    );
                    canvas.text(
                        sep_x + 1.0 + sep_gap,
                        10.0,
                        style::text::BODY,
                        rgba(style::ink::SECONDARY, 0.95),
                        &extra,
                    );
                }
            }
        }
        if let Some((done, total)) = self
            .mapinfo
            .as_ref()
            .and_then(|i| i.progress(now))
            .filter(|_| !self.in_song() && !self.startup_blocking())
        {
            draw_analysis(canvas, done, total);
        }
        if let Some(t) = self.restart_delay_progress(now).or_else(|| {
            self.cfg
                .instant_restart
                .then(|| self.retry_progress(now))
                .flatten()
        }) {
            canvas.rect(0.0, 0.0, canvas.width, 480.0, rgba(0x000000, t * 0.95));
        }
        self.draw_layers(app::overlays::DrawPass::Overlays, canvas, now);
        #[cfg(target_os = "android")]
        if self.keyboard.up {
            self.draw_typing(canvas);
        }
        if !self.ime_preedit.is_empty() {
            let room = canvas.width - 72.0;
            let text = Canvas::fit_end(10.0, room, &self.ime_preedit);
            let tw = Canvas::text_width(10.0, &text);
            let x = canvas.width / 2.0 - tw / 2.0;
            canvas.round_rect(
                [x - 10.0, 344.0],
                [tw + 20.0, 24.0],
                6.0,
                rgba(0x15151d, 0.95),
                rgba(0xFFD34D, 1.0),
                1.0,
            );
            canvas.text(x, 351.0, 10.0, rgba(0xFFD34D, 1.0), &text);
            canvas.rect(x, 363.0, tw, 1.0, rgba(0xFFD34D, 0.8));
        }
        if let Some(t) = &mut self.toast {
            let until = *t.until.get_or_insert(now + t.lasts);
            if now < until {
                let a = (until.duration_since(now).as_secs_f32() / 0.3).min(1.0);
                let rise = (1.0 - render::progress(until - t.lasts, 160.0)) * 14.0;
                let room = canvas.width - 72.0;
                let size = Canvas::fit_size(12.0, 8.0, room, &t.text);
                let text = Canvas::fit(size, room, &t.text);
                let tw = Canvas::text_width(size, &text);
                let x = canvas.width / 2.0 - tw / 2.0;
                canvas.round_rect(
                    [x - 12.0, 380.0 + rise],
                    [tw + 24.0, 28.0],
                    8.0,
                    rgba(0x000000, 0.7 * a),
                    rgba(0xffffff, 0.2 * a),
                    1.0,
                );
                canvas.text(x, 394.0 - size / 2.0 + rise, size, rgba(0xffffff, a), &text);
            } else {
                self.toast = None;
            }
        }
        self.draw_update(canvas);
        self.draw_left_session(canvas);
        if self.idle.amount() > 0.0 {
            let engine = self.audio.as_ref();
            let sounding = !self.music_paused
                && self
                    .preview
                    .sounding(engine, now, &mut self.idle.spectrum.samples);
            self.idle
                .spectrum
                .update(canvas.dt_ms, sounding, engine.map_or(48_000, |a| a.rate));
        }
        let song = self.idle_song();
        let epic = self.idle_entry().is_some_and(|e| self.select.is_epic(e));
        self.idle.draw(
            canvas,
            self.preview.has_background,
            song.as_ref().map(|(t, a)| (t.as_str(), a.as_str())),
            epic,
        );
        self.draw_drag_hover(canvas, now);
        self.draw_layers(app::overlays::DrawPass::Top, canvas, now);
        self.input_regions.clone_from(&canvas.input_regions);
        std::mem::swap(&mut self.hits, &mut canvas.hits);
        capture
    }

    fn boot_log(&self) -> Vec<String> {
        let songs = match self.scan.progress() {
            Some(found) => {
                format!("songs  scanning... {} files", found.read())
            }
            None => format!("songs  {} difficulties", self.library.len()),
        };
        let audio = self
            .audio
            .as_ref()
            .map(|a| a.description.clone())
            .unwrap_or_else(|| "none (silent)".into());
        let skin = if self.cfg.skin.is_empty() {
            "built-in"
        } else {
            &self.cfg.skin
        };
        vec![
            format!("taiko.rs {}", env!("CARGO_PKG_VERSION")),
            format!("gpu    {}", self.adapter),
            format!("audio  {audio}"),
            songs,
            format!("skin   {skin}"),
            "drums  ready".into(),
        ]
    }

    #[cfg(test)]
    fn is_due(&self) -> bool {
        let resuming = self.game().is_some_and(|game| game.resuming().is_some());
        self.preview.is_due() || resuming || self.pending_restart.is_some()
    }

    #[cfg(test)]
    fn busy(&self) -> Vec<&'static str> {
        let info_pending = self.select.info.as_ref().is_some_and(|i| {
            let i = i.lock().unwrap();
            i.len() < self.library.len() || i.iter().any(Option::is_none)
        });
        let map_loading = self.scene.loading();
        let live_pp =
            self.scene.plays_song() && self.game().is_some_and(|game| game.live_pp_busy());
        [
            ("the library scan", self.scan.is_running()),
            ("the maps' analysis", info_pending),
            ("the song preview", !self.preview.is_idle()),
            ("a map loading", map_loading),
            (
                "the editor home",
                self.scene
                    .screen_as::<EditorHome>()
                    .is_some_and(|s| s.home.is_busy()),
            ),
            ("a leaderboard", self.board_fetch.is_some()),
            ("a set's update check", self.set_check.is_some()),
            ("the loved list", self.loved_call.is_some()),
            ("the EPIC list", self.epic_call.is_busy()),
            ("the custom maps' call", self.custom_call.is_busy()),
            ("osu!.db", self.osudb_rx.is_busy()),
            ("the pp backfill", self.pp_backfill.is_busy()),
            ("the player's profile", self.me_fetch.is_busy()),
            (
                "the medals",
                self.medals
                    .as_ref()
                    .is_some_and(|v| matches!(v.state, medals::State::Loading(_))),
            ),
            ("a score's submit", !self.submits.is_empty()),
            ("the installed skins", self.skin_names_job.is_busy()),
            ("the lobby map's lookup", self.lobby_lookup.is_busy()),
            ("the folder dialog", self.folder_pick.is_busy()),
            ("the data move", self.data_move.is_some()),
            (
                "a screenshot",
                self.shot_upload.is_some()
                    || self.shot_view.as_ref().is_some_and(|v| v.rx.is_busy()),
            ),
            (
                "a map link",
                self.set_link.as_ref().is_some_and(SetLink::is_busy),
            ),
            (
                "a score link",
                self.score_link.as_ref().is_some_and(|l| l.fetch.is_busy()),
            ),
            ("the replay's music", self.replay_speed_rx.is_busy()),
            ("the live pp", live_pp),
            ("the map hashes", self.hasher.is_busy()),
            ("the selected map's pp", self.potentials.is_busy()),
            ("the pp simulator", self.sim_pp_job.is_busy()),
            ("the download browser", self.browse.is_busy()),
            (
                "the account server",
                self.mp_menu.account_request.is_some() || self.mp_menu.rooms_request.is_some(),
            ),
        ]
        .into_iter()
        .filter_map(|(name, busy)| busy.then_some(name))
        .collect()
    }

    fn preview_on_top(&self, x: f32, y: f32) -> bool {
        // The mod select and both drop-downs take every click while open; the download one is
        // drawn before the preview, so its click-away area is under it.
        self.mod_select.is_none()
            && self.settings_ui.dropdown.is_none()
            && !self.mobile_over_preview()
            && !(self.scene.previews_remote() && self.browse.menu.is_some())
            && matches!(self.hit_at(x, y), Some(hit::Hit::Preview))
    }

    fn hit_at(&self, x: f32, y: f32) -> Option<hit::Hit> {
        if mobile::active() {
            return mobile::hit_near(&self.hits, x, y);
        }
        self.hits
            .iter()
            .rev()
            .find(|h| h.contains(x, y))
            .map(|h| h.hit)
    }

    fn show_songs(&mut self) {
        self.main_menu = None;
        self.scene = SongSelect::scene();
    }

    fn goto_tab(&mut self, tab: usize) {
        let settings_from_menu = self
            .behind_settings()
            .is_some_and(|prev| prev.is_select() || prev.tab().is_some());
        match (self.scene.is_select(), tab) {
            (true, 1) => self.open_settings(),
            (true, 2) => {
                self.picking_lobby_map = false;
                self.open_multiplayer();
            }
            (_, 0) if settings_from_menu => {
                self.close_settings();
                self.show_songs();
            }
            (_, 2) if settings_from_menu => {
                self.close_settings();
                self.open_multiplayer();
            }
            (true, 3) => self.open_download(),
            (_, 3) if settings_from_menu => {
                self.close_settings();
                self.open_download();
            }
            (_, tab) if self.scene.tab().is_some_and(|own| own != tab) => match tab {
                0 => self.show_songs(),
                1 => self.open_settings(),
                2 => self.open_multiplayer(),
                3 => self.open_download(),
                _ => {}
            },
            _ => {}
        }
    }

    fn click(&mut self, hit: hit::Hit, window: Option<&Window>) {
        if let Some(h) = self.scene.screen_mut::<HudEdit>() {
            let ed = &mut h.ed;
            match hit {
                hit::Hit::HudPanel => return,
                hit::Hit::HudRow(i) => return ed.select(i),
                hit::Hit::HudToggle(i) => return ed.toggle_part(i, &mut self.cfg),
                hit::Hit::HudPreset(i) => return ed.load_preset(i, &mut self.cfg),
                hit::Hit::HudColour(colour) => return ed.set_colour(colour, &mut self.cfg),
                hit::Hit::HudButton(b) => {
                    let outcome = ed.press_button(b, &mut self.cfg);
                    return self.hud_outcome(outcome);
                }
                _ => {}
            }
        }
        use hit::Hit;
        if self.quit_asked && !matches!(hit, Hit::Key(KeyCode::KeyY | KeyCode::KeyN)) {
            return;
        }
        if self.crash_shown() && !matches!(hit, Hit::Key(KeyCode::KeyC | KeyCode::Escape)) {
            return;
        }
        if self.support_shown() && !matches!(hit, Hit::Key(KeyCode::Enter | KeyCode::Escape)) {
            return;
        }
        if self.board_scope_open && !matches!(hit, Hit::BoardScopeMenu | Hit::BoardScope(_)) {
            self.board_scope_open = false;
        }
        if !matches!(hit, Hit::LobbyChat | Hit::EventChatPanel)
            && let Some(s) = self.mp.as_mut()
        {
            s.chat_input = None;
        }
        match hit {
            hit::Hit::HudPanel
            | hit::Hit::HudRow(_)
            | hit::Hit::HudToggle(_)
            | hit::Hit::HudPreset(_)
            | hit::Hit::HudColour(_)
            | hit::Hit::HudButton(_) => {}
            Hit::LobbyChat => self.focus_lobby_chat(),
            Hit::EventChatPanel => {}
            Hit::EventChatToggle => {
                let chat = if self.scene.screen_is::<Spectate>() {
                    self.scene
                        .screen_mut::<Spectate>()
                        .map(|watch| &mut watch.chat)
                } else {
                    self.scene
                        .screen_mut::<MpWait>()
                        .filter(|wait| wait.is_event())
                        .map(|wait| &mut wait.chat)
                };
                if let (Some(chat), Some(room)) = (chat, &mut self.mp) {
                    chat.toggle(room);
                }
            }
            Hit::SkipIntro => {
                self.refresh_play_offset();
                if let Some(game) = self.play.as_deref_mut().filter(|g| g.show_intro_skip()) {
                    if self.scene.screen_is::<PlayScreen>() {
                        game.skip(sound(&self.audio), self.play_offset);
                    } else if self.scene.screen_is::<screens::mp_play::MpPlay>()
                        && let Some(s) = &mut self.mp
                    {
                        s.ask_to_skip();
                    }
                }
            }
            Hit::Key(code) => self.button_key(code, window),
            Hit::RandomClear(failed) => self.random_clear(failed),
            Hit::ClearProgress => {
                self.select.clears_open = !self.select.clears_open;
                if self.select.clears_open {
                    self.select.searching = false;
                }
                self.select.menu = None;
                self.select.lens_ui = None;
                self.select.picker = None;
            }
            Hit::ClearPanel => {}
            Hit::Tab(i) => self.goto_tab(i),
            Hit::MenuItem(i) => self.menu_click(i),
            Hit::MedalTab(tab) => {
                if let Some(view) = &mut self.medals {
                    view.set_tab(tab);
                }
            }
            Hit::MedalMystery(i) => {
                if self.medals.as_mut().is_some_and(|view| view.poke(i)) {
                    ura::report(&self.cfg, ura::Event::Curious);
                }
            }
            Hit::MenuLogo => {
                if self.menu_eggs.tap_logo() {
                    ura::report(&self.cfg, ura::Event::Logo);
                }
            }
            Hit::StrayNote => {
                if self.menu_eggs.catch_stray() {
                    ura::report(&self.cfg, ura::Event::StrayNote);
                }
            }
            Hit::Guide(action) => self.guide_action(action),
            Hit::EditorHome(act) => {
                let x = self.mouse_virtual().0;
                let out = match self.scene.screen_mut::<EditorHome>() {
                    Some(h) => h.home.click(act, x, self.audio.as_ref()),
                    _ => editor::home::Out::None,
                };
                self.home_out(out);
            }
            Hit::DiscordServer => {
                if !open_url(menu::DISCORD_INVITE) {
                    self.toast(menu::DISCORD_INVITE.into());
                }
            }
            Hit::Support => self.support = Some(support::Note::open(Instant::now())),
            Hit::Music(control) => self.music_control(control),
            Hit::MusicBar => {
                if let Some(p) = &mut self.player {
                    p.drag = Some(player::Drag::Timeline);
                }
                self.music_seek_to_pointer();
            }
            Hit::PlayerVolume => {
                if let Some(p) = &mut self.player {
                    p.drag = Some(player::Drag::Volume);
                }
                self.music_volume_to_pointer();
            }
            Hit::PlayerSearch => {
                if let Some(p) = &mut self.player {
                    p.searching = true;
                }
            }
            Hit::PlayerRow(track) => self.music_play(track),
            Hit::PlayerFavourite(track) => self.music_favourite(track),
            Hit::SelectLike => {
                if let Some(e) = self.preview_target().and_then(|i| self.library.get(i)) {
                    self.select.toggle_like(e);
                }
            }
            Hit::PpSim => self.preview.toggle_sim(),
            Hit::PpSimStep(field, dir) => {
                if let Some(sim) = &mut self.preview.sim {
                    sim.step(field, dir);
                }
            }
            Hit::PpSimField(_) => {}
            Hit::PlayerFolders => {
                if let Some(p) = &mut self.player {
                    p.folders_open = !p.folders_open;
                }
            }
            Hit::PlayerFolder(i) => {
                if let Some(p) = &mut self.player {
                    p.open_folder(i, fresh_seed());
                }
            }
            Hit::PlayerQueue(track) => {
                if let Some(p) = &mut self.player {
                    p.list.queue.push_back(track);
                    let n = p.list.queue.len();
                    self.toast(tr!("queued: {n}", "キュー: {n}", "в очереди: {n}"; [] [n]));
                }
            }
            Hit::PlayerUnqueue(row) => {
                if let Some(p) = &mut self.player {
                    p.list.queue.remove(row);
                }
            }
            Hit::PlayerDaycore => {
                if let Some(p) = &mut self.player {
                    p.toggle_daycore();
                }
            }
            Hit::PlayerRate => {
                if let Some(p) = &mut self.player {
                    p.reset_rate();
                }
            }
            Hit::PlayerKeepPitch => {
                if let Some(p) = &mut self.player {
                    p.toggle_keep_pitch();
                }
            }
            Hit::Presets => self.open_dropdown(),
            Hit::Update => self.update_now(),
            Hit::ScoreRow(k) => {
                if let Some(file) = self.leaderboard.get(k).cloned() {
                    self.open_local_score(&file);
                }
            }
            Hit::OnlineScoreRow(k) => {
                if let Some(score) = self.online_leaderboard.get(k).cloned() {
                    self.open_online_score(score);
                }
            }
            Hit::SocialToggle => self.toggle_social(),
            Hit::ChatMap(set) => self.open_chat_map(set),
            Hit::MappingInvite(session, accept) => self.answer_mapping_invite(session, accept),
            Hit::BackToSession => self.rejoin_mapping(),
            Hit::ForgetSession => self.left_mapping = None,
            Hit::ChatShot(id) => self.open_shot(id),
            Hit::ChatMedals(key) => self.social.toggle_medal_run(key),
            Hit::SendShot => {
                let row = self.social.row(self.mp.is_some());
                self.send_shot(row);
            }
            Hit::SocialPanel => {}
            Hit::TextField => self.social.typing = self.social.open,
            Hit::SocialTab(tab) => {
                self.social.set_tab(tab);
                self.social.mark_read(self.mp.is_some());
            }
            Hit::SocialRow(i) => {
                let in_lobby = self.mp.is_some();
                self.social.cursor = i;
                self.social.typing = matches!(
                    self.social.row(in_lobby),
                    social::Row::AddFriend | social::Row::Search
                );
                if matches!(
                    self.social.row(in_lobby),
                    social::Row::Friend(_) | social::Row::Lobby
                ) {
                    self.social.open_conversation();
                }
                self.social.mark_read(in_lobby);
                if self.social.row(in_lobby) == social::Row::Lobby
                    && let Some(s) = &mut self.mp
                {
                    s.chat_unread = 0;
                }
            }
            Hit::SocialBack => self.social.close_conversation(),
            Hit::SocialDeleteChat { at, from } => {
                let line = self
                    .social
                    .global
                    .iter()
                    .find(|l| l.at == at && social::name_id(&l.from) == from)
                    .cloned();
                if let Some(l) = line {
                    self.admin_op(online::AdminOp::DeleteGlobal {
                        from: l.from,
                        at: l.at,
                    });
                }
            }
            Hit::SocialAction(target, action) => {
                match self.social.find(target, self.mp.is_some()) {
                    Some(i) => {
                        self.social.cursor = i;
                        self.social_action(action);
                    }
                    None => self.toast(
                        tr!(
                            "they're not on the list any more",
                            "もうリストにいません",
                            "этого больше нет в списке"
                        )
                        .into(),
                    ),
                }
            }
            Hit::SocialNote(i) => {
                if i < self.social.notes.len() {
                    let note = self.social.notes.remove(i);
                    match note.action {
                        social::NoteAction::Chat(name) => {
                            self.open_social();
                            self.social.select_friend(&name, self.mp.is_some());
                            self.social.mark_read(self.mp.is_some());
                        }
                        social::NoteAction::Requests => {
                            self.open_social();
                            self.social.set_tab(social::Tab::Friends);
                            self.social.close_conversation();
                            let in_lobby = self.mp.is_some();
                            if let Some(r) = self
                                .social
                                .rows(in_lobby)
                                .iter()
                                .position(|r| matches!(r, social::Row::Request(_)))
                            {
                                self.social.cursor = r;
                            }
                        }
                        social::NoteAction::Global => {
                            self.open_social();
                            self.social.set_tab(social::Tab::Chat);
                            self.social.mark_read(self.mp.is_some());
                        }
                        social::NoteAction::Watch(name) => self.watch(name),
                        social::NoteAction::JoinLastMan(room) => self.join_last_man(room),
                        social::NoteAction::None => {}
                    }
                }
            }
            Hit::Kick(id) => {
                if let Some(s) = &self.mp {
                    s.client.send(net::ClientMsg::Kick(id));
                    let name = s
                        .players
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| p.name.clone())
                        .unwrap_or_default();
                    self.toast(tr!("{name} is out of the lobby", "{name} をロビーから外しました", "{name} убран из лобби"; [] [name]));
                }
            }
            Hit::LastManStrike(target) => self.last_man_strike(target),
            Hit::LastManVote(choice) => self.last_man_vote(choice),
            Hit::LastManCheer(target) => self.last_man_cheer(target, render::frame_now()),
            Hit::LastManWatch(target) => {
                if let Some(watch) = self.scene.screen_mut::<Spectate>() {
                    watch.view.focus = Some(target);
                }
            }
            Hit::LastManBanner => {
                let clock = self.event_clock.unwrap_or_else(discord::unix_now);
                match self.open_last_man_lobby(clock) {
                    Some(room) => self.join_last_man(room),
                    None => self.open_multiplayer(),
                }
            }
            Hit::LobbyDifficulty(i) => self.pick_lobby_difficulty(i),
            Hit::LobbyDifficultyMenu => self.toggle_lobby_difficulty_menu(),
            Hit::LobbyDifficultyMenuClose => {
                if let Some(s) = &mut self.mp {
                    s.difficulty_menu = None;
                }
            }
            Hit::LobbyDifficultyScroll(delta) => self.scroll_lobby_difficulty_menu(delta),
            Hit::GiveHost(id) => {
                if let Some(s) = &self.mp {
                    s.client.send(net::ClientMsg::GiveHost(id));
                    let name = s
                        .players
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| p.name.clone())
                        .unwrap_or_default();
                    self.toast(format!("{name} is the host now"));
                }
            }
            Hit::BoardTab(online) => {
                self.board_online = online;
                self.column_preview = false;
            }
            Hit::BoardScopeMenu => self.board_scope_open = !self.board_scope_open,
            Hit::BoardScope(k) => {
                let offered = BoardScope::offered(self.board_online);
                if let Some(&scope) = offered.get(usize::from(k)) {
                    self.board_scope = scope;
                    self.board_scroll = 0;
                }
                self.board_scope_open = false;
            }
            Hit::BoardScopeClose => self.board_scope_open = false,
            Hit::PreviewTab => self.column_preview = true,
            Hit::BoardPage => self.mob.flip_board(),
            Hit::RateOpen
            | Hit::RateClose
            | Hit::RateStep(_)
            | Hit::RateSet(_)
            | Hit::RateKeepPitch => self.mobile_rate(hit),
            Hit::PlayerList => {
                if let Some(p) = &mut self.player {
                    p.list_open = !p.list_open;
                }
            }
            Hit::BoardWebsite => self.open_map_website(),
            Hit::Changelog => self.changelog = Some(changelog::View::recent(false)),
            Hit::Account => match self.mp_menu.account.clone() {
                Some(name) => self.open_profile(name),
                None => self.goto_tab(2),
            },
            Hit::Overlay | Hit::Preview => {}
            Hit::Confirm(yes) => self.confirm_answer(yes),
            Hit::SplitList => {}
            Hit::ScoreVideo(k) => {
                if let Some(file) = self.leaderboard.get(k).cloned() {
                    self.open_video_editor(&file);
                }
            }
            Hit::DlSource(i) => self.browse.set_source(browse::Source::ALL[i]),
            Hit::DlMenu(0) => self.browse.toggle_menu(browse::Menu::Status),
            Hit::DlMenu(1) => self.browse.toggle_menu(browse::Menu::Sort),
            Hit::DlMenu(2) => self.browse.toggle_menu(browse::Menu::Genre),
            Hit::DlMenu(_) => self.browse.toggle_menu(browse::Menu::Language),
            Hit::DlMenuClose => self.browse.menu = None,
            Hit::DlSortDir => self.browse.flip_sort(),
            Hit::DlHideInstalled => {
                self.cfg.download_hide_installed = !self.cfg.download_hide_installed;
                self.cfg.save();
                self.browse
                    .set_hide_installed(self.cfg.download_hide_installed);
            }
            Hit::DlPlay(i) => {
                self.browse.cursor = i;
                if let Some(set) = self.browse.selected().cloned() {
                    self.play_downloaded(&set);
                }
            }
            Hit::DlCancel(i) => {
                if let Some(job) = self.downloads.get(i) {
                    job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Hit::DlRetry(i) => {
                if i < self.browse.failed_jobs.len() {
                    let (set, _) = self.browse.failed_jobs.remove(i);
                    self.start_download(set);
                }
            }
            Hit::DlDismiss(i) => {
                if i < self.browse.failed_jobs.len() {
                    self.browse.failed_jobs.remove(i);
                }
            }
            Hit::DlCategory(i) => {
                if let Some(&c) = self.browse.categories().get(i) {
                    self.browse.set_category(c);
                }
            }
            Hit::DlSort(i) => {
                if let Some(&s) = self.browse.sorts().get(i) {
                    self.browse.set_sort(s);
                }
            }
            Hit::DlGenre(i) => {
                if let Some(&g) = download::OsuGenre::ALL.get(i) {
                    self.browse.set_genre(g);
                }
            }
            Hit::DlLanguage(i) => {
                if let Some(&l) = download::OsuLanguage::ALL.get(i) {
                    self.browse.set_language(l);
                }
            }
            Hit::SettingsSection(i) => {
                self.settings_ui.binding = None;
                self.settings_ui.clear_search();
                self.settings_ui.cursor = settings::section_start(i);
            }
            Hit::SortList => self.toggle_lens(),
            Hit::Lens(item) => {
                self.select.lens_pick(item, &self.library);
                if item != ui::LensItem::Panel {
                    self.lens_changed();
                }
            }
            Hit::SongSource(i) => {
                if let Some(&source) = ui::Source::ALL.get(i) {
                    self.select.set_source(source, &self.library);
                    self.lens_changed();
                }
            }
            Hit::LensToken(token) => {
                self.select.tabs.filters.clear(token);
                self.select.refilter(&self.library);
            }
            Hit::CollectionPick => self.open_collections(),
            Hit::PickRow(i) => self.pick_collection_row(i),
            Hit::PickRowMore(i) => self.open_collection_menu(i.saturating_sub(1)),
            Hit::ChoiceRow(i) => self.pick_choice(i),
            Hit::ChoiceSearch => {}
            Hit::SongsFolder => self.browse_songs_folder(),
            Hit::SongScrollbar => {}
            Hit::DlRow(i) if self.browse.menu.is_some() => {
                let _ = i;
                self.browse.menu = None;
            }
            Hit::DlRow(i) if i == self.browse.cursor => {
                self.browse.note_interaction();
                self.download_key(KeyCode::Enter, None, window)
            }
            Hit::DlRow(i) => {
                self.browse.cursor = i;
                self.browse.note_interaction();
            }
            Hit::DlGet(i) => {
                self.browse.cursor = i;
                self.browse.note_interaction();
                self.download_key(KeyCode::Enter, None, window);
            }
            Hit::SongHeader(row) => self.click(Hit::SongRow(row), window),
            Hit::SectionHeader(s) => self.select.click_section(s, &self.library),
            Hit::ListBack => self.select.follow_selection(),
            Hit::ToMenu if self.select.to_menu => {
                self.select.searching = false;
                self.back_to_menu();
            }
            Hit::ToMenu => self.key_inner(KeyCode::Escape, false, None, Instant::now(), window),
            Hit::ModsButton => self.open_mod_select(),
            Hit::JourneyButton => self.open_journey(),
            Hit::JourneyLevel(i) => self.journey_pick_level(i),
            Hit::JourneyLevelAuto => self.journey_pick_auto(),
            Hit::JourneyLevelStep(d) => self.journey_step_level(d),
            Hit::JourneyLevelOpen => self.journey_open_level_picker(),
            Hit::JourneySave => self.journey_save_current(),
            Hit::ResultsTab(tab) => {
                if let Some(r) = self.scene.screen_mut::<ResultsScreen>() {
                    r.results.tab = Some(ui::Tab::from_index(tab));
                }
            }
            Hit::JourneyNext => {
                let failed = self
                    .scene
                    .screen_as::<ResultsScreen>()
                    .is_some_and(|r| r.results.failed);
                self.journey_next_from_results(failed);
                self.journey.autostart =
                    self.cfg.journey_flow == crate::config::JourneyFlow::Nonstop;
            }
            Hit::JourneyLogin(register) => self.journey_login(register),
            Hit::JourneyOffline => self.journey_go_offline(),
            Hit::JourneyRetry => self.journey_retry(),
            Hit::JourneySettings => self.journey_toggle_settings(),
            Hit::JourneySettingsBody => {}
            Hit::JourneySetting(row, dir) => self.journey_change_setting(row, dir),
            Hit::JourneyFocus(focus) => self.journey_set_focus(focus),
            Hit::JourneyLength(length) => self.journey_set_length(length),
            Hit::JourneyRates(rates) => self.journey_set_rates(rates),
            Hit::JourneyFlow(flow) => self.journey_set_flow(flow),
            Hit::MarathonGap(gap) => self.journey_set_gap(gap),
            Hit::MarathonRestart => self.marathon_start(),
            Hit::ModToggle(i) => {
                self.mod_select = Some(i);
                self.toggle_mod(mods::ALL[i]);
            }
            Hit::ModPreset(k) => self.apply_mod_preset(k),
            Hit::ModPresetSave => self.start_preset_naming(),
            Hit::UniverseCell(row, col) => {
                self.universe_setup = Some(mod_setup::multiverse::Setup::new(row, col));
                let dir = if self.modifiers_shift { -1 } else { 1 };
                mod_setup::multiverse::Setup::change(&mut self.cfg.universes, row, col, dir);
                self.universe_action(multiverse::Action::Changed);
            }
            Hit::UniverseCount(dir) => {
                let next = (self.cfg.multiverse_count as i32 + dir)
                    .clamp(multiverse::MIN_COUNT as i32, multiverse::COUNT as i32)
                    as usize;
                if next != self.cfg.multiverse_count {
                    self.cfg.multiverse_count = next;
                    if let Some(setup) = &mut self.universe_setup {
                        setup.row = setup.row.min(next - 1);
                    }
                    self.universe_action(multiverse::Action::Changed);
                }
            }
            Hit::ShapeshiftCell(row, col) => {
                self.shapeshift_setup = Some(mod_setup::shapeshift::Setup { row, col });
                mod_setup::shapeshift::Setup::pick(&mut self.cfg.shapeshift, row, col);
                self.shapeshift_changed();
            }
            Hit::ShapeshiftMove(dir) => {
                if let Some(setup) = &mut self.shapeshift_setup
                    && setup.move_shape(&mut self.cfg.shapeshift, dir)
                {
                    self.shapeshift_changed();
                }
            }
            Hit::TactCell(col) => {
                self.tact_setup = Some(mod_setup::tact::Setup::new(col));
                self.tact_changed(col);
            }
            Hit::CustomTab(i) => {
                if let Some(&m) = mods::customizable(self.cfg.mods).get(i) {
                    self.open_customization(m);
                }
            }
            Hit::UniversePreset(i) => {
                let action = mod_setup::multiverse::Setup::load(
                    &mut self.cfg.universes,
                    &self.cfg.universe_presets,
                    i,
                );
                self.universe_action(action);
            }
            Hit::UniversePresetDelete(i) => {
                let action =
                    mod_setup::multiverse::Setup::delete(&mut self.cfg.universe_presets, i);
                self.universe_action(action);
            }
            Hit::UpdateSet(i) => self.update_set(i),
            Hit::DeleteMaps => self.confirm_delete(),
            Hit::MoveCustomMaps => self.confirm_custom_move(),
            Hit::SongMenu(k) => {
                let action = self
                    .select
                    .menu_items(&self.library)
                    .get(k)
                    .map(|it| it.action);
                if let Some(ui::MenuAction::Love(set, loved, one)) = action {
                    let map = self.select.menu_map();
                    let version = map
                        .filter(|_| one)
                        .map(|i| self.library[i].meta.version.clone());
                    let named = self.menu_map_named(one);
                    self.select.menu = None;
                    self.ask_loved(LovedAsk::Change(set, loved, version), named);
                } else if let Some(ui::MenuAction::Epic(on, one)) = action {
                    let target = self.select.epic_target(&self.library, one);
                    let named = self.menu_map_named(one);
                    self.select.menu = None;
                    if let Some(map) = target {
                        self.ask_epic(EpicAsk::Change(map, on), named);
                    }
                } else if let Some(ui::MenuAction::Collect(whole)) = action {
                    self.start_collecting(whole);
                } else if action == Some(ui::MenuAction::UpdateSong) {
                    if let Some(i) = self.select.menu_map() {
                        self.update_set(i);
                    }
                    self.select.menu = None;
                } else if action == Some(ui::MenuAction::PreviousVersion) {
                    if let Some(i) = self.select.menu_map() {
                        self.previous_version(i);
                    }
                    self.select.menu = None;
                } else if action == Some(ui::MenuAction::Edit) {
                    let entry = self.select.menu_map();
                    self.select.menu = None;
                    if let Some(i) = entry {
                        self.open_editor(i);
                    }
                } else if action == Some(ui::MenuAction::NewDifficulty) {
                    let entry = self.select.menu_map();
                    self.select.menu = None;
                    if let Some(i) = entry {
                        self.new_difficulty(i);
                    }
                } else if action == Some(ui::MenuAction::Like) {
                    if let Some(e) = self.select.menu_map().and_then(|i| self.library.get(i)) {
                        let title = e.meta.title.clone();
                        let liked = self.select.toggle_like(e);
                        self.toast(if liked {
                            tr!("liked {title}", "{title}をお気に入りに追加", "в любимых: {title}"; [] [title])
                        } else {
                            tr!("unliked {title}", "{title}をお気に入りから削除", "убрано из любимых: {title}"; [] [title])
                        });
                    }
                    self.select.menu = None;
                } else if action == Some(ui::MenuAction::MapSkin) {
                    if let Some(e) = self.select.menu_map().and_then(|i| self.library.get(i)) {
                        let title = e.meta.title.clone();
                        let off = self.select.toggle_map_skin(e);
                        self.toast(if off {
                            tr!("{title}: your skin", "{title}: 自分のスキン", "{title}: ваш скин"; [] [title])
                        } else {
                            tr!("{title}: its own skin", "{title}: 譜面のスキン", "{title}: скин карты"; [] [title])
                        });
                    }
                    self.select.menu = None;
                } else if let Some(
                    a @ (ui::MenuAction::DeleteDifficulty | ui::MenuAction::DeleteSet),
                ) = action
                {
                    let entry = self.select.menu_map();
                    self.select.menu = None;
                    if let Some(i) = entry {
                        self.ask_delete(i, a == ui::MenuAction::DeleteSet);
                    }
                }
            }
            Hit::SongRow(row) if row == self.select.cursor() => {
                self.button_key(KeyCode::Enter, window)
            }
            Hit::SongRow(row)
                if self.select.is_song_start(row) && !self.select.in_open_song(row) =>
            {
                self.select.enter_song(row, &self.library)
            }
            Hit::SongRow(row) => self.select.set_cursor(row),
            Hit::SettingRow(i) => {
                self.settings_ui.cursor = i;
                self.settings_key(KeyCode::Enter, window);
            }
            Hit::SettingLevel(i) => {
                self.settings_ui.cursor = i;
                self.settings_level = Some(i);
                self.set_level(i);
            }
            Hit::SettingsSearch => {}
            Hit::SettingStep(i, dir) => {
                self.settings_ui.cursor = i;
                self.adjust_setting(settings::ITEMS[i].1, dir, window);
            }
            Hit::PauseItem(i) => {
                if let (true, Some(game)) = (self.scene.is_play(), self.play.as_deref_mut()) {
                    game.set_pause_cursor(i);
                }
                self.pause_key(KeyCode::Enter);
            }
            Hit::MpRow(i) => {
                self.mp_menu.cursor = i;
                if self.mp_menu.row().is_action() {
                    self.mp_menu_key(KeyCode::Enter, None);
                }
            }
        }
    }
}

const STATUS_ROUNDS: usize = 60;
const STATUS_ROUND_SECS: u64 = 45;
const VERDICT_AGAIN: Duration = Duration::from_secs(30);

const UNFOCUSED_FPS: u32 = 30;

pub(crate) const UPLOAD_BUDGET: usize = 3 << 20;

const QUIT_SLIDE_MS: f32 = 160.0;

#[derive(Clone, Debug)]
struct LiveAttempt {
    attempt: online::PlayedAttempt,
    failed: bool,
    failed_early: bool,
    in_match: bool,
}

struct RestartDelay {
    entry: usize,
    from: Option<f64>,
    to: Option<f64>,
    at: Option<Instant>,
    held: Option<keys::Chord>,
    released: Option<(Instant, f32)>,
}

const RETRY_HOLD_MS: f64 = 150.0;
type ReplayMusic = Result<(Arc<Track>, f64), String>;
const REPLAY_SPEEDS: [f64; 7] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

const SCREENSHOT: &str = "screenshot";
