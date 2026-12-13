use std::sync::Arc;
use std::time::Instant;

use winit::keyboard::KeyCode;

use super::super::cmd::Cmd;
use super::super::lines::TAct;
use super::super::pointer::wheel_base;
use super::super::resnap::RsAct;
use super::super::strip::STRIP;
use super::super::{Btn, Drag, KeyResult, Keys, Modal, NOTE_R, RULER, View};
use super::{click, click_t, crowd, ctrl, draw, key, lane_y, press, shift, view};
use crate::audio::Track;
use crate::editor::chart::Taiko;
use crate::editor::state::{Editor, Tool};
use crate::editor::timing;
use crate::hit::Canvas;

#[test]
fn notes_ring_at_their_lines_volume_as_soon_as_it_changes() {
    let mut v = view();
    let at = v.ed.chart.objects[0].time;
    let line = timing::active_at(&v.ed.chart.timing, at).unwrap().id;
    let volume_now = |v: &View| {
        let hits = v.hits_between(at - 1.0, at);
        assert!(!hits.is_empty());
        hits[0].1
    };
    v.ed.edit_timing(line, |p| p.volume = 30, false).unwrap();
    assert_eq!(volume_now(&v), 0.3);
    // While playing, with no rebuild of the preview in between.
    v.ed.edit_timing(line, |p| p.volume = 80, false).unwrap();
    assert_eq!(volume_now(&v), 0.8);
    // The game plays a silent line at osu!'s lowest, 5%.
    v.ed.edit_timing(line, |p| p.volume = 0, false).unwrap();
    assert_eq!(volume_now(&v), 0.05);
}

#[test]
fn play_waits_for_the_music_at_a_new_speed() {
    let mut v = view();
    let old = Arc::new(Track {
        samples: vec![0.0; 96_000],
        rate: 1.0,
        stream: None,
    });
    v.track = Some(old);
    v.set_rate(50, None);
    // The old track would play twice as far in, at full speed.
    v.toggle_play(None);
    assert!(v.playing.is_none());
    assert!(v.play_when_loaded, "{}", v.status);
    // Pressed again while it loads: called off.
    v.toggle_play(None);
    assert!(!v.play_when_loaded);
    v.toggle_play(None);
    let (tx, rx) = std::sync::mpsc::channel();
    assert_eq!(v.take_rate_request(), Some(0.5));
    v.set_track_loader(rx, 48000.0);
    assert!(v.track_loading());
    tx.send(Ok(Arc::new(Track {
        samples: vec![0.0; 192_000],
        rate: 0.5,
        stream: None,
    })))
    .unwrap();
    v.update(Instant::now(), None);
    assert!(!v.track_loading());
    assert!(!v.play_when_loaded, "it tried to play once the track came");
    assert_eq!(v.track.as_ref().map(|t| t.rate), Some(0.5));
}

#[test]
fn scrubbing_the_ruler_keeps_the_view_still() {
    let mut v = view();
    draw(&mut v);
    let [x, y, w, _] = v.layout.timeline;
    let ruler = y + 3.0;
    let k = Keys::default();
    let start = v.view_start;
    // Pressed near the right end and nudged along: the view stays, the time follows the
    // pointer.
    let at = x + w * 0.98;
    v.mouse_down(at, ruler, k, None);
    for i in 0..20 {
        v.mouse_move(at + i as f32 * 0.2, ruler, k);
    }
    assert_eq!(v.view_start, start);
    assert!((v.ed.time - v.t_at(at + 19.0 * 0.2)).abs() <= 1.0);
    // Playing, anywhere right of where the playhead sits, it used to run off too.
    v.mouse_up(at, ruler, k);
    v.playing = Some((Instant::now(), v.ed.time));
    let at = x + w * 0.7;
    v.mouse_down(at, ruler, k, None);
    let start = v.view_start;
    for i in 0..20 {
        v.update(Instant::now(), None);
        v.mouse_move(at + i as f32 * 0.2, ruler, k);
    }
    assert_eq!(v.view_start, start);
    assert!(v.ed.time <= v.view_end());
}

#[test]
fn scrubbing_past_an_edge_scrolls_at_a_steady_pace() {
    let mut v = view();
    draw(&mut v);
    let [x, y, w, _] = v.layout.timeline;
    let ruler = y + 3.0;
    let k = Keys::default();
    let span = w as f64 * v.ms_per_px;
    v.view_start = 5000.0;
    v.mouse_down(x + w * 0.5, ruler, k, None);
    // Held past the right end: the view moves on, the playhead with it at the edge.
    v.mouse_move(x + w + 40.0, ruler, k);
    let mut now = Instant::now();
    v.update(now, None);
    let start = v.view_start;
    for _ in 0..10 {
        now += std::time::Duration::from_millis(100);
        v.update(now, None);
    }
    let moved = v.view_start - start;
    assert!(moved > 0.0, "it scrolls on");
    assert!(
        moved <= span * 1.6,
        "about a view a second at most, not the whole song"
    );
    assert!(
        (v.ed.time - v.t_at(x + w)).abs() <= 1.0,
        "the playhead stays at the edge"
    );
    // Dragged far off to the left (onto another monitor): back, at the same steady pace,
    // and the playhead stays on the timeline.
    v.mouse_move(x - 3000.0, ruler, k);
    let start = v.view_start;
    for _ in 0..10 {
        now += std::time::Duration::from_millis(100);
        v.update(now, None);
    }
    let back = start - v.view_start;
    assert!(back > 0.0 && back <= span * 1.6);
    assert!((v.ed.time - v.view_start.max(0.0)).abs() <= 1.0);
    // Let go: it stops.
    v.mouse_up(x - 3000.0, ruler, k);
    let stop = v.view_start;
    now += std::time::Duration::from_millis(100);
    v.update(now, None);
    assert_eq!(v.view_start, stop);
}

#[test]
fn the_screen_draws_with_and_without_a_preview() {
    let mut v = view();
    let c = draw(&mut v);
    assert!(!c.shapes.is_empty());
    assert!(v.game.is_some(), "{:?}", v.game_err);
    // A chart with no notes has nothing to preview, and says why.
    v.ed.select_all();
    v.ed.delete_selected();
    v.mark_stale();
    draw(&mut v);
    assert!(v.game.is_none() && v.game_err.is_some());
}

