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
mod frame_state;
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
mod input_state;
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
mod play_state;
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

    fn window_width(&self) -> f32 {
        render::VIRTUAL_HEIGHT * self.window_w / self.window_h.max(1.0)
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

type ReplayMusic = Result<(Arc<Track>, f64), String>;
const REPLAY_SPEEDS: [f64; 7] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

const SCREENSHOT: &str = "screenshot";
