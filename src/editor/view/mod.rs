//! The editor's screen: the playfield preview, the timeline with the notes on it, the slider
//! velocity graph, and the inspector, with the mouse and keyboard handling that goes with them.
//!
//! It's drawn in the game's virtual units like every other screen and does its own hit testing
//! (the buttons it draws are remembered for the next click), so the rest of the client only has
//! to hand it the pointer, the wheel and the keys.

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

/// The modifier keys held.
#[derive(Clone, Copy, Default)]
pub struct Keys {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

pub enum KeyResult {
    Handled,
    /// Not the editor's: the game's own keys (volume, screenshots...) get it.
    Pass,
    Exit,
}

/// Something typed into a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Bpm,
    Sv,
    /// A factor every selected green line's speed is multiplied by (several lines selected).
    SvTimes,
    Volume,
    Meter,
    Time,
    /// The sample set (cycles Auto, Normal, Soft, Drum) and the custom sample index.
    Sample,
    Index,
    /// A number of the SV tool.
    S(SF),
    /// A number of the effect clip picked.
    Fx(CF),
    /// A number of the keyframe picked.
    Key(KF),
    /// The text of the text block picked.
    FxText,
    /// A setting of Song setup.
    Meta(crate::editor::setup::Key),
    /// A line for the mapping session: chat, or a review comment at the playhead.
    Say(collab::Say),
    /// The playhead's time, typed (or pasted) to jump there.
    Playhead,
    /// The name of a group of notes on the Motion page (double-click its button).
    GroupName(usize),
}

/// The most characters free text box `f` takes.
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
    /// Typed as free text (`type_text`), not as a number.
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
    /// The playhead's time by Play: type a time to jump to.
    Clock,
    /// Copies the playhead's time, the way osu! writes it for modding.
    CopyTime,
    Resnap,
    /// A control of Timing > Snap notes to the grid.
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
    /// The snap popover.
    Snap(snap::SnapAct),
    /// The SV tool and the velocity graph.
    S(SAct),
    /// A command by name (the same ones the keys and the menus run).
    C(Cmd),
    /// The upload window.
    U(upload::UpAct),
    /// The manual.
    Man(manual::ManAct),
    /// Opens or closes the menu at this position of the bar.
    Menu(usize),
    TourNext,
    TourBack,
    TourSkip,
    /// A row of the timing window.
    Line(u64),
    /// The window's filter chip.
    TwFilter(u8),
    /// The window's scroll bar track (a press starts the drag).
    TwBar,
    /// The mapping session's panel.
    Collab(collab::CollabAct),
}