#[test]
fn a_click_on_the_timeline_places_with_the_tool_on_the_snapped_ms() {
    let mut v = view();
    draw(&mut v);
    v.ed.tool = Tool::Note;
    v.ed.kat = true;
    // 1/4 of 500 ms = 125: x for t = 3130 snaps to 3125.
    let x = v.x_of(3130.0);
    let y = lane_y(&v);
    click(&mut v, x, y);
    assert!(
        v.ed.chart
            .objects
            .iter()
            .any(|o| o.time == 3125.0 && o.taiko() == Taiko::Kat)
    );
    // A drag with the roll tool makes a roll of that length.
    v.ed.tool = Tool::Roll;
    let (a, b) = (v.x_of(5000.0), v.x_of(5500.0));
    let y = lane_y(&v);
    v.mouse_down(a, y, Keys::default(), None);
    v.mouse_move(b, y, Keys::default());
    v.mouse_up(b, y, Keys::default());
    let roll =
        v.ed.chart
            .objects
            .iter()
            .find(|o| o.time == 5000.0)
            .unwrap();
    assert_eq!(v.ed.end_of(roll), 5500.0);
}

#[test]
fn dragging_a_selected_note_moves_it_as_one_undo() {
    let mut v = view();
    draw(&mut v);
    let y = lane_y(&v);
    let (a, b) = (v.x_of(1000.0), v.x_of(1250.0));
    v.mouse_down(a, y, Keys::default(), None);
    for step in 1..=5 {
        v.mouse_move(a + (b - a) * step as f32 / 5.0, y, Keys::default());
    }
    v.mouse_up(b, y, Keys::default());
    assert!(v.ed.chart.objects.iter().any(|o| o.time == 1250.0));
    assert!(v.ed.undo());
    assert!(v.ed.chart.objects.iter().any(|o| o.time == 1000.0));
}

#[test]
fn a_box_selects_what_it_covers_and_a_plain_click_moves_the_playhead() {
    let mut v = view();
    draw(&mut v);
    v.ed.tool = Tool::Select;
    let y = lane_y(&v);
    let xx = v.x_of(800.0);
    v.mouse_down(xx, y, Keys::default(), None);
    v.mouse_move(v.x_of(2100.0), y, Keys::default());
    v.mouse_up(v.x_of(2100.0), y, Keys::default());
    assert_eq!(v.ed.selection.len(), 3);
    let x = v.x_of(3000.0);
    click(&mut v, x, y);
    assert!(v.ed.selection.is_empty());
    assert_eq!(v.ed.time, 3000.0);
}

#[test]
fn a_box_can_start_between_crowded_notes_and_a_press_on_a_circle_grabs_it() {
    let mut v = view();
    crowd(&mut v, 6000.0, 7000.0);
    draw(&mut v);
    v.ed.tool = Tool::Select;
    let before = v.ed.chart.objects.len();
    // Above the circles of the crowd, the lane is empty: a drag there boxes the notes.
    let above = v.lane_cy() - NOTE_R - 8.0;
    let (a, b) = (v.x_of(6190.0), v.x_of(6410.0));
    v.mouse_down(a, above, Keys::default(), None);
    v.mouse_move(b, above, Keys::default());
    draw(&mut v);
    v.mouse_up(b, above, Keys::default());
    assert_eq!(v.ed.chart.objects.len(), before);
    assert_eq!(v.ed.selection.len(), 6, "190..=410 holds 200, 240 ... 400");
    // On a circle the same drag moves the note instead.
    v.ed.select_none();
    let y = v.lane_cy();
    let x = v.x_of(6000.0);
    assert!(v.object_at_point(x, y).is_some());
    assert!(v.object_at_point(x, above).is_none());
    v.mouse_down(x, y, Keys::default(), None);
    assert!(matches!(v.drag, Drag::Move { .. }));
    v.mouse_up(x, y, Keys::default());
}

#[test]
fn a_box_dragged_past_the_edge_scrolls_and_keeps_growing() {
    let mut v = view();
    crowd(&mut v, 9000.0, 14_000.0);
    draw(&mut v);
    v.ed.tool = Tool::Select;
    let above = v.lane_cy() - NOTE_R - 8.0;
    let start = v.x_of(7000.0);
    v.mouse_down(start, above, Keys::default(), None);
    // The pointer goes to the right end of the timeline and stays there.
    let edge = v.layout.timeline[0] + v.layout.timeline[2] - 2.0;
    v.mouse_move(edge, above, Keys::default());
    let t0 = Instant::now();
    let seen = v.view_start;
    for i in 0..40 {
        v.update(t0 + std::time::Duration::from_millis(50 * i), None);
    }
    assert!(v.view_end() > 14_000.0, "scrolled to {}", v.view_start);
    assert!(v.view_start > seen);
    v.mouse_up(edge, above, Keys::default());
    assert!(v.ed.selection.len() > 100, "got {}", v.ed.selection.len());
    // Letting go ends the scrolling.
    let at = v.view_start;
    v.update(t0 + std::time::Duration::from_secs(5), None);
    assert_eq!(v.view_start, at);
}

/// Discord idea: boxing a long stretch crawled at one steady pace. Past the edge the box
/// now scrolls faster the further out the pointer is, and stays slow right at the border.
#[test]
fn a_box_scrolls_faster_the_further_past_the_edge() {
    let mut v = view();
    crowd(&mut v, 2000.0, 200_000.0);
    draw(&mut v);
    v.ed.tool = Tool::Select;
    let above = v.lane_cy() - NOTE_R - 8.0;
    let [l, _, w, _] = v.layout.timeline;
    let span = w as f64 * v.ms_per_px;
    // How many views a second the box scrolls with the pointer at `x`.
    let pace = |v: &mut View, x: f32| {
        v.view_start = 5000.0;
        v.mouse_down(v.x_of(6000.0), above, Keys::default(), None);
        v.mouse_move(x, above, Keys::default());
        let t0 = Instant::now();
        v.update(t0, None);
        let start = v.view_start;
        for i in 1..=10 {
            v.update(t0 + std::time::Duration::from_millis(50 * i), None);
        }
        let views = (v.view_start - start) / span / 0.5;
        v.mouse_up(x, above, Keys::default());
        views
    };
    let border = pace(&mut v, l + w - 4.0);
    let far = pace(&mut v, l + w + 120.0);
    assert!(
        border > 0.0 && border <= 1.0,
        "slow at the border: {border}"
    );
    assert!(far >= 8.0, "fast well past the edge: {far} views a second");
    let left = pace(&mut v, l - 120.0);
    assert!(left < 0.0, "back to the start: {left}");
}

#[test]
fn ctrl_drag_boxes_with_any_tool_instead_of_placing_a_note() {
    let mut v = view();
    draw(&mut v);
    v.ed.tool = Tool::Note;
    let before = v.ed.chart.objects.len();
    let ctrl = Keys {
        ctrl: true,
        ..Keys::default()
    };
    let y = v.lane_cy();
    let (a, b) = (v.x_of(800.0), v.x_of(2100.0));
    v.mouse_down(a, y, ctrl, None);
    v.mouse_move(b, y, ctrl);
    v.mouse_up(b, y, ctrl);
    assert_eq!(v.ed.chart.objects.len(), before);
    assert_eq!(v.ed.selection.len(), 3);
}

#[test]
fn keys_step_the_playhead_change_the_snap_and_ask_before_leaving_unsaved_work() {
    let mut v = view();
    let shift = Keys {
        shift: true,
        ..Keys::default()
    };
    v.ed.time = 1000.0;
    v.key(KeyCode::ArrowRight, false, Keys::default(), None);
    assert_eq!(v.ed.time, 1125.0);
    // Shift takes four snap steps at once.
    v.key(KeyCode::ArrowRight, false, shift, None);
    assert_eq!(v.ed.time, 1625.0);
    v.key(KeyCode::Digit5, false, shift, None);
    assert_eq!(v.ed.snap, 5);
    // Up and Down go between timing lines, not snaps.
    v.ed.time = 0.0;
    v.key(KeyCode::ArrowDown, false, Keys::default(), None);
    assert!(v.ed.time > 0.0, "the next line");
    // Make a change and try to leave.
    v.ed.place_hit(3000.0, false);
    assert!(v.ed.modified());
    // The first Esc only lets go of the placed note's selection.
    v.key(KeyCode::Escape, false, Keys::default(), None);
    assert!(v.ed.selection.is_empty() && v.modal.is_none());
    assert!(matches!(
        v.key(KeyCode::Escape, false, Keys::default(), None),
        KeyResult::Handled
    ));
    assert_eq!(v.modal, Some(Modal::Leave));
    // Esc on the question keeps editing; the answer to leave anyway leaves.
    v.key(KeyCode::Escape, false, Keys::default(), None);
    assert!(v.modal.is_none() && !v.exit);
    v.key(KeyCode::Escape, false, Keys::default(), None);
    press(&mut v, Btn::C(Cmd::LeaveDiscard));
    assert!(v.take_exit());
    // Saving first also leaves.
    let mut w = view();
    w.ed.place_hit(3000.0, false);
    w.ed.select_none();
    w.key(KeyCode::Escape, false, Keys::default(), None);
    press(&mut w, Btn::C(Cmd::LeaveSave));
    assert!(w.take_exit() && !w.ed.modified(), "{}", w.status);
    // A clean map leaves at once.
    let mut z = view();
    assert!(matches!(
        z.key(KeyCode::Escape, false, Keys::default(), None),
        KeyResult::Exit
    ));
}

#[test]
fn the_wheel_steps_zooms_and_changes_the_snap() {
    let mut v = view();
    v.ed.time = 1000.0;
    v.wheel(-1, Keys::default());
    v.land_seek();
    assert_eq!(v.ed.time, 1125.0);
    let before = v.ms_per_px;
    let alt = Keys {
        alt: true,
        ..Keys::default()
    };
    // Away from the timeline Alt+wheel is the game's volume, as in osu!.
    v.mouse = (v.layout.preview[0] + 4.0, v.layout.preview[1] + 4.0);
    assert!(!v.wheel(1, alt), "the game's");
    assert_eq!(v.ms_per_px, before);
    let [tx, ty, tw, th] = v.layout.timeline;
    v.mouse = (tx + tw / 2.0, ty + th / 2.0);
    assert!(v.wheel(1, alt));
    assert!(v.ms_per_px < before, "Alt+wheel zooms");
    v.wheel(
        1,
        Keys {
            ctrl: true,
            ..Keys::default()
        },
    );
    assert_eq!(v.ed.snap, 5, "Ctrl+wheel changes the snap");
    v.ed.snap = 4;
    v.ed.time = 1000.0;
    v.wheel(
        -1,
        Keys {
            shift: true,
            ..Keys::default()
        },
    );
    v.land_seek();
    assert_eq!(v.ed.time, 1500.0, "Shift+wheel takes four steps");
    // Ctrl+Alt+wheel changes the tool.
    v.ed.tool = Tool::Note;
    v.wheel(
        -1,
        Keys {
            ctrl: true,
            alt: true,
            ..Keys::default()
        },
    );
    assert_eq!(v.ed.tool, Tool::Roll);
}

#[test]
fn a_notch_while_playing_goes_on_from_the_last_target() {
    // Back one step from 1000, then 100 ms on the music has carried it to 1100.
    assert_eq!(wheel_base(875.0, 100.0, 1.0, 975.0), Some(875.0));
    // Slow playback moves less.
    assert_eq!(wheel_base(875.0, 200.0, 0.5, 975.0), Some(875.0));
    // Moved elsewhere meanwhile, or too long ago: from the playhead.
    assert_eq!(wheel_base(875.0, 100.0, 1.0, 5000.0), None);
    assert_eq!(wheel_base(875.0, 900.0, 1.0, 1775.0), None);
}

#[test]
fn wheel_notches_while_playing_move_back_though_the_music_runs_on() {
    let mut v = view();
    v.ed.snap = 1;
    v.ed.time = 10_000.0;
    v.playing = Some((Instant::now(), 10_000.0));
    v.follow(false);
    v.wheel(-1, Keys::default());
    let first = v.ed.time;
    let step = first - 10_000.0;
    assert!(step > 300.0, "{step}");
    // Notches up go back; the music runs on 200 ms between them, which must not eat the step.
    v.wheel(1, Keys::default());
    let back = v.ed.time;
    std::thread::sleep(std::time::Duration::from_millis(200));
    v.update(Instant::now(), None);
    v.wheel(1, Keys::default());
    assert_eq!(
        v.ed.time,
        back - step,
        "a whole step back from the last target"
    );
}

#[test]
fn a_forward_notch_while_playing_never_lands_before_the_playhead() {
    let mut v = view();
    v.ed.snap = 1;
    v.ed.time = 10_000.0;
    v.playing = Some((Instant::now(), 10_000.0));
    v.follow(false);
    v.wheel(1, Keys::default());
    std::thread::sleep(std::time::Duration::from_millis(200));
    v.update(Instant::now(), None);
    let live = v.ed.time;
    v.wheel(-1, Keys::default());
    assert!(v.ed.time >= live, "{} < {live}", v.ed.time);
}