#[derive(Clone, Copy)]
enum Drag {
    None,
    Scrub,
    /// A box over the notes, in map ms (so it stays right while the view scrolls under it).
    Box {
        from: f64,
        to: f64,
        down_x: f32,
        /// The pointer has left the press by more than a click's worth.
        moved: bool,
        /// Shift: keep what was selected.
        add: bool,
        /// Where the press was: the box covers the rows (notes, fakes) between it and the pointer.
        y0: f32,
    },
    /// Timing lines picked in the strip, dragged by `anchor` (`grab` ms into it).
    StripLines {
        anchor: u64,
        grab: f64,
        down_x: f32,
        moved: bool,
    },
    /// A box over the strip of timing lines, in map ms, from a press at `y0`.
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
        /// A click (no drag) on the one fake picked in a stack picks the next one in it.
        cycle: bool,
        /// Where it was pressed (map ms).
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
    /// Middle button (or the left one, with `left_pan`): the timeline follows the pointer.
    Slide {
        from_x: f32,
        start: f64,
        /// The left button: let go where it went down, a click (the playhead goes there).
        left: bool,
    },
    /// Dragging along the whole-song bar.
    Overview,
    /// The timing window's scroll bar.
    TwScroll,
    Lines {
        anchor: u64,
    },
    /// A box dragged over the velocity graph.
    GBox {
        from: (f32, f32),
        to: (f32, f32),
    },
    /// Keys picked on the graph, dragged by key `index` of `View::k_base` (Ctrl: copies of
    /// them), pressed at `down`; `moved` once the pointer left the press.
    Key {
        index: usize,
        copy: bool,
        down: (f32, f32),
        moved: bool,
    },
    /// A box over the key graph to pick the keys in it: map ms and screen y; `add` (Shift or
    /// Ctrl) keeps the keys picked.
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
    /// A curve drawn across the graph, in map ms and the graph's unit.
    Brush {
        t0: f64,
        v0: f64,
        t1: f64,
        v1: f64,
    },
    /// The end of the picked curve being dragged (false: its start).
    Handle {
        end: bool,
    },
    /// An effect clip being drawn on a row, from and to (ms).
    FxNew {
        row: u8,
        from: f64,
        to: f64,
    },
    /// An effect clip moved by its body: how far into it it was grabbed (ms).
    FxMove {
        id: u32,
        grab: f64,
        /// Ctrl held: the first move drags copies (a click without one takes it in or out).
        copy: bool,
    },
    /// An effect clip resized by one end.
    FxEdge {
        id: u32,
        end: bool,
    },
    /// A box dragged over the clip rows to pick the clips in it: map ms and screen y.
    FxBox {
        t0: f64,
        y0: f32,
        t1: f64,
        y1: f32,
        add: bool,
    },
    /// The playfield picked up in the preview: what the drag does, where it was pressed, its
    /// X, Y, rotation and zoom then, and the moment the keys go at.
    /// With `layer`, the text or picture block picked is placed instead (`at` is then its x, y,
    /// turn and size).
    Gizmo {
        grip: gizmo::Grip,
        from: (f32, f32),
        at: (f64, f64, f64, f64),
        t: f64,
        layer: Option<u32>,
    },
    /// A point of a group's approach path, moved in the preview.
    PathPoint {
        group: usize,
        point: usize,
        /// Where the point was when the drag began (playfield units): Shift keeps it level or
        /// plumb with this.
        from: [f64; 2],
    },
    /// A before-the-hit key of a group, moved on the Motion page's graph.
    BeforeKey {
        group: usize,
        index: usize,
    },
}

/// The tools, in the order of their keys.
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
/// How far from the end of a roll or swell its tail can be grabbed, in pixels.
pub(super) const TAIL_GRAB: f32 = 7.0;
pub(super) const BIG_R: f32 = 16.0;
/// How tall the fakes' row along the bottom of the lane is (`.tko` maps).
pub(super) const FAKE_ROW: f32 = 22.0;
/// How big a fake is drawn in its row, against a note.
pub(super) const FAKE_SCALE: f32 = 0.6;
pub(super) const DON: u32 = 0xEB452C;
pub(super) const KAT: u32 = 0x438EAD;
pub(super) const ROLL: u32 = 0xFCB806;
pub(super) const SWELL: u32 = 0xF58A2A;
pub(super) const RED_LINE: u32 = 0xE2463C;
pub(super) const GREEN_LINE: u32 = 0x4FD16B;

/// Where the pieces of the screen go.
#[derive(Clone, Copy, Default)]
pub struct Layout {
    pub menu: [f32; 4],
    pub modes: [f32; 4],
    pub preview: [f32; 4],
    /// The panel beside the preview that belongs to the mode.
    pub inspector: [f32; 4],
    /// The notes' lane (the ruler is its top strip); the tool palette sits left of it.
    pub timeline: [f32; 4],
    pub palette: [f32; 4],
    pub graph: [f32; 4],
    /// The node canvas and the strip above it, which take the timeline's place on the Nodes page.
    pub nodes: [f32; 4],
    pub strip: [f32; 4],
    /// The whole song, small, under everything: where you are and where the notes are.
    pub overview: [f32; 4],
    pub status: [f32; 4],
    /// The F6 timing window (empty while it is closed).
    pub window: [f32; 4],
}

/// How much music is cut out with the metronome's clicks in it at a time (ms of the track).
pub(super) const METRONOME_BAKE_MS: f64 = 45_000.0;
/// The colour of effect marks (.tko).
pub(super) const MARK_COL: u32 = 0xB36BFF;
/// The preview point's mark (where song select plays the song from).
pub(super) const PREVIEW_COL: u32 = 0x5FD38A;
/// How tall the ruler across the top of the timeline is.
pub(super) const RULER: f32 = 14.0;