#[test]
fn the_wheel_glides_the_playhead_and_quick_notches_add_up() {
    let mut v = view();
    v.ed.snap = 4;
    v.ed.time = 1000.0;
    let t0 = Instant::now();
    v.wheel(-1, Keys::default());
    v.wheel(-1, Keys::default());
    assert_eq!(v.ed.time, 1000.0, "not a jump");
    let mut last = 1000.0;
    for i in 1..=40 {
        v.update(t0 + std::time::Duration::from_millis(8 * i), None);
        assert!(v.ed.time >= last && v.ed.time <= 1250.0, "{}", v.ed.time);
        last = v.ed.time;
        if i == 6 {
            assert!(
                v.ed.time > 1100.0 && v.ed.time < 1250.0,
                "on its way: {}",
                v.ed.time
            );
        }
    }
    assert_eq!(v.ed.time, 1250.0, "two steps, landed on the grid");
    // Off screen, the view glides along to bring it back a third in.
    let w = v.timeline_w() as f64 * v.ms_per_px;
    let shift = Keys {
        shift: true,
        ..Keys::default()
    };
    v.wheel(-20, shift);
    v.wheel(-20, shift);
    let to = v.seek_to.unwrap();
    assert!(to > v.view_start + w, "{to}");
    for i in 41..=120 {
        v.update(t0 + std::time::Duration::from_millis(8 * i), None);
    }
    assert_eq!(v.ed.time, to);
    assert!((v.view_start - (to - w * 0.3)).abs() < 1.0);
    // Anything done mid-glide happens where it was going.
    v.wheel(1, Keys::default());
    let back = v.seek_to.unwrap();
    v.key(KeyCode::KeyZ, false, Keys::default(), None);
    assert!(v.seek_to.is_none());
    assert_ne!(v.ed.time, back, "Z went on from the landed playhead");
    v.ed.time = 1000.0;
    v.wheel(-1, Keys::default());
    v.right_click(0.0, 0.0);
    assert_eq!(v.ed.time, 1125.0);
}

#[test]
fn a_right_click_on_a_selected_note_deletes_the_whole_selection() {
    let mut v = view();
    let ids: Vec<u64> = v.ed.chart.objects.iter().map(|o| o.id).collect();
    let n = ids.len();
    assert!(n >= 4);
    v.ed.selection = [ids[0], ids[1], ids[2]].into();
    // On a note that isn't selected: only that one goes.
    let other = v.ed.chart.object(ids[3]).unwrap().time;
    v.view_start = other - 500.0;
    v.right_click(v.x_of(other), lane_y(&v));
    assert_eq!(v.ed.chart.objects.len(), n - 1);
    assert!(v.ed.chart.object(ids[0]).is_some());
    // On a selected one: all of them, in one undo step.
    v.ed.selection = [ids[0], ids[1], ids[2]].into();
    let at = v.ed.chart.object(ids[1]).unwrap().time;
    v.view_start = at - 500.0;
    v.right_click(v.x_of(at), lane_y(&v));
    assert_eq!(v.ed.chart.objects.len(), n - 4);
    assert!(v.ed.undo());
    assert_eq!(v.ed.chart.objects.len(), n - 1);
}

#[test]
fn with_left_pan_on_a_left_drag_on_empty_timeline_pans_and_a_click_seeks() {
    let mut v = view();
    v.ed.tool = Tool::Select;
    v.view_start = 30000.0;
    let y = lane_y(&v);
    let x = v.x_of(30500.0);
    // Off, a drag draws a box: the view stays.
    v.mouse_down(x, y, Keys::default(), None);
    v.mouse_move(x - 50.0, y, Keys::default());
    v.mouse_up(x - 50.0, y, Keys::default());
    assert_eq!(v.view_start, 30000.0);
    // On, the timeline follows the pointer.
    press(&mut v, Btn::C(Cmd::LeftPan));
    assert!(v.left_pan);
    v.mouse_down(x, y, Keys::default(), None);
    v.mouse_move(x - 50.0, y, Keys::default());
    v.mouse_up(x - 50.0, y, Keys::default());
    assert_eq!(v.view_start, 30000.0 + 50.0 * v.ms_per_px);
    // A click without a drag still puts the playhead there.
    let x = v.x_of(31000.0);
    v.mouse_down(x, y, Keys::default(), None);
    v.mouse_up(x, y, Keys::default());
    assert!((v.ed.time - 31000.0).abs() < 200.0, "{}", v.ed.time);
    // Ctrl+drag still selects a box.
    let ctrl = Keys {
        ctrl: true,
        ..Keys::default()
    };
    let start = v.view_start;
    v.mouse_down(x, y, ctrl, None);
    v.mouse_move(x - 50.0, y, ctrl);
    assert!(matches!(v.drag, Drag::Box { .. }));
    v.mouse_up(x - 50.0, y, ctrl);
    assert_eq!(v.view_start, start);
}

#[test]
fn the_music_is_drawn_under_the_notes_unless_switched_off() {
    let mut v = view();
    let shapes = |v: &mut View| draw(v).shapes.len();
    let without = shapes(&mut v);
    // A loud song a minute long.
    let song: Vec<f32> = (0..48_000 * 60 * 2)
        .map(|i| ((i / 2) as f32 * 0.05).sin() * 0.8)
        .collect();
    v.wave = Some(Arc::new(crate::editor::wave::Wave::build(
        &song, 48_000.0, 1.0,
    )));
    let with = shapes(&mut v);
    assert!(with > without + 100, "{without} -> {with}");
    press(&mut v, Btn::C(Cmd::Waveform));
    assert!(!v.wave_on);
    // (The status line says so, which is a few shapes of text.)
    assert!(shapes(&mut v) < without + 60);
}

#[test]
fn moving_the_playhead_while_playing_plays_on_from_there() {
    let mut v = view();
    draw(&mut v);
    // Playing for a second from the start.
    v.playing = Some((Instant::now() - std::time::Duration::from_secs(1), 0.0));
    v.update(Instant::now(), None);
    assert!(v.ed.time >= 900.0);
    // A click on the song overview, as a drag on the ruler would.
    let [ox, oy, ow, oh] = v.layout.overview;
    let x = ox + ow * 0.5;
    v.mouse_down(x, oy + oh / 2.0, Keys::default(), None);
    v.mouse_up(x, oy + oh / 2.0, Keys::default());
    let to = v.ed.time;
    assert!(to > 2000.0, "the playhead jumped ({to})");
    v.update(Instant::now(), None);
    assert!(v.playing.is_some(), "still playing");
    assert!(
        (v.ed.time - to).abs() < 200.0,
        "and it plays on from there, not from where it was ({} vs {to})",
        v.ed.time
    );
}

#[test]
fn w_e_and_r_set_the_next_note_or_the_selected_ones() {
    let mut v = view();
    // Nothing selected: they set what the next note is.
    key(&mut v, KeyCode::KeyW);
    assert!(v.ed.kat);
    key(&mut v, KeyCode::KeyE);
    assert!(v.ed.big);
    draw(&mut v);
    let y = lane_y(&v);
    click_t(&mut v, 3130.0, y);
    let made =
        v.ed.chart
            .objects
            .iter()
            .find(|o| o.time == 3125.0)
            .unwrap()
            .clone();
    assert!(made.taiko() == Taiko::Kat && made.big());
    // The note just placed is selected, but with the Note tool the keys are still for the
    // next one: the placed note keeps its colour.
    assert_eq!(v.ed.selection.len(), 1);
    key(&mut v, KeyCode::KeyW);
    assert!(!v.ed.kat, "the note in hand changed");
    assert!(v.ed.chart.object(made.id).unwrap().taiko() == Taiko::Kat);
    key(&mut v, KeyCode::KeyW);
    assert!(v.ed.chart.object(made.id).unwrap().big());
    // With the Select tool and a note selected they change that note, and toggle back.
    v.ed.tool = Tool::Select;
    v.ed.selection = [made.id].into();
    key(&mut v, KeyCode::KeyW);
    assert_eq!(v.ed.chart.object(made.id).unwrap().taiko(), Taiko::Don);
    key(&mut v, KeyCode::KeyR);
    assert_eq!(v.ed.chart.object(made.id).unwrap().taiko(), Taiko::Kat);
    key(&mut v, KeyCode::KeyE);
    assert!(!v.ed.chart.object(made.id).unwrap().big());
    assert!(v.ed.undo(), "each is an undo step");
}

#[test]
fn a_click_with_the_note_tool_paints_a_placed_note_with_the_note_in_hand() {
    let mut v = view();
    draw(&mut v);
    let y = lane_y(&v);
    // Place a don, then pick a kat: the don stays.
    v.ed.kat = false;
    v.ed.big = false;
    click_t(&mut v, 6000.0, y);
    let placed =
        v.ed.chart
            .objects
            .iter()
            .find(|o| o.time == 6000.0)
            .unwrap()
            .id;
    key(&mut v, KeyCode::KeyW);
    assert_eq!(v.ed.chart.object(placed).unwrap().taiko(), Taiko::Don);
    // Click on it with the kat in hand: it is a kat now, and no note was added.
    let count = v.ed.chart.objects.len();
    let x = v.x_of(6000.0);
    click(&mut v, x, y);
    assert_eq!(v.ed.chart.object(placed).unwrap().taiko(), Taiko::Kat);
    assert_eq!(v.ed.chart.objects.len(), count);
    // The same colour again just selects it; big goes on the same way.
    click(&mut v, x, y);
    assert_eq!(v.ed.chart.object(placed).unwrap().taiko(), Taiko::Kat);
    key(&mut v, KeyCode::KeyE);
    click(&mut v, x, y);
    assert!(v.ed.chart.object(placed).unwrap().big());
    // One undo step each.
    assert!(v.ed.undo());
    assert!(!v.ed.chart.object(placed).unwrap().big());
}

#[test]
fn recolouring_keeps_a_clap_and_leaves_rolls_alone() {
    let mut v = view();
    let id = v.ed.place_hit(7000.0, true).unwrap();
    v.ed.chart
        .objects
        .iter_mut()
        .find(|o| o.id == id)
        .unwrap()
        .sound = crate::editor::chart::SOUND_CLAP;
    v.ed.kat = true;
    v.ed.big = false;
    assert!(!v.ed.recolour(id), "already a kat: the clap stays");
    v.ed.kat = false;
    assert!(v.ed.recolour(id));
    assert_eq!(v.ed.chart.object(id).unwrap().sound, 0);
    let roll = v.ed.place_roll(8000.0, 8400.0).unwrap();
    v.ed.kat = true;
    assert!(!v.ed.recolour(roll));
}

#[test]
fn a_click_on_a_note_selects_it_with_the_note_tool_and_a_second_one_goes_to_it() {
    let mut v = view();
    draw(&mut v);
    assert_eq!(v.ed.tool, Tool::Note, "notes are placed from the start");
    let (x, y) = (v.x_of(1000.0), lane_y(&v));
    let count = v.ed.chart.objects.len();
    click(&mut v, x, y);
    assert_eq!(
        v.ed.chart.objects.len(),
        count,
        "no second note on top of it"
    );
    assert_eq!(v.ed.selection.len(), 1);
    v.ed.time = 5000.0;
    click(&mut v, x, y);
    assert_eq!(v.ed.time, 1000.0, "double click puts the playhead on it");
}

#[test]
fn a_roll_can_be_made_with_two_clicks_and_right_click_cancels() {
    let mut v = view();
    draw(&mut v);
    v.ed.tool = Tool::Roll;
    let y = lane_y(&v);
    click_t(&mut v, 5000.0, y);
    assert_eq!(v.roll_start, Some(5000.0), "the start waits for the end");
    assert!(v.placing().is_some());
    click_t(&mut v, 5500.0, y);
    assert!(v.roll_start.is_none());
    let roll =
        v.ed.chart
            .objects
            .iter()
            .find(|o| o.time == 5000.0)
            .unwrap();
    assert_eq!(roll.taiko(), Taiko::Roll);
    assert_eq!(v.ed.end_of(roll), 5500.0);
    // Cancelled before the end.
    click_t(&mut v, 7000.0, y);
    v.right_click(v.x_of(7200.0), y);
    assert!(v.roll_start.is_none());
    assert!(v.ed.chart.objects.iter().all(|o| o.time != 7000.0));
    // A denden the same way.
    v.ed.tool = Tool::Swell;
    click_t(&mut v, 6000.0, y);
    click_t(&mut v, 6500.0, y);
    assert!(
        v.ed.chart
            .objects
            .iter()
            .any(|o| o.time == 6000.0 && o.taiko() == Taiko::Swell)
    );
}

#[test]
fn shift_ignores_the_grid_while_dragging() {
    let mut v = view();
    draw(&mut v);
    let y = lane_y(&v);
    let shift = Keys {
        shift: true,
        ..Keys::default()
    };
    let (a, b) = (v.x_of(1000.0), v.x_of(1237.0));
    v.mouse_down(a, y, Keys::default(), None);
    v.mouse_move(b, y, shift);
    v.mouse_up(b, y, shift);
    assert!(v.ed.chart.objects.iter().any(|o| o.time == 1237.0));
}

#[test]
fn the_middle_button_pans_the_timeline() {
    let mut v = view();
    draw(&mut v);
    let (x, y) = (400.0, lane_y(&v));
    let start = v.view_start;
    v.middle(true, x, y);
    v.mouse_move(x - 50.0, y, Keys::default());
    v.middle(false, x - 50.0, y);
    assert_eq!(v.view_start, start + 50.0 * v.ms_per_px);
    assert!(matches!(v.drag, Drag::None));
}