impl Layout {
    pub fn new(w: f32, mode: Mode, windowed: bool) -> Layout {
        let ph = 158.0;
        let pw = ph * 16.0 / 9.0;
        let top = 44.0;
        let low = top + ph + 6.0;
        // The velocity graph is the thing Timing mode is about, so it gets the room; in Effects
        // the rows of clips (or the keyframe graph) do.
        let (tl_h, gap) = if mode == Mode::Timing || mode == Mode::Effects {
            (96.0, 4.0)
        } else {
            (146.0, 4.0)
        };
        let graph_y = low + tl_h + gap;
        let graph_h = 430.0 - graph_y;
        if windowed {
            // The window takes the preview, the panel and the graph; the timeline stays under it.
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

/// What an open modal question is asking.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Modal {
    /// Leaving with unsaved changes.
    Leave,
    /// Sending the map to taiko.rs.
    Upload,
    /// The manual.
    Manual,
    /// File > Song setup.
    Setup,
    /// Timing > Snap notes to the grid.
    Resnap,
    /// A picture dropped on the editor: make it the background?
    Background,
}

pub struct View {
    pub ed: Editor,
    /// The mapping session the chart is edited in, if any (none while editing alone).
    pub collab: Option<Box<super::collab::session::Session>>,
    /// The session's connection, and how to connect again when it drops.
    pub link: Option<taiko_proto::mapping::Link>,
    pub relink: Option<collab::Relink>,
    /// The server runs mapping sessions and we're logged in to it (set by the screen): the
    /// editor offers to start one.
    pub sessions: bool,
    /// Starting a session was asked for (the screen takes it).
    session_wanted: Option<taiko_proto::mapping::Mode>,
    /// The session window under the menu bar's "Mapping session" button is open: the kinds of
    /// session to start, or in a session its panel (people, chat, comments).
    picking_mode: bool,
    /// The session chat lines read (`Session::heard` when the chat was last in sight).
    chat_seen: u64,
    /// The last chat line from someone else that came while the chat was out of sight: who
    /// said it, what, and when it came. It shows under the session's button for a while.
    chat_popup: Option<(u32, String, Instant)>,
    /// A chat line came that wasn't in sight: the screen plays the message chime once.
    chat_ping: bool,
    /// Saves the mapper asked for since the screen last looked, for a secret medal.
    saves: u32,
    /// The last of our edits the session's server refused: why, and when. The timeline says so
    /// in plain sight for a while, not only in the status line.
    refused: Option<(String, Instant)>,
    /// When we last asked the host in the chat for something to map (asked once a while only).
    asked_host_at: Option<Instant>,
    /// The session we were in when the editor was left (not kicked, not ended): the game offers
    /// to go back to it.
    left_session: Option<collab::LeftSession>,
    /// The kind of session picked in that window.
    session_pick: taiko_proto::mapping::Mode,
    /// Where the session window was drawn last (clicks on it stay in it).
    session_win: [f32; 4],
    /// Where the session panel's tips start in `tips`: over the panel, only those show.
    panel_tips_from: usize,
    /// How far the session panel's list is scrolled.
    panel_scroll: f32,
    /// The host's list of mappers open under a button, to give that thing to one of them.
    give_pick: Option<collab::GivePick>,
    /// A button of the session panel that asks for a second click, clicked once, and when.
    armed: Option<(collab::Armed, Instant)>,
    /// The library entry being edited (its music is the track).
    pub entry: usize,
    pub track: Option<Arc<Track>>,
    track_rx: Option<Receiver<TrackResult>>,
    /// The music's waveform under the notes, and one being made for a newly loaded track.
    wave: Option<Arc<super::wave::Wave>>,
    wave_rx: Option<Receiver<super::wave::Wave>>,
    pub wave_on: bool,
    /// Clicks on the beats of the red lines while the song plays (Timing mode).
    pub metronome: bool,
    /// Map ms up to which the clicks are baked into the music playing, when they are.
    met_until: Option<f64>,
    /// A left drag over empty timeline pans it (View > Left drag pans); a box is Ctrl+drag.
    pub left_pan: bool,
    /// Sample rate the engine plays at, to know how long the track is.
    audio_rate: f64,
    pub rate: u32,
    pub want_rate: Option<f64>,
    /// Play was pressed while the music was still loading (at a new speed): it starts once the
    /// track is there.
    play_when_loaded: bool,
    /// A file for the game to show in the file manager: the map (File > Open song folder), or
    /// what was exported.
    show: Option<std::path::PathBuf>,
    /// A save moved the map's file to a new name (from, to), for the game's list to follow.
    renamed: Option<(std::path::PathBuf, std::path::PathBuf)>,
    /// An export on its way: the file it wrote.
    export_rx: Option<Receiver<Result<std::path::PathBuf, String>>>,
    /// A picture dropped on the editor, waiting for the answer to "make it the background?".
    bg_ask: Option<std::path::PathBuf>,
    /// The file dialog of File > Background picture on its way.
    bg_pick: Option<background::Pick>,
    game: Option<Box<Play>>,
    game_err: Option<String>,
    /// The chart changed at this moment and the preview hasn't caught up.
    stale: Option<Instant>,
    /// Only others changed it (a mapping session): their drags come in many times a second,
    /// so the preview catches up every so often, as during a drag of ours.
    stale_remote: bool,
    /// Map ms the preview was last set to.
    shown: f64,
    playing: Option<(Instant, f64)>,
    last_played: f64,
    /// The playhead was moved while the song plays: the music is to follow it there.
    reseek: bool,
    /// When the music last jumped (a drag on the ruler doesn't restart it every frame).
    sought: Instant,
    /// Left edge of the timeline (ms) and how many ms one unit of width holds.
    pub view_start: f64,
    pub ms_per_px: f64,
    drag: Drag,
    buttons: Vec<([f32; 4], Btn)>,
    pub layout: Layout,
    pub status: String,
    pub sel_line: Option<u64>,
    typing: Option<(Field, String)>,
    /// A text block's words just opened for typing: the first key replaces them all.
    typing_fresh: bool,
    /// The caret and selection in the free text being typed (`typing`), as the game's other
    /// text boxes have them: arrows, Home/End, Ctrl+A, copy, cut and paste.
    text_edit: Option<(Field, crate::text_input::TextInput)>,
    /// Song setup's star rating, as of a history revision.
    setup_stars: Option<(u64, Option<f64>)>,
    /// A test play asked for: from this map time, or (None) from the start.
    want_test: Option<Option<f64>>,
    /// A new difficulty of the set asked for from the File menu: with this one's notes (true)
    /// or empty, keeping the timing (false). The screen makes it and opens it.
    want_new_diff: Option<bool>,
    /// Another difficulty of the set to open: the upload window put the open file back to
    /// what was approved, and its changes are in this one now.
    want_open: Option<(std::path::PathBuf, Option<String>)>,
    mouse: (f32, f32),
    pub width: f32,
    /// What the middle of the screen is for.
    pub mode: Mode,
    /// Gimmicks mode: 0 structures, 1 generate SV. Effects mode: 2 keyframes, 3 nodes.
    g_page: u8,
    g_tool: GimmickTool,
    /// A gimmick was applied as a preview and can still be cancelled.
    g_pending: bool,
    /// Keyframe page: editing the playfield's tracks (else a group's), which property, which key.
    k_field: bool,
    k_group: usize,
    k_prop: usize,
    k_sel: Option<usize>,
    /// Several keys picked on the graph (indices into the track, `k_sel` among them): they
    /// move, copy, ease and delete together. Ignored when it doesn't hold `k_sel`.
    k_many: Vec<usize>,
    /// The track as it was when a drag of keys began, and the keys dragged in it: every step
    /// of the drag is laid out from them.
    k_base: Vec<crate::tko::track::Key>,
    k_base_picked: Vec<usize>,
    /// A key pressed that a click (no drag) takes in or out (Ctrl) or picks alone.
    k_click: Option<usize>,
    /// The effect clip picked.
    fx_sel: Option<u32>,
    /// The shelf effect a drag on an empty row draws, picked on the shelf.
    fx_armed: Option<usize>,
    /// The shelf's open tab.
    fx_tab: crate::editor::clips::Shelf,
    /// Every clip picked (with `fx_sel`, the one whose settings show).
    fx_many: Vec<u32>,
    /// The first clip row shown (the rows scroll).
    fx_top: u8,
    /// How far the clips page of the panel is scrolled (units), when it is taller than the panel,
    /// and the clip it was scrolled for (another one starts at the top).
    fx_scroll: f32,
    fx_scroll_for: Option<u32>,
    /// How far it can scroll, as last drawn (0: it fits).
    fx_page_most: f32,
    /// The open "what it moves" menu and the button it hangs from.
    fx_drop: Option<(u8, [f32; 4])>,
    /// The snap popover, when open.
    snap_pop: Option<snap::Pop>,
    /// Where the toolbar draws its Snap control (the popover hangs under it).
    snap_anchor: [f32; 4],
    /// The mapper's own snap presets.
    pub snap_presets: Vec<crate::editor::snaps::SnapPreset>,
    /// The preset in use (an index into `snap_presets`); `None` is the built-in "All".
    pub snap_active: Option<usize>,
    /// The presets or the choice changed: the game saves them to the config.
    pub snap_dirty: bool,
    /// The clips being moved and where they were: id, start, end, row.
    fx_orig: Vec<(u32, f64, f64, u8)>,
    /// A press on a clip already picked with others: picks it alone if it isn't dragged.
    fx_click: Option<u32>,
    /// The settings of a text or picture block edit its pose at its end.
    fx_end: bool,
    /// The group whose approach path the Motion page shapes.
    m_group: Option<usize>,
    /// A group's path and keyframes, copied to give other notes.
    m_copied: Option<crate::editor::motion::Motion>,
    /// The last press in the preview while shaping a path, for the double click that adds a
    /// point.
    m_click: Option<(Instant, (f32, f32))>,
    /// The group button last pressed on the Motion page, and when: pressed again soon, its name
    /// is typed.
    m_pick_at: Option<(Instant, usize)>,
    /// The Motion page's tab: 0 the path, 1 before the hit.
    m_tab: u8,
    /// The property the before-the-hit graph shows (in `motion::GRAPH_PROPS`).
    m_prop: usize,
    /// Where that graph was drawn last.
    m_graph: [f32; 4],
    /// The key picked on the before-the-hit graph (in the track it shows).
    m_key: Option<usize>,
    /// How far the Motion page is scrolled, the most it can be, and the tab it is for.
    m_scroll: f32,
    m_page_most: f32,
    m_scroll_tab: u8,
    /// The first moving group the one-line row of groups shows, the group it was last kept in
    /// sight for, and where the row was drawn (for the wheel).
    m_first: usize,
    m_first_for: Option<usize>,
    m_strip: [f32; 4],
    /// How many groups that row shows, the most an arrow pages by.
    m_strip_shown: usize,
    /// Keys copied with Ctrl+C on the key graph, for Ctrl+V.
    k_copied: Option<Vec<crate::tko::track::Key>>,
    /// The time stamp put on the clipboard when notes were last copied or cut: while the
    /// clipboard still holds it, Ctrl+V pastes those notes instead of jumping to the time.
    copied_stamp: Option<String>,
    /// Effects being recorded live (keys 1..9): the shelf effect and where it started.
    fx_live: Vec<(usize, f64)>,
    k_ease: crate::tko::track::Ease,
    /// The graph's value range while a key is being dragged, so it doesn't rescale under the pointer.
    k_frozen: Option<(f64, f64)>,
    /// Nodes page: the selected node, the canvas's pan and zoom, the palette's category.
    n_sel: Option<u32>,
    n_pan: (f32, f32),
    n_zoom: f32,
    n_cat: usize,
    /// A dropdown over the node canvas (targets, recipes), and which group it lists.
    n_pick: Option<nodes::Pick>,
    n_pick_group: usize,
    /// A number being typed into parameter `.0` of the selected node.
    n_typing: Option<(usize, String)>,
    /// Which group of playfield properties the Keyframes page lists.
    k_tab: usize,
    /// Nodes page: the clip preset last given.
    n_clip: usize,
    /// The menu bar's open menu.
    menu: Option<usize>,
    /// A question that has to be answered before anything else.
    modal: Option<Modal>,
    /// The upload window's state.
    pub(crate) upload: upload::UploadUi,
    /// The manual's chapter and scroll.
    manual: manual::ManualUi,
    /// The game's token, when logged in to taiko.rs (set by the screen).
    pub account: Option<String>,
    /// Set when the editor should close (the screen asks `take_exit`).
    exit: bool,
    /// The shortcut sheet is open.
    sheet: bool,
    /// The F6 timing window is open: which lines it lists (0 all, 1 red, 2 green), how far down it
    /// is scrolled, the selection it last scrolled to and its scroll bar's track.
    tw: bool,
    tw_filter: u8,
    tw_scroll: usize,
    tw_seen: Option<u64>,
    tw_bar: [f32; 4],
    /// The step of the tour being shown.
    tour: Option<usize>,
    /// The tour was finished or skipped for good (the screen saves that once).
    tour_ended: bool,
    /// What the pointer is over, for tooltips: (area, text), rebuilt every frame.
    tips: Vec<([f32; 4], String)>,
    /// When the pointer last moved.
    moved_at: Instant,
    /// Buttons before this index sit under the overlay on top and don't take clicks.
    modal_from: usize,
    /// A roll or swell whose start was clicked and whose end is still to be.
    roll_start: Option<f64>,
    /// The last click on a note, for double clicks.
    last_click: Option<(Instant, u64)>,
    /// The last click on empty graph, for the double click that adds a line.
    g_click: Option<(Instant, (f32, f32))>,
    /// Where the press that started dragging graph dots was, to tell a click from a drag.
    g_down: (f32, f32),
    revert_armed: bool,
    /// The last status message drawn and when it appeared (it gives way to the hint after a while).
    status_seen: String,
    status_at: Instant,
    /// Where the open sheet or list sits, so a click outside it can close it.
    overlay_rect: [f32; 4],
    /// Timing > Snap notes to the grid: its options, and what they would do (worked out for a
    /// chart revision, options and selection).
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
    /// Timing lines selected besides `sel_line` (see `selected_lines`).
    pub(crate) sel_extra: std::collections::BTreeSet<u64>,
    /// What the selected lines were (id, time, velocity) when a drag of them began.
    line_origin: Vec<(u64, f64, f64)>,
    /// The graph's range, held still while its dots are dragged.
    g_frozen: Option<(f64, f64)>,
    /// The modifier keys as of the last pointer event, for the scrolling that carries on without
    /// one.
    held: Keys,
    /// The SV tool of the Timing panel and the velocity graph.
    svt: curves::SvtUi,
    /// The last `update`, for how long the view scrolls at an edge.
    last_tick: Option<Instant>,
    /// Where a wheel seek is gliding the playhead to, and the view with it (as in osu!, the
    /// wheel doesn't jump). Anything else done first lands it there (`land_seek`).
    seek_to: Option<f64>,
    view_to: Option<f64>,
    glide_tick: Option<Instant>,
    /// Where the last wheel notch sent the playhead while playing, and when: the next notch
    /// goes on from there, not from where playback has got to since (`wheel_base`).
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

/// A map time as osu! writes it for modding (`01:23:456 - `), to paste where mappers talk.
pub(super) fn time_stamp(ms: f64) -> String {
    format!("{} - ", crate::editor::collab::session::stamp(ms))
}

/// A time typed or pasted to jump to (ms): osu!'s `01:23:456` (as copied for modding, notes
/// and all after it), `1:23.456` or `1:23` as shown by Play, or plain milliseconds (`83456`).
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

/// The tips `parts` as lines that fit in `max_w` at `size`: as many tips to a line as fit, three
/// spaces apart, so a narrow preview breaks them between tips instead of cutting them short.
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

/// Tips along the bottom of the preview `r`, broken into lines that fit (see `hint_lines`).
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

    /// The map file to show in its folder, once asked for.
    pub fn take_folder_request(&mut self) -> Option<std::path::PathBuf> {
        self.show.take()
    }

    /// The map's file a save renamed (from, to), once.
    pub fn take_renamed(&mut self) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
        self.renamed.take()
    }

    /// A test play asked for (F5): where to start (None: the start).
    pub fn take_test_play(&mut self) -> Option<Option<f64>> {
        self.want_test.take()
    }

    /// A new difficulty asked for from the File menu: with this one's notes (true) or empty
    /// (false). The chart was saved first, so the file holds what is on screen.
    pub fn take_new_difficulty(&mut self) -> Option<bool> {
        self.want_new_diff.take()
    }

    /// Another difficulty of the set to open instead of this one, and what to tell there.
    pub fn take_open(&mut self) -> Option<(std::path::PathBuf, Option<String>)> {
        self.want_open.take()
    }

    /// The session the editor was left in, once (see `left_session`).
    pub fn take_left_session(&mut self) -> Option<collab::LeftSession> {
        self.left_session.take()
    }

    /// A chat line came out of sight since the last call: the chime is due.
    pub fn take_chat_ping(&mut self) -> bool {
        std::mem::take(&mut self.chat_ping)
    }

    /// The saves asked for since the last call (`ura::Event::MapSave`).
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