#[test]
fn bookmarks_are_keys_stay_in_the_file_and_make_the_map_modified() {
    let mut v = view();
    v.ed.time = 2000.0;
    v.key(KeyCode::KeyB, false, ctrl(), None);
    assert_eq!(v.ed.bookmarks, [2000.0]);
    assert!(v.ed.modified());
    v.ed.time = 4000.0;
    v.key(KeyCode::KeyB, false, ctrl(), None);
    v.key(KeyCode::ArrowLeft, false, ctrl(), None);
    assert_eq!(v.ed.time, 2000.0);
    v.key(KeyCode::ArrowRight, false, ctrl(), None);
    assert_eq!(v.ed.time, 4000.0);
    v.save();
    assert!(!v.ed.modified(), "{}", v.status);
    let text = std::fs::read_to_string(&v.ed.path).unwrap();
    assert!(text.contains("Bookmarks:2000,4000"), "{text}");
    let again = Editor::open(v.ed.path.clone()).unwrap();
    assert_eq!(again.bookmarks, [2000.0, 4000.0]);
    // Removing the nearest one.
    v.ed.time = 4100.0;
    v.key(
        KeyCode::KeyB,
        false,
        Keys {
            ctrl: true,
            shift: true,
            ..Keys::default()
        },
        None,
    );
    assert_eq!(v.ed.bookmarks, [2000.0]);
    let _ = std::fs::remove_file(&v.ed.path);
}

#[test]
fn selection_keys_nudge_clone_reverse_and_flip() {
    let mut v = view();
    v.ed.select_all();
    let n = v.ed.chart.objects.len();
    v.key(KeyCode::KeyD, false, ctrl(), None);
    assert!(v.ed.chart.objects.len() > n, "{}", v.status);
    let mut w = view();
    w.ed.selection = w.ed.chart.objects.iter().take(3).map(|o| o.id).collect();
    let before: Vec<f64> = w.ed.chart.objects.iter().take(3).map(|o| o.time).collect();
    w.key(KeyCode::KeyK, false, Keys::default(), None);
    let after: Vec<f64> = w.ed.chart.objects.iter().take(3).map(|o| o.time).collect();
    assert!(after.iter().zip(&before).all(|(a, b)| a > b), "later");
    w.key(KeyCode::KeyJ, false, Keys::default(), None);
    let back: Vec<f64> = w.ed.chart.objects.iter().take(3).map(|o| o.time).collect();
    assert_eq!(back, before);
    w.key(KeyCode::KeyG, false, ctrl(), None);
    let rev: Vec<f64> = w.ed.chart.objects.iter().take(3).map(|o| o.time).collect();
    assert_eq!(rev, before, "the times are the same set");
    let kinds = |v: &View| -> Vec<Taiko> {
        v.ed.chart
            .objects
            .iter()
            .take(3)
            .map(|o| o.taiko())
            .collect()
    };
    let a = kinds(&w);
    w.key(KeyCode::KeyQ, false, Keys::default(), None);
    assert_ne!(a, kinds(&w), "flip");
}

/// A roll at 40000..40500 (and a note at 41000 after it) in a quiet part of the map.
fn roll_view() -> (View, u64) {
    let mut v = view();
    v.ed.snap = 4;
    v.ed.tool = Tool::Select;
    let id = v.ed.place_roll(40_000.0, 40_500.0).unwrap();
    v.ed.place_hit(41_000.0, false);
    v.ed.select_none();
    v.view_start = 39_000.0;
    draw(&mut v);
    (v, id)
}

#[test]
fn dragging_the_tail_of_a_roll_resizes_it_snapped_as_one_undo() {
    let (mut v, id) = roll_view();
    let y = lane_y(&v);
    let k = Keys::default();
    // Just right of the end still grabs it, selected or not.
    assert!(v.ed.selection.is_empty());
    assert_eq!(v.tail_at(v.x_of(40_500.0) + 4.0, y), Some(id));
    v.mouse = (v.x_of(40_500.0) + 4.0, y);
    assert_eq!(v.cursor(), winit::window::CursorIcon::EwResize);
    let a = v.x_of(40_500.0) + 4.0;
    v.mouse_down(a, y, k, None);
    for step in 1..=6 {
        v.mouse_move(a + 5.0 * step as f32, y, k);
    }
    v.mouse_up(a + 30.0, y, k);
    // On the snap grid (1/4 of 500 ms), not where the pointer was.
    let want = v.ed.snapped(v.t_at(a + 30.0));
    let end = v.ed.end_of(v.ed.chart.object(id).unwrap());
    assert_eq!(end, want);
    assert!(end > 40_500.0 && end < 41_000.0, "{end}");
    assert!(v.ed.undo());
    assert_eq!(v.ed.end_of(v.ed.chart.object(id).unwrap()), 40_500.0);
}

#[test]
fn the_rounded_cap_past_the_tail_is_grabbable() {
    let (mut v, id) = roll_view();
    let y = lane_y(&v);
    let cap = v.x_of(40_500.0) + NOTE_R * 0.8 + 1.0;
    assert_eq!(v.tail_at(cap, y), Some(id));
    assert_eq!(v.tail_at(v.x_of(40_500.0) + NOTE_R * 0.8 + 4.0, y), None);
    let k = Keys::default();
    v.mouse_down(cap, y, k, None);
    assert!(matches!(v.drag, Drag::Resize { .. }));
}

#[test]
fn a_resize_keeps_one_snap_step_and_stops_at_the_next_note() {
    let (mut v, id) = roll_view();
    let y = lane_y(&v);
    let k = Keys::default();
    let a = v.x_of(40_500.0);
    v.mouse_down(a, y, k, None);
    // Far past the next note.
    v.mouse_move(v.x_of(43_000.0), y, k);
    assert_eq!(v.ed.end_of(v.ed.chart.object(id).unwrap()), 41_000.0);
    // Back before the head: one snap step (125 ms) is the least.
    v.mouse_move(v.x_of(39_500.0), y, k);
    assert_eq!(v.ed.end_of(v.ed.chart.object(id).unwrap()), 40_125.0);
    v.mouse_up(v.x_of(39_500.0), y, k);
    assert_eq!(
        v.ed.chart
            .objects
            .iter()
            .filter(|o| o.time == 41_000.0)
            .count(),
        1
    );
    // The whole drag is one undo.
    assert!(v.ed.undo());
    assert_eq!(v.ed.end_of(v.ed.chart.object(id).unwrap()), 40_500.0);
}

#[test]
fn a_swell_tail_resizes_and_a_selected_one_keeps_its_selection() {
    let mut v = view();
    v.ed.tool = Tool::Note;
    let id = v.ed.place_swell(40_000.0, 40_500.0).unwrap();
    v.ed.selection = [id].into();
    v.view_start = 39_000.0;
    draw(&mut v);
    let y = lane_y(&v);
    let k = Keys::default();
    let a = v.x_of(40_500.0) - 3.0;
    v.mouse_down(a, y, k, None);
    v.mouse_move(v.x_of(40_750.0), y, k);
    v.mouse_up(v.x_of(40_750.0), y, k);
    assert_eq!(v.ed.end_of(v.ed.chart.object(id).unwrap()), 40_750.0);
    assert!(v.ed.selection.contains(&id));
    assert_eq!(
        v.ed.chart
            .objects
            .iter()
            .filter(|o| o.time >= 40_000.0)
            .count(),
        1,
        "the Note tool placed nothing"
    );
}

#[test]
fn esc_clears_the_selection_before_it_leaves() {
    let mut v = view();
    v.ed.selection = v.ed.chart.objects.iter().take(2).map(|o| o.id).collect();
    v.key(KeyCode::Escape, false, Keys::default(), None);
    assert!(v.ed.selection.is_empty());
    assert!(!v.exit && v.modal.is_none(), "the first Esc only deselects");
}

#[test]
fn ctrl_click_toggles_one_note_and_ctrl_shift_a_deselects_all() {
    let mut v = view();
    draw(&mut v);
    let y = lane_y(&v);
    let ctrl = Keys {
        ctrl: true,
        ..Keys::default()
    };
    let x = v.x_of(1000.0);
    v.mouse_down(x, y, ctrl, None);
    v.mouse_up(x, y, ctrl);
    let id =
        v.ed.chart
            .objects
            .iter()
            .find(|o| o.time == 1000.0)
            .unwrap()
            .id;
    assert_eq!(v.ed.selection, [id].into());
    v.mouse_down(x, y, ctrl, None);
    v.mouse_up(x, y, ctrl);
    assert!(v.ed.selection.is_empty(), "a second Ctrl+click removes it");
    v.ed.select_all();
    let both = Keys {
        ctrl: true,
        shift: true,
        ..Keys::default()
    };
    v.key(KeyCode::KeyA, false, both, None);
    assert!(v.ed.selection.is_empty());
}

#[test]
fn a_click_on_empty_lane_with_select_clears_the_selection() {
    let mut v = view();
    draw(&mut v);
    v.ed.tool = Tool::Select;
    v.ed.selection = v.ed.chart.objects.iter().take(2).map(|o| o.id).collect();
    v.view_start = 59_000.0;
    draw(&mut v);
    let y = lane_y(&v);
    let x = v.x_of(60_000.0);
    click(&mut v, x, y);
    assert!(v.ed.selection.is_empty());
}

// ---- the strip of timing lines, the fakes' row, notes following, snapping ----

/// Heights in the strip's red row and green row.
fn strip_ys(v: &View) -> (f32, f32) {
    let top = v.layout.timeline[1] + RULER;
    (top + 2.0, top + STRIP - 2.0)
}

fn line_at(v: &View, t: f64, red: bool) -> Option<u64> {
    v.ed.chart
        .timing
        .iter()
        .find(|p| p.time == t && p.is_red() == red)
        .map(|p| p.id)
}

#[test]
fn red_and_green_lines_at_one_moment_have_rows_of_their_own() {
    let mut v = view();
    v.ed.add_red(4000.0, 150.0).unwrap();
    draw(&mut v);
    let (red_y, green_y) = strip_ys(&v);
    let x = v.x_of(4000.0);
    assert_eq!(v.strip_line_at(x, red_y), line_at(&v, 4000.0, true));
    assert_eq!(v.strip_line_at(x, green_y), line_at(&v, 4000.0, false));
    click(&mut v, x, green_y);
    assert_eq!(
        v.selected_lines(),
        vec![line_at(&v, 4000.0, false).unwrap()]
    );
}

#[test]
fn a_green_line_drags_along_the_grid_and_freely_with_shift() {
    let mut v = view();
    v.ed.snap = 4;
    draw(&mut v);
    let (_, gy) = strip_ys(&v);
    let id = line_at(&v, 4000.0, false).unwrap();
    // On the grid: 1/4 of a 500 ms beat.
    let (a, b) = (v.x_of(4000.0), v.x_of(4260.0));
    v.mouse_down(a, gy, Keys::default(), None);
    v.mouse_move(b, gy, Keys::default());
    v.mouse_up(b, gy, Keys::default());
    assert_eq!(v.ed.chart.timing_point(id).unwrap().time, 4250.0);
    // With Shift held it goes to the millisecond, like a note.
    let (a, b) = (v.x_of(4250.0), v.x_of(4497.0));
    v.mouse_down(a, gy, Keys::default(), None);
    v.mouse_move(b, gy, shift());
    v.mouse_up(b, gy, shift());
    assert_eq!(v.ed.chart.timing_point(id).unwrap().time, 4497.0);
    // Each drag is one undo; its SV is untouched.
    assert!(v.ed.undo());
    assert_eq!(v.ed.chart.timing_point(id).unwrap().time, 4250.0);
    assert_eq!(v.ed.chart.timing_point(id).unwrap().sv(), 2.0);
}

#[test]
fn a_box_over_the_strip_picks_the_lines_of_its_rows_and_they_drag_together() {
    let mut v = view();
    v.ed.add_green(1000.0, 1.5).unwrap();
    v.ed.add_green(2000.0, 0.5).unwrap();
    v.ed.add_red(3000.0, 120.0).unwrap();
    draw(&mut v);
    let (ry, gy) = strip_ys(&v);
    let (a, b) = (v.x_of(500.0), v.x_of(3500.0));
    // Over the green row only: the two green lines, not the red one.
    v.mouse_down(a, gy, Keys::default(), None);
    v.mouse_move(b, gy, Keys::default());
    v.mouse_up(b, gy, Keys::default());
    let mut got = v.selected_lines();
    got.sort_unstable();
    let mut want = vec![
        line_at(&v, 1000.0, false).unwrap(),
        line_at(&v, 2000.0, false).unwrap(),
    ];
    want.sort_unstable();
    assert_eq!(got, want);
    // Both move with the one dragged.
    let (from, to) = (v.x_of(1000.0), v.x_of(1250.0));
    v.mouse_down(from, gy, Keys::default(), None);
    v.mouse_move(to, gy, Keys::default());
    v.mouse_up(to, gy, Keys::default());
    assert!(line_at(&v, 1250.0, false).is_some());
    assert!(line_at(&v, 2250.0, false).is_some());
    // From the red row down to the green one: the red line too.
    v.mouse_down(a, ry, Keys::default(), None);
    v.mouse_move(b, gy, Keys::default());
    v.mouse_up(b, gy, Keys::default());
    assert_eq!(v.selected_lines().len(), 3);
    // A click on empty strip moves the playhead.
    let x = v.x_of(5500.0);
    click(&mut v, x, gy);
    assert!((v.ed.time - 5500.0).abs() <= v.ms_per_px);
}

#[test]
fn a_red_line_dragged_with_notes_follow_takes_its_notes_along() {
    let mut v = view();
    press(&mut v, Btn::C(Cmd::FollowTiming));
    assert!(v.ed.follow_timing);
    v.ed.add_red(3000.0, 120.0).unwrap();
    v.ed.place_hit(3500.0, false).unwrap();
    // Close in: a move under 3 px is a click's wobble and leaves the line be.
    v.ms_per_px = 1.0;
    v.view_start = 2800.0;
    draw(&mut v);
    let (ry, _) = strip_ys(&v);
    // Shift: to the millisecond (17 ms later); the note keeps its beat after the line.
    let (a, b) = (v.x_of(3000.0), v.x_of(3017.0));
    v.mouse_down(a, ry, Keys::default(), None);
    v.mouse_move(b, ry, shift());
    v.mouse_up(b, ry, shift());
    assert!(line_at(&v, 3017.0, true).is_some());
    assert!(v.ed.chart.objects.iter().any(|o| o.time == 3517.0));
    // The notes before it are another line's.
    assert!(v.ed.chart.objects.iter().any(|o| o.time == 1000.0));
    // The panel's nudge does the same, and off again the notes stay.
    press(&mut v, Btn::T(TAct::Ms(10)));
    assert!(v.ed.chart.objects.iter().any(|o| o.time == 3527.0));
    press(&mut v, Btn::C(Cmd::FollowTiming));
    press(&mut v, Btn::T(TAct::Ms(10)));
    assert!(v.ed.chart.objects.iter().any(|o| o.time == 3527.0));
    assert!(line_at(&v, 3037.0, true).is_some());
}

#[test]
fn fakes_have_their_own_row_and_stack_without_limit() {
    let mut v = view();
    v.ed.chart.gimmick = Some(Default::default());
    v.ed.tool = Tool::Note;
    // No fakes yet: the lane is all the notes'.
    assert!(v.fake_row().is_none());
    // The first fake (made on Motion > Fakes) brings the row.
    v.ed.place_note(1000.0, false, true).unwrap();
    draw(&mut v);
    let (ft, fb) = v.fake_row().unwrap();
    let fy = (ft + fb) / 2.0;
    assert!(v.lane_cy() < ft, "the notes keep the lane above the fakes");
    // Two more clicks on the first note's millisecond: three fakes on it, the note stays one.
    for _ in 0..2 {
        click_t(&mut v, 1000.0, fy);
    }
    let at = |v: &View, fake: bool| {
        v.ed.chart
            .objects
            .iter()
            .filter(|o| o.time == 1000.0 && o.fake == fake)
            .count()
    };
    assert_eq!((at(&v, true), at(&v, false)), (3, 1));
    draw(&mut v);
    // A box over the notes' row takes notes, one over the fakes' row the fakes.
    let (a, b) = (v.x_of(900.0), v.x_of(1100.0));
    let ly = v.lane_cy();
    v.mouse_down(a, ly, ctrl(), None);
    v.mouse_move(b, ly, ctrl());
    v.mouse_up(b, ly, ctrl());
    assert!(v.ed.selected().iter().all(|o| !o.fake));
    assert_eq!(v.ed.selection.len(), 1);
    v.mouse_down(a, fy, ctrl(), None);
    v.mouse_move(b, fy, ctrl());
    v.mouse_up(b, fy, ctrl());
    assert_eq!(v.ed.selection.len(), 3);
    assert!(v.ed.selected().iter().all(|o| o.fake));
    // With Select, a click picks one fake of the stack, and each click after it the next.
    v.ed.tool = Tool::Select;
    v.ed.select_none();
    let stack: Vec<u64> =
        v.ed.chart
            .objects
            .iter()
            .filter(|o| o.fake && o.time == 1000.0)
            .map(|o| o.id)
            .collect();
    click_t(&mut v, 1000.0, fy);
    let first = *v.ed.selection.first().unwrap();
    assert_eq!(v.ed.selection.len(), 1);
    let at = stack.iter().position(|id| *id == first).unwrap();
    click_t(&mut v, 1000.0, fy);
    assert_eq!(v.ed.selection, [stack[(at + 1) % 3]].into(), "{}", v.status);
    click_t(&mut v, 1000.0, fy);
    assert_eq!(v.ed.selection, [stack[(at + 2) % 3]].into());
    // Drumrolls don't go in the fakes' row.
    v.ed.tool = Tool::Roll;
    let n = v.ed.chart.objects.len();
    click_t(&mut v, 6000.0, fy);
    assert_eq!(v.ed.chart.objects.len(), n);
    // A plain .osu has no fakes' row.
    let w = view();
    assert!(w.fake_row().is_none());
}

#[test]
fn snap_to_grid_shows_what_it_would_do_and_enter_does_it_in_one_undo() {
    let mut v = view();
    let id = v.ed.chart.objects[0].id;
    v.ed.chart.object_mut(id).unwrap().time = 1002.0;
    v.run(Cmd::SnapToGrid, None);
    assert_eq!(v.modal, Some(Modal::Resnap));
    draw(&mut v);
    let plan = v.resnap_plan();
    assert_eq!((plan.moved, plan.largest), (1, 2.0));
    // Unticking every division leaves nothing to snap to.
    let keep = v.rs_opts.divisors.clone();
    for d in keep.clone() {
        press(&mut v, Btn::Rs(RsAct::Div(d)));
    }
    assert!(v.resnap_plan().is_empty());
    press(&mut v, Btn::Rs(RsAct::Default));
    assert_eq!(v.rs_opts.divisors, keep);
    key(&mut v, KeyCode::Enter);
    assert_eq!(v.modal, None);
    assert_eq!(v.ed.chart.object(id).unwrap().time, 1000.0);
    assert!(v.ed.undo());
    assert_eq!(v.ed.chart.object(id).unwrap().time, 1002.0);
}

#[test]
fn preview_ignores_player_scroll_speed() {
    let mut v = view();
    v.ed.time = 500.0;
    let mut c1 = Canvas::default();
    c1.clear(853.0);
    v.draw(&mut c1, 1.0, crate::autoplay::Settings::default());
    let mut c2 = Canvas::default();
    c2.clear(853.0);
    v.draw(&mut c2, 2.5, crate::autoplay::Settings::default());
    assert_eq!(
        c1.shapes.len(),
        c2.shapes.len(),
        "preview shape count must not change with player scroll_speed"
    );
    for (a, b) in c1.shapes.iter().zip(&c2.shapes) {
        assert_eq!(
            bytemuck::bytes_of(a),
            bytemuck::bytes_of(b),
            "preview shapes must not shift with player scroll_speed"
        );
    }
}
