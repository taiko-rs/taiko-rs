use std::time::Instant;

use winit::keyboard::KeyCode;

use super::super::clips::{CF, FxAct};
use super::super::cmd::Cmd;
use super::super::{Btn, Drag, Field, Keys, Modal, Mode, View, inside, manual, manual_text};
use super::{click, clips_view, ctrl, draw, key, press, view};
use crate::editor::state::Tool;
use crate::hit::Canvas;
use crate::tko::gimmick::FieldProp;

#[test]
fn effects_open_on_clips_with_every_page_in_sight() {
    let mut v = clips_view();
    assert!(v.clip_mode(), "Effects starts on the clips");
    for page in [4, super::super::motion::PAGE, 2, 3] {
        assert!(
            v.buttons.iter().any(|(_, b)| *b == Btn::GPage(page)),
            "page {page} has a tab"
        );
    }
    // Every shelf effect has a button in its tab.
    press(&mut v, Btn::GPage(4));
    for (k, tab) in crate::editor::clips::Shelf::ALL.iter().enumerate() {
        press(&mut v, Btn::Fx(FxAct::Tab(k as u8)));
        draw(&mut v);
        for i in tab.presets() {
            assert!(
                v.buttons
                    .iter()
                    .any(|(_, b)| *b == Btn::Fx(FxAct::Preset(i)))
            );
        }
    }
    let shown: usize = crate::editor::clips::Shelf::ALL
        .iter()
        .map(|t| t.presets().len())
        .sum();
    assert_eq!(shown, crate::editor::clips::PRESETS.len());
}

#[test]
fn the_wheel_mid_drag_does_not_throw_the_view_back_to_the_playhead() {
    let mut v = clips_view();
    let row = |v: &View, r: u8| v.row_y(r) + v.row_h() / 2.0;
    let y = row(&v, 2);
    let k = Keys::default();
    v.set_time(0.0);
    // The view panned on with the middle button: the playhead stays at the start.
    let x0 = v.x_of(0.0) + 300.0;
    v.middle(true, x0, y);
    v.mouse_move(x0 - 600.0, y, k);
    v.middle(false, x0 - 600.0, y);
    let start = v.view_start;
    assert!(start > 5000.0, "{start}");
    press(&mut v, Btn::Fx(FxAct::Preset(0)));
    let (xa, xb) = (v.x_of(start + 1000.0), v.x_of(start + 3000.0));
    v.mouse_down(xa, y, k, None);
    v.wheel(-1, k);
    v.mouse_move(xb, y, k);
    v.mouse_up(xb, y, k);
    let c = v.ed.clips()[0].clone();
    assert_eq!(
        (c.start, c.end),
        (v.ed.snapped(start + 1000.0), v.ed.snapped(start + 3000.0))
    );
}

/// Picks shelf effect `i` and lays it over 16 beats from the playhead.
fn put_fx(v: &mut View, i: usize) {
    press(v, Btn::Fx(FxAct::Preset(i)));
    let t = v.ed.snapped(v.ed.time);
    let b = t + 16.0 * v.ed.beat_at(t);
    v.place_armed(Some((t, b)), "", false);
}

#[test]
fn a_shelf_effect_drops_over_the_kiai_and_its_settings_change_it() {
    use crate::tko::clips::When;
    let mut v = clips_view();
    // The map's kiai starts at 4000 and lasts to its end.
    v.set_time(5000.0);
    press(&mut v, Btn::Fx(FxAct::Preset(1)));
    assert!(
        v.ed.clips().is_empty(),
        "a click on the shelf only picks it"
    );
    assert_eq!(v.fx_armed, Some(1));
    draw(&mut v);
    assert!(
        v.buttons
            .iter()
            .any(|(_, b)| *b == Btn::Fx(FxAct::Place(0)))
    );
    press(&mut v, Btn::Fx(FxAct::Place(0)));
    assert_eq!(v.fx_armed, None, "placed once");
    let c = v.ed.clips()[0].clone();
    assert_eq!(c.start, 4000.0);
    assert!(c.end > 10_000.0);
    assert_eq!(c.when, When::Beats { every: 2.0 });
    assert_eq!(v.fx_sel, Some(c.id), "picked, so its settings show");
    draw(&mut v);
    assert!(v.buttons.iter().any(|(_, b)| *b == Btn::Fx(FxAct::When(4))));
    press(&mut v, Btn::Fx(FxAct::When(4)));
    assert_eq!(v.ed.clips()[0].when, When::Misses);
    press(&mut v, Btn::Inc(Field::Fx(CF::Amount)));
    assert!((v.ed.clips()[0].amount - 0.13).abs() < 1e-9);
    v.apply_typed(Field::Fx(CF::Amount), "0.5");
    assert_eq!(v.ed.clips()[0].amount, 0.5);
    press(&mut v, Btn::Fx(FxAct::What(1)));
    assert_ne!(v.ed.clips()[0].what, "zoom");
    let now = v.ed.clips()[0].clone();
    let step = crate::editor::clips::amount_step(now.target().unwrap());
    assert!(
        (now.amount / step - 0.5 / 0.01).abs() < 1e-6,
        "as many steps as the zoom had, not a fresh default"
    );
    // Outside a kiai, with notes selected: over them.
    press(&mut v, Btn::Fx(FxAct::Back));
    v.set_time(500.0);
    v.ed.selection = v.ed.chart.objects[..2].iter().map(|o| o.id).collect();
    press(&mut v, Btn::Fx(FxAct::Preset(0)));
    press(&mut v, Btn::Fx(FxAct::Place(1)));
    let made = v.ed.clip(v.fx_sel.unwrap()).unwrap().clone();
    assert_eq!(made.start, 1000.0);
    assert!(made.end > 1500.0 && made.end < 1600.0);
    assert_eq!(
        made.lane, 0,
        "it doesn't overlap the first one, so the first row"
    );
    // One over the same stretch as the first goes on a row of its own.
    press(&mut v, Btn::Fx(FxAct::Back));
    v.ed.selection.clear();
    v.set_time(5000.0);
    press(&mut v, Btn::Fx(FxAct::Preset(2)));
    press(&mut v, Btn::Fx(FxAct::Place(0)));
    let over = v.ed.clip(v.fx_sel.unwrap()).unwrap().clone();
    assert_eq!((over.start, over.lane), (4000.0, 1));
    v.fx_sel = Some(made.id);
    // Delete takes the picked one away, and undo brings it back.
    key(&mut v, KeyCode::Delete);
    assert!(v.ed.clip(made.id).is_none());
    assert_eq!(v.ed.clips().len(), 2);
    assert!(v.ed.undo());
    assert_eq!(v.ed.clips().len(), 3);
}

#[test]
fn a_drag_on_a_row_draws_a_clip_a_drag_moves_it_and_a_right_click_deletes_it() {
    let mut v = clips_view();
    let row = |v: &View, r: u8| v.row_y(r) + v.row_h() / 2.0;
    let (y2, y3) = (row(&v, 2), row(&v, 3));
    let k = Keys::default();
    press(&mut v, Btn::Fx(FxAct::Preset(0)));
    v.mouse_down(v.x_of(1000.0), y2, k, None);
    v.mouse_move(v.x_of(3000.0), y2, k);
    draw(&mut v);
    v.mouse_up(v.x_of(3000.0), y2, k);
    assert_eq!(
        v.ed.clips().len(),
        1,
        "the shelf's first effect, drawn there"
    );
    let c = v.ed.clips()[0].clone();
    assert_eq!((c.start, c.end, c.lane), (1000.0, 3000.0, 2));
    // Its body moved half a second on and a row down: one undo step.
    v.mouse_down(v.x_of(2000.0), y2, k, None);
    v.mouse_move(v.x_of(2300.0), y3, k);
    v.mouse_move(v.x_of(2500.0), y3, k);
    v.mouse_up(v.x_of(2500.0), y3, k);
    let moved = v.ed.clip(c.id).unwrap().clone();
    assert_eq!((moved.start, moved.end, moved.lane), (1500.0, 3500.0, 3));
    // Its end dragged further.
    v.mouse_down(v.x_of(3500.0) - 1.0, y3, k, None);
    v.mouse_move(v.x_of(4500.0), y3, k);
    v.mouse_up(v.x_of(4500.0), y3, k);
    assert_eq!(v.ed.clip(c.id).unwrap().end, 4500.0);
    assert!(v.ed.undo());
    assert_eq!(v.ed.clip(c.id).unwrap().end, 3500.0);
    assert!(v.ed.undo());
    assert_eq!(
        v.ed.clip(c.id).unwrap().start,
        1000.0,
        "the move was one step"
    );
    v.right_click(v.x_of(2000.0), y2);
    assert!(v.ed.clips().is_empty());
    // A click on an empty row just moves the playhead.
    let at = v.x_of(6000.0);
    click(&mut v, at, y2);
    assert!(v.ed.clips().is_empty());
    assert_eq!(v.ed.time, 6000.0);
}

#[test]
fn clips_are_saved_in_the_tko_and_read_back() {
    let mut v = clips_view();
    v.set_time(5000.0);
    put_fx(&mut v, 7);
    let text = v.ed.chart.to_text().unwrap();
    assert!(text.contains(&format!("TkoVersion: {}", crate::tko::TKO_VERSION)));
    let back = crate::tko::format::read(&text).unwrap().gimmick;
    assert_eq!(back.clips, v.ed.clips());
    // The preview draws with them.
    draw(&mut v);
}

/// Drags in the preview from its middle by (dx, dy) with `keys` held.
fn gizmo_drag_by(v: &mut View, dx: f32, dy: f32, keys: Keys) {
    let [fx, fy, fw, fh] = v.layout.preview;
    let (x, y) = (fx + fw / 2.0, fy + fh / 2.0);
    v.mouse_down(x, y, keys, None);
    v.mouse_move(x + dx / 2.0, y + dy / 2.0, keys);
    v.mouse_move(x + dx, y + dy, keys);
    v.mouse_up(x + dx, y + dy, keys);
    draw(v);
}

fn field(v: &View, p: FieldProp, t: f64) -> f64 {
    v.ed.value_of(crate::editor::keyframes::Subject::Field(p), t)
}

#[test]
fn a_drag_in_the_preview_keys_the_playfield_at_the_playhead_in_one_step() {
    let mut v = clips_view();
    v.set_time(4000.0);
    let t = v.ed.snapped(4000.0);
    let k = v.layout.preview[2] / crate::video::FRAME_VW;
    gizmo_drag_by(&mut v, 30.0 * k, -20.0 * k, Keys::default());
    assert!((field(&v, FieldProp::X, t) - 30.0).abs() <= 1.0);
    assert!((field(&v, FieldProp::Y, t) + 20.0).abs() <= 1.0);
    assert_eq!(v.motion_keys(), vec![t], "one moment keyed");
    assert!(matches!(v.drag, Drag::None));
    assert!(v.ed.undo());
    assert_eq!(
        field(&v, FieldProp::X, t),
        0.0,
        "the whole drag is one undo step"
    );
    assert_eq!(field(&v, FieldProp::Y, t), 0.0);
}

#[test]
fn alt_turns_and_ctrl_zooms_the_preview() {
    let mut v = clips_view();
    v.set_time(3000.0);
    let t = v.ed.snapped(3000.0);
    let alt = Keys {
        alt: true,
        ..Keys::default()
    };
    // Pressed right of the target and taken below it: a quarter turn.
    let [fx, _, fw, fh] = v.layout.preview;
    let (px, py) = v.pivot_in_preview();
    let r = (fw.min(fh) / 4.0).min(fx + fw - px - 1.0);
    v.mouse_down(px + r, py, alt, None);
    v.mouse_move(px, py + r, alt);
    v.mouse_up(px, py + r, alt);
    assert!((field(&v, FieldProp::Rotation, t) - 90.0).abs() <= 1.0);
    assert_eq!(field(&v, FieldProp::X, t), 0.0, "turning doesn't move it");
    let ctrl = Keys {
        ctrl: true,
        ..Keys::default()
    };
    gizmo_drag_by(&mut v, 0.0, -60.0, ctrl);
    assert!(
        (field(&v, FieldProp::Zoom, t) - 2.0).abs() < 0.02,
        "up 60 doubles it"
    );
}

#[test]
fn shift_drag_moves_the_preview_straight_and_doesnt_turn_it() {
    let mut v = clips_view();
    v.set_time(3000.0);
    let t = v.ed.snapped(3000.0);
    let k = v.layout.preview[2] / crate::video::FRAME_VW;
    let shift = Keys {
        shift: true,
        ..Keys::default()
    };
    gizmo_drag_by(&mut v, 12.0 * k, 35.0 * k, shift);
    assert_eq!(
        field(&v, FieldProp::Rotation, t),
        0.0,
        "Shift no longer turns"
    );
    assert_eq!(field(&v, FieldProp::X, t), 0.0, "straight down");
    assert!((field(&v, FieldProp::Y, t) - 35.0).abs() <= 1.0);
}

#[test]
fn shift_held_mid_drag_keeps_the_preview_on_one_axis() {
    let mut v = clips_view();
    v.set_time(3000.0);
    let t = v.ed.snapped(3000.0);
    let k = v.layout.preview[2] / crate::video::FRAME_VW;
    let shift = Keys {
        shift: true,
        ..Keys::default()
    };
    let [fx, fy, fw, fh] = v.layout.preview;
    let (x, y) = (fx + fw / 2.0, fy + fh / 2.0);
    // Mostly sideways: Shift drops the small step down.
    v.mouse_down(x, y, Keys::default(), None);
    v.mouse_move(x + 30.0 * k, y + 8.0 * k, Keys::default());
    assert!(
        (field(&v, FieldProp::Y, t) - 8.0).abs() <= 1.0,
        "free first"
    );
    v.keys_changed(shift);
    assert!(
        (field(&v, FieldProp::X, t) - 30.0).abs() <= 1.0,
        "pressing Shift with the pointer still keeps the way it went"
    );
    assert_eq!(field(&v, FieldProp::Y, t), 0.0, "and snaps the other back");
    assert_eq!(field(&v, FieldProp::Rotation, t), 0.0, "it doesn't turn");
    // Turning mostly down with Shift still held: it goes straight down.
    v.mouse_move(x + 6.0 * k, y + 25.0 * k, shift);
    assert_eq!(field(&v, FieldProp::X, t), 0.0);
    assert!((field(&v, FieldProp::Y, t) - 25.0).abs() <= 1.0);
    // Let go of Shift: free again where the pointer is.
    v.keys_changed(Keys::default());
    assert!((field(&v, FieldProp::X, t) - 6.0).abs() <= 1.0);
    v.mouse_up(x + 6.0 * k, y + 25.0 * k, Keys::default());
    assert!(v.ed.undo());
    assert_eq!(field(&v, FieldProp::Y, t), 0.0, "still one undo step");
}

#[test]
fn the_motion_strip_goes_to_a_key_and_a_right_click_takes_it_away() {
    let mut v = clips_view();
    v.set_time(2000.0);
    let t = v.ed.snapped(2000.0);
    gizmo_drag_by(&mut v, 10.0, 10.0, Keys::default());
    v.set_time(t + 1500.0);
    draw(&mut v);
    let kx = v.x_of(t);
    assert!(inside(v.layout.graph, kx, v.layout.graph[1] + 16.0));
    let sy = v.layout.graph[1] + 16.0;
    v.mouse_down(kx, sy, Keys::default(), None);
    v.mouse_up(kx, sy, Keys::default());
    assert!(
        (v.ed.time - t).abs() < 0.5,
        "a click on the diamond goes to it"
    );
    v.right_click(kx, sy);
    assert!(v.motion_keys().is_empty());
    assert_eq!(field(&v, FieldProp::X, t), 0.0);
    assert!(v.ed.undo(), "taking the keys away is one undo step");
    assert_eq!(v.motion_keys(), vec![t]);
}

#[test]
fn the_preview_is_not_grabbed_outside_effects_or_without_a_tko() {
    let mut v = view();
    press(&mut v, Btn::C(Cmd::Mode(Mode::Effects)));
    draw(&mut v);
    assert!(!v.gizmo_on(), "no .tko yet");
    let mut v = clips_view();
    press(&mut v, Btn::C(Cmd::Mode(Mode::Compose)));
    draw(&mut v);
    gizmo_drag_by(&mut v, 20.0, 20.0, Keys::default());
    assert!(v.motion_keys().is_empty());
}

#[test]
fn a_blocks_graph_stays_inside_it_zoomed_far_out() {
    let mut v = clips_view();
    // One block per row lets us identify its columns even if they escape horizontally.
    for (lane, a, b) in [
        (0, 1000.0, 1300.0),
        (1, 2000.0, 2700.0),
        (2, 4000.0, 8000.0),
    ] {
        let id = clip_on(&mut v, lane, a, b);
        assert!(v.ed.set_clip(id, false, |c| c.amount = 0.5));
    }
    assert_eq!(v.ed.clips().len(), 3);
    for zoom in [80.0, 30.0, 4.0] {
        v.ms_per_px = zoom;
        v.view_start = 0.0;
        let c = draw(&mut v);
        let mut visible_graphs = 0;
        for cl in v.ed.clips() {
            let (a, b) = (v.x_of(cl.start), v.x_of(cl.end));
            let ry = v.row_y(cl.lane);
            let mut columns = 0;
            for s in c.shapes.iter().filter(|s| {
                (s.fill[3] - 0.55).abs() < 1e-3 && s.center[1] > ry && s.center[1] < ry + v.row_h()
            }) {
                columns += 1;
                let (l, r) = (s.center[0] - s.half[0], s.center[0] + s.half[0]);
                assert!(
                    l >= a && r <= b,
                    "zoom {zoom}: a column at {l}..{r} outside the block {a}..{b}"
                );
            }
            if b - a >= 24.0 && b <= v.layout.graph[0] + v.layout.graph[2] {
                assert!(columns > 0, "zoom {zoom}: missing graph in {a}..{b}");
                visible_graphs += 1;
            }
        }
        assert!(visible_graphs > 0, "zoom {zoom}: no wide block tested");
    }
}

#[test]
fn a_moving_blocks_start_and_end_are_framed_in_the_preview_the_edited_one_lit() {
    let mut v = clips_view();
    let i = crate::editor::clips::PRESETS
        .iter()
        .position(|p| p.name == "Fly-in text")
        .unwrap();
    press(&mut v, Btn::Fx(FxAct::Preset(i)));
    v.place_armed(Some((1000.0, 9000.0)), "", false);
    let l = *v.picked().unwrap().layer.clone().unwrap();
    let to = l.to.unwrap();
    assert!(l.from.x < to.x, "it flies in from the left");
    // The lit frame: an outline only, drawn thicker.
    let lit = |c: &Canvas| -> Vec<[f32; 2]> {
        c.shapes
            .iter()
            .filter(|s| s.fill[3] == 0.0 && s.params[1] == 1.5 && s.border[3] > 0.9)
            .map(|s| s.center)
            .collect()
    };
    let [fx, fy, fw, _] = v.layout.preview;
    let k = fw / crate::video::FRAME_VW;
    let spot = |p: &crate::tko::clips::Pose| {
        [
            fx + (crate::video::FRAME_VW / 2.0 + p.x as f32) * k,
            fy + p.y as f32 * k,
        ]
    };
    let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 0.5 && (a[1] - b[1]).abs() < 0.5;
    // The playhead is before the block: the frames show where it goes anyway.
    let c = draw(&mut v);
    assert!(lit(&c).iter().any(|&p| near(p, spot(&l.from))), "start lit");
    press(&mut v, Btn::Fx(FxAct::EndPose(true)));
    let c = draw(&mut v);
    let now = lit(&c);
    assert!(now.iter().any(|&p| near(p, spot(&to))), "end lit");
    assert!(!now.iter().any(|&p| near(p, spot(&l.from))));
    // A block that stays put has no frames.
    press(&mut v, Btn::Fx(FxAct::Moves));
    assert!(lit(&draw(&mut v)).is_empty());
}

#[test]
fn a_long_clip_page_scrolls_and_hides_what_is_out_of_the_panel() {
    let mut v = clips_view();
    let i = crate::editor::clips::PRESETS
        .iter()
        .position(|p| p.name == "Fly-in text")
        .unwrap();
    press(&mut v, Btn::Fx(FxAct::Preset(i)));
    v.place_armed(Some((1000.0, 9000.0)), "", false);
    assert!(v.fx_sel.is_some());
    // A narrow window: the text's settings wrap taller than the panel.
    let draw_short = |v: &mut View| {
        let mut c = Canvas::default();
        c.clear(640.0);
        v.draw(&mut c, 1.0, crate::autoplay::Settings::default());
        c
    };
    draw_short(&mut v);
    let [_, py, _, ph] = v.layout.inspector;
    let in_panel = |v: &View| {
        v.buttons
            .iter()
            .filter(|(_, b)| matches!(b, Btn::Fx(_) | Btn::Edit(Field::Fx(_))))
            .all(|(r, _)| r[1] + r[3] / 2.0 <= py + ph)
    };
    assert!(in_panel(&v), "no button below the panel can be clicked");
    assert!(
        v.fx_page_most > 0.0,
        "the text's settings don't fit at this size"
    );
    let before: Vec<Btn> = v.buttons.iter().map(|(_, b)| *b).collect();
    v.mouse = (v.layout.inspector[0] + 20.0, py + 40.0);
    for _ in 0..30 {
        v.wheel(-1, Keys::default());
    }
    assert_eq!(v.fx_scroll, v.fx_page_most);
    draw_short(&mut v);
    assert!(
        v.buttons.iter().any(|(_, b)| !before.contains(b)),
        "scrolled down, what was out of sight can be reached"
    );
    assert!(in_panel(&v));
    // The wheel over the panel was the panel's: the playhead stayed.
    assert_eq!(v.ed.time, 0.0);
}

/// A zoom clip on row `lane` from `a` to `b`, straight into the map.
fn clip_on(v: &mut View, lane: u8, a: f64, b: f64) -> u32 {
    use crate::tko::clips::{Clip, Target};
    use crate::tko::gimmick::FieldProp;
    let mut c = Clip::new(Target::Field(FieldProp::Zoom), a, b);
    c.lane = lane;
    v.ed.add_clips(vec![c])[0]
}

#[test]
fn a_notes_clip_takes_the_selected_notes_from_its_settings() {
    use crate::tko::clips::{Clip, Target};
    use crate::tko::gimmick::NoteProp;
    let mut v = clips_view();
    let id = v.ed.add_clips(vec![Clip::new(
        Target::Notes(None, NoteProp::Hidden),
        0.0,
        5000.0,
    )])[0];
    v.pick_clips(&[id]);
    draw(&mut v);
    let shown = |v: &View, b: FxAct| v.buttons.iter().any(|(_, x)| *x == Btn::Fx(b));
    assert!(
        !shown(&v, FxAct::OnSelection),
        "nothing selected: a hint, not a button that does nothing"
    );
    assert!(
        !shown(&v, FxAct::SelectGroup),
        "all notes: no group to add to"
    );
    let pick = |v: &mut View, n: usize| {
        v.ed.selection = v.ed.chart.objects.iter().take(n).map(|o| o.id).collect();
    };
    pick(&mut v, 2);
    draw(&mut v);
    assert!(shown(&v, FxAct::OnSelection));
    press(&mut v, Btn::Fx(FxAct::OnSelection));
    let g = (v.ed.clip(id).unwrap().group as usize)
        .checked_sub(1)
        .unwrap();
    assert_eq!(v.ed.gimmick().unwrap().groups[g].notes.len(), 2);
    assert!(v.status.contains("(2 notes)"), "{}", v.status);
    draw(&mut v);
    assert!(shown(&v, FxAct::SelectGroup));
    // A third joins; then the group's notes are selected back.
    pick(&mut v, 3);
    press(&mut v, Btn::Fx(FxAct::SelectionInGroup(true)));
    assert_eq!(v.ed.gimmick().unwrap().groups[g].notes.len(), 3);
    v.ed.selection.clear();
    press(&mut v, Btn::Fx(FxAct::SelectGroup));
    assert_eq!(v.ed.selection.len(), 3);
    pick(&mut v, 1);
    press(&mut v, Btn::Fx(FxAct::SelectionInGroup(false)));
    assert_eq!(v.ed.gimmick().unwrap().groups[g].notes.len(), 2);
    assert_eq!(v.picked().map(|c| c.id), Some(id), "the clip stays picked");
}

#[test]
fn an_end_of_several_blocks_picked_resizes_them_all() {
    let mut v = clips_view();
    let a = clip_on(&mut v, 0, 1000.0, 2000.0);
    let b = clip_on(&mut v, 1, 1500.0, 2000.0);
    let lone = clip_on(&mut v, 2, 1000.0, 2000.0);
    // On b's row a block a little after it: b stops there, a goes on.
    let wall = clip_on(&mut v, 1, 2600.0, 3000.0);
    v.pick_clips(&[a, b]);
    draw(&mut v);
    let span = |v: &View, id: u32| {
        let c = v.ed.clip(id).unwrap();
        (c.start, c.end)
    };
    let k = Keys::default();
    let y = v.row_y(0) + v.row_h() / 2.0;
    let to = v.x_of(3000.0);
    v.mouse_down(v.x_of(2000.0) - 1.0, y, k, None);
    v.mouse_move(v.x_of(2400.0), y, k);
    v.mouse_move(to, y, k);
    v.mouse_up(to, y, k);
    let (a0, a1) = span(&v, a);
    assert_eq!(a0, 1000.0, "the start stays");
    assert!(a1 > 2900.0, "a grows to the pointer: {a1}");
    assert_eq!(
        span(&v, b),
        (1500.0, 2600.0),
        "b stops at the block after it"
    );
    assert_eq!(span(&v, lone), (1000.0, 2000.0), "a block not picked stays");
    assert_eq!(span(&v, wall), (2600.0, 3000.0));
    assert!(v.ed.undo(), "one undo step");
    assert_eq!(span(&v, a), (1000.0, 2000.0));
    assert_eq!(span(&v, b), (1500.0, 2000.0));
    // Their starts, by as much; a can't go under a snap step long.
    draw(&mut v);
    let y = v.row_y(1) + v.row_h() / 2.0;
    let at = v.x_of(1700.0);
    v.mouse_down(v.x_of(1500.0) + 1.0, y, k, None);
    v.mouse_move(v.x_of(1600.0), y, k);
    v.mouse_move(at, y, k);
    v.mouse_up(at, y, k);
    let (b0, _) = span(&v, b);
    let (a0, _) = span(&v, a);
    assert!(b0 > 1600.0, "{b0}");
    assert!((a0 - 1000.0 - (b0 - 1500.0)).abs() < 1e-6, "{a0} {b0}");
    assert_eq!(v.fx_group().len(), 2, "both stay picked");
}

fn sorted(mut ids: Vec<u32>) -> Vec<u32> {
    ids.sort();
    ids
}

#[test]
fn clips_are_picked_by_a_box_and_shift_and_move_copy_and_delete_together() {
    let mut v = clips_view();
    let row = |v: &View, r: u8| v.row_y(r) + v.row_h() / 2.0;
    let a = clip_on(&mut v, 0, 1000.0, 2000.0);
    let b = clip_on(&mut v, 1, 1000.0, 2000.0);
    let c = clip_on(&mut v, 3, 4000.0, 5000.0);
    draw(&mut v);
    let k = Keys::default();
    let shift = Keys {
        shift: true,
        ..Keys::default()
    };
    // A box over the first two rows picks the two blocks there.
    v.mouse_down(v.x_of(500.0), row(&v, 0) - 3.0, k, None);
    v.mouse_move(v.x_of(2500.0), row(&v, 1), k);
    draw(&mut v);
    v.mouse_up(v.x_of(2500.0), row(&v, 1), k);
    assert_eq!(sorted(v.fx_group()), vec![a, b]);
    // Shift adds one, and takes it away again.
    v.mouse_down(v.x_of(4500.0), row(&v, 3), shift, None);
    v.mouse_up(v.x_of(4500.0), row(&v, 3), shift);
    assert_eq!(sorted(v.fx_group()), vec![a, b, c]);
    v.mouse_down(v.x_of(4500.0), row(&v, 3), shift, None);
    v.mouse_up(v.x_of(4500.0), row(&v, 3), shift);
    assert_eq!(sorted(v.fx_group()), vec![a, b]);
    draw(&mut v);
    // Dragging one moves both, in one undo step.
    v.mouse_down(v.x_of(1500.0), row(&v, 0), k, None);
    v.mouse_move(v.x_of(2000.0), row(&v, 0), k);
    v.mouse_move(v.x_of(2500.0), row(&v, 0), k);
    v.mouse_up(v.x_of(2500.0), row(&v, 0), k);
    let at = |v: &View, id: u32| {
        let c = v.ed.clip(id).unwrap();
        (c.start, c.lane)
    };
    assert_eq!((at(&v, a), at(&v, b)), ((2000.0, 0), (2000.0, 1)));
    assert_eq!(sorted(v.fx_group()), vec![a, b], "still both picked");
    assert!(v.ed.undo());
    assert_eq!((at(&v, a), at(&v, b)), ((1000.0, 0), (1000.0, 1)));
    // Ctrl+D copies both right after them, and the copies are picked.
    v.key(KeyCode::KeyD, false, ctrl(), None);
    assert_eq!(v.ed.clips().len(), 5);
    let copies = v.fx_group();
    assert_eq!(copies.len(), 2);
    assert!(copies.iter().all(|&id| at(&v, id).0 == 2000.0));
    // Delete takes both copies away.
    key(&mut v, KeyCode::Delete);
    assert_eq!(v.ed.clips().len(), 3);
    assert!(v.fx_group().is_empty());
    // A click on one of several picked, without dragging, picks it alone.
    v.pick_clips(&[a, b]);
    draw(&mut v);
    let (x, y) = (v.x_of(1500.0), row(&v, 1));
    click(&mut v, x, y);
    assert_eq!(v.fx_group(), vec![b]);
}

#[test]
fn blocks_copy_by_ctrl_drag_and_paste_at_the_playhead() {
    let mut v = clips_view();
    let row = |v: &View, r: u8| v.row_y(r) + v.row_h() / 2.0;
    let a = clip_on(&mut v, 0, 1000.0, 2000.0);
    let b = clip_on(&mut v, 2, 3000.0, 4000.0);
    draw(&mut v);
    let at = |v: &View, id: u32| {
        let c = v.ed.clip(id).unwrap();
        (c.start, c.end, c.lane)
    };
    // Ctrl and a click, no drag: in and out of the blocks picked; nothing is copied.
    v.pick_clips(&[a]);
    v.mouse_down(v.x_of(3500.0), row(&v, 2), ctrl(), None);
    v.mouse_up(v.x_of(3500.0), row(&v, 2), ctrl());
    assert_eq!(sorted(v.fx_group()), vec![a, b]);
    assert_eq!(v.ed.clips().len(), 2);
    v.mouse_down(v.x_of(3500.0), row(&v, 2), ctrl(), None);
    v.mouse_up(v.x_of(3500.0), row(&v, 2), ctrl());
    assert_eq!(v.fx_group(), vec![a]);
    // Ctrl+drag: a copy is dragged, the block stays; one undo step takes it all back.
    v.mouse_down(v.x_of(1500.0), row(&v, 0), ctrl(), None);
    v.mouse_move(v.x_of(2000.0), row(&v, 0), ctrl());
    v.mouse_move(v.x_of(5500.0), row(&v, 0), ctrl());
    v.mouse_up(v.x_of(5500.0), row(&v, 0), ctrl());
    assert_eq!(v.ed.clips().len(), 3);
    assert_eq!(at(&v, a), (1000.0, 2000.0, 0), "the block stays");
    let copy = v.fx_group();
    assert_eq!(copy.len(), 1);
    assert_eq!(at(&v, copy[0]), (5000.0, 6000.0, 0));
    assert!(v.ed.undo());
    assert_eq!(v.ed.clips().len(), 2);
    // Ctrl+A, Ctrl+C, then Ctrl+V at the playhead keeps their spacing and rows, and the
    // playhead goes to their end, so the next paste follows on.
    v.key(KeyCode::KeyA, false, ctrl(), None);
    assert_eq!(sorted(v.fx_group()), vec![a, b]);
    v.key(KeyCode::KeyC, false, ctrl(), None);
    v.set_time(8000.0);
    v.key(KeyCode::KeyV, false, ctrl(), None);
    let first = v.fx_group();
    let mut got: Vec<_> = first.iter().map(|&id| at(&v, id)).collect();
    got.sort_by(|x, y| x.0.total_cmp(&y.0));
    assert_eq!(got, [(8000.0, 9000.0, 0), (10000.0, 11000.0, 2)]);
    assert_eq!(v.ed.time, 11000.0);
    v.key(KeyCode::KeyV, false, ctrl(), None);
    let mut got: Vec<_> = v.fx_group().iter().map(|&id| at(&v, id)).collect();
    got.sort_by(|x, y| x.0.total_cmp(&y.0));
    assert_eq!(got, [(11000.0, 12000.0, 0), (13000.0, 14000.0, 2)]);
    // Ctrl+X takes them away; pasting over blocks puts them on free rows.
    v.key(KeyCode::KeyX, false, ctrl(), None);
    assert_eq!(v.ed.clips().len(), 4);
    v.set_time(8000.0);
    v.key(KeyCode::KeyV, false, ctrl(), None);
    let mut rows: Vec<u8> = v.fx_group().iter().map(|&id| at(&v, id).2).collect();
    rows.sort();
    assert_eq!(rows, [1, 3]);
}

#[test]
fn a_picked_effect_is_placed_by_a_drag_or_a_click_and_esc_puts_it_back() {
    let mut v = clips_view();
    let row = |v: &View, r: u8| v.row_y(r) + v.row_h() / 2.0;
    press(&mut v, Btn::Fx(FxAct::Preset(0)));
    draw(&mut v);
    // A click on a row lays one bar there.
    let (x, y) = (v.x_of(1000.0), row(&v, 2));
    click(&mut v, x, y);
    let c = v.ed.clips()[0].clone();
    let bar = 4.0 * v.ed.beat_at(1000.0);
    assert_eq!((c.start, c.end, c.lane), (1000.0, 1000.0 + bar, 2));
    assert_eq!(v.fx_armed, None, "placed once");
    // Esc puts a picked effect back.
    press(&mut v, Btn::Fx(FxAct::Back));
    press(&mut v, Btn::Fx(FxAct::Preset(0)));
    key(&mut v, KeyCode::Escape);
    assert_eq!(v.fx_armed, None);
    // With nothing picked, a drag on empty rows draws no block.
    draw(&mut v);
    let y = row(&v, 4);
    v.mouse_down(v.x_of(3000.0), y, Keys::default(), None);
    v.mouse_move(v.x_of(5000.0), y, Keys::default());
    v.mouse_up(v.x_of(5000.0), y, Keys::default());
    assert_eq!(v.ed.clips().len(), 1);
}

#[test]
fn the_rows_grow_past_what_fits_and_scroll() {
    use super::super::clips::ROWS;
    let mut v = clips_view();
    for lane in 0..ROWS {
        clip_on(&mut v, lane, 1000.0, 3000.0);
    }
    draw(&mut v);
    assert_eq!(v.clip_row_count(), ROWS + 1, "a free row waits under them");
    // A new one over the same stretch goes on that row, scrolled into sight.
    v.set_time(1000.0);
    press(&mut v, Btn::Fx(FxAct::Preset(0)));
    v.place_armed(Some((1000.0, 3000.0)), "", false);
    let made = v.ed.clip(v.fx_sel.unwrap()).unwrap().clone();
    assert!(made.lane >= ROWS);
    assert!(v.fx_top > 0, "scrolled to show it");
    draw(&mut v);
    // Shift+wheel over the rows scrolls them, and so does the wheel over their scrollbar.
    let [x, y, w, h] = v.layout.graph;
    let shift = Keys {
        shift: true,
        ..Keys::default()
    };
    v.mouse = (x + w / 2.0, y + h - 5.0);
    v.wheel(10, shift);
    assert_eq!(v.fx_top, 0);
    v.wheel(-1, shift);
    assert_eq!(v.fx_top, 1);
    v.mouse = (x + w - 2.0, y + h - 5.0);
    v.wheel(1, Keys::default());
    assert_eq!(v.fx_top, 0);
    // The plain wheel over them moves through the song, as on the notes.
    v.mouse = (x + w / 2.0, y + h - 5.0);
    let t = v.seek_to.unwrap_or(v.ed.time);
    v.wheel(-2, Keys::default());
    assert_eq!(v.fx_top, 0);
    assert!(
        v.seek_to.unwrap_or(v.ed.time) > t,
        "the wheel moved the time"
    );
}

#[test]
fn a_block_end_dragged_past_the_edge_scrolls_the_rows() {
    let mut v = clips_view();
    clip_on(&mut v, 0, 1000.0, 2000.0);
    draw(&mut v);
    let id = v.ed.clips()[0].id;
    let y = v.row_y(0) + v.row_h() / 2.0;
    v.mouse_down(v.x_of(2000.0) - 1.0, y, Keys::default(), None);
    assert!(matches!(v.drag, Drag::FxEdge { end: true, .. }));
    let [x, _, w, _] = v.layout.graph;
    let edge = x + w - 2.0;
    v.mouse_move(edge, y, Keys::default());
    let seen = (v.view_start, v.ed.clip(id).unwrap().end);
    let t0 = Instant::now();
    for i in 0..40 {
        v.update(t0 + std::time::Duration::from_millis(50 * i), None);
    }
    assert!(v.view_start > seen.0, "the view scrolled");
    assert!(v.ed.clip(id).unwrap().end > seen.1, "the end kept going");
    v.mouse_up(edge, y, Keys::default());
}

#[test]
fn a_typed_amount_counts_when_the_click_goes_elsewhere() {
    let mut v = clips_view();
    put_fx(&mut v, 0);
    draw(&mut v);
    press(&mut v, Btn::Edit(Field::Fx(CF::Amount)));
    for code in [KeyCode::Digit0, KeyCode::Period, KeyCode::Digit3] {
        key(&mut v, code);
    }
    let id = v.fx_sel.unwrap();
    // A click on nothing in particular.
    click(&mut v, 400.0, 2.0);
    assert!(v.typing.is_none());
    assert_eq!(v.ed.clip(id).unwrap().amount, 0.3);
}

#[test]
fn a_short_block_can_still_be_stretched_by_its_end() {
    let mut v = clips_view();
    let id = clip_on(&mut v, 1, 1000.0, 1100.0);
    draw(&mut v);
    assert!(v.x_of(1100.0) - v.x_of(1000.0) < 12.0, "a short block");
    let y = v.row_y(1) + v.row_h() / 2.0;
    let k = Keys::default();
    v.mouse_down(v.x_of(1100.0) + 2.0, y, k, None);
    v.mouse_move(v.x_of(2000.0), y, k);
    v.mouse_up(v.x_of(2000.0), y, k);
    let c = v.ed.clip(id).unwrap();
    assert_eq!((c.start, c.end), (1000.0, 2000.0));
}

#[test]
fn what_a_clip_moves_is_picked_from_a_menu_in_columns() {
    use crate::tko::clips::Target;
    let mut v = clips_view();
    put_fx(&mut v, 0);
    draw(&mut v);
    press(&mut v, Btn::Fx(FxAct::Menu(0)));
    assert!(v.fx_drop.is_some());
    draw(&mut v);
    let lane = crate::editor::clips::targets()
        .iter()
        .position(|t| *t == Target::Lane(0))
        .unwrap() as u16;
    let all = crate::editor::clips::targets().len();
    let offered = (0..all as u16)
        .filter(|&i| {
            v.buttons
                .iter()
                .any(|(_, b)| *b == Btn::Fx(FxAct::SetWhat(i)))
        })
        .count();
    assert_eq!(offered, all, "every target, once");
    let r = v
        .buttons
        .iter()
        .find(|(_, b)| *b == Btn::Fx(FxAct::SetWhat(lane)))
        .unwrap()
        .0;
    click(&mut v, r[0] + 3.0, r[1] + 3.0);
    assert!(v.fx_drop.is_none(), "it closes");
    let c = v.ed.clip(v.fx_sel.unwrap()).unwrap();
    assert_eq!(c.target(), Some(Target::Lane(0)));
    // The ease menu, and Esc closes a menu.
    draw(&mut v);
    press(&mut v, Btn::Fx(FxAct::Menu(1)));
    draw(&mut v);
    assert!(
        v.buttons
            .iter()
            .any(|(_, b)| matches!(b, Btn::Fx(FxAct::SetEase(_))))
    );
    key(&mut v, KeyCode::Escape);
    assert!(v.fx_drop.is_none());
}

#[test]
fn a_copy_clip_picks_which_copy_it_moves() {
    use crate::tko::clips::{CopyProp, Target};
    let mut v = clips_view();
    put_fx(&mut v, preset("Mirror twin"));
    assert_eq!(v.ed.clips().len(), 3);
    let id = v.fx_sel.unwrap();
    assert_eq!(
        v.ed.clip(id).unwrap().target(),
        Some(Target::Copy(0, CopyProp::Show))
    );
    draw(&mut v);
    assert!(
        v.buttons
            .iter()
            .any(|(_, b)| *b == Btn::Fx(FxAct::CopyNo(3)))
    );
    press(&mut v, Btn::Fx(FxAct::CopyNo(2)));
    assert_eq!(
        v.ed.clip(id).unwrap().target(),
        Some(Target::Copy(2, CopyProp::Show))
    );
    // Another copy target keeps the copy; something else lets it go.
    press(&mut v, Btn::Fx(FxAct::What(1)));
    assert_eq!(
        v.ed.clip(id).unwrap().target(),
        Some(Target::Copy(2, CopyProp::X))
    );
    press(&mut v, Btn::Fx(FxAct::What(1)));
    press(&mut v, Btn::Fx(FxAct::What(-5)));
    assert_eq!(
        v.ed.clip(id).unwrap().group,
        0,
        "Notes: see-through, on all notes"
    );
}

fn preset(name: &str) -> usize {
    crate::editor::clips::PRESETS
        .iter()
        .position(|p| p.name == name)
        .unwrap()
}

fn picked_layer(v: &View) -> crate::tko::clips::Layer {
    (*v.ed.clip(v.fx_sel.unwrap()).unwrap().layer.clone().unwrap()).clone()
}

#[test]
fn a_text_blocks_words_go_on_the_first_key_and_ctrl_backspace_takes_a_word() {
    use crate::tko::clips::Show;
    let words = |v: &View| match &v.typing {
        Some((Field::FxText, t)) => t.clone(),
        _ => panic!("not typing"),
    };
    let mut v = clips_view();
    v.set_time(3000.0);
    put_fx(&mut v, preset("Text"));
    draw(&mut v);
    press(&mut v, Btn::Edit(Field::FxText));
    // Shift for a capital keeps them selected; the letter replaces them.
    v.key(KeyCode::ShiftLeft, false, Keys::default(), None);
    v.type_text("S");
    v.type_text("pin the egg");
    assert_eq!(words(&v), "Spin the egg");
    let ctrl = Keys {
        ctrl: true,
        ..Keys::default()
    };
    v.key(KeyCode::Backspace, false, ctrl, None);
    assert_eq!(words(&v), "Spin the ");
    v.key(KeyCode::Backspace, false, ctrl, None);
    assert_eq!(words(&v), "Spin ");
    v.key(KeyCode::Enter, false, Keys::default(), None);
    assert_eq!(
        picked_layer(&v).show,
        Show::Text {
            text: "Spin ".into()
        }
    );
    // Opened again, Backspace takes them all at once.
    press(&mut v, Btn::Edit(Field::FxText));
    v.key(KeyCode::Backspace, false, Keys::default(), None);
    assert_eq!(words(&v), "");
}

#[test]
fn a_video_dropped_on_the_editor_says_how_to_make_it_play() {
    assert!(crate::pictures::is_video("Clip.MP4") && crate::pictures::is_video("a.webm"));
    assert!(!crate::pictures::is_video("a.webp") && !crate::pictures::is_video("a.gif"));
    let mut v = clips_view();
    let dir = v.ed.path.parent().unwrap().to_path_buf();
    v.drop_video(&dir.join("elsewhere/intro.mp4"));
    assert!(
        v.status.contains("intro.mp4: videos don't play"),
        "{}",
        v.status
    );
    assert!(v.status.contains("animated WebP"), "{}", v.status);
    assert!(!dir.join("intro.mp4").exists(), "nothing copied");
}

#[test]
fn a_picture_dropped_on_the_editor_goes_in_the_map_folder_and_on_the_picked_block() {
    use crate::tko::clips::Show;
    let mut v = clips_view();
    let dir = v.ed.path.parent().unwrap().to_path_buf();
    let outside = dir.join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("first.png"), b"x").unwrap();
    std::fs::write(outside.join("egg.png"), b"x").unwrap();
    // No picture block picked: the editor asks, and it can be only copied.
    v.drop_picture(&outside.join("first.png"));
    assert_eq!(v.modal, Some(Modal::Background));
    assert!(
        !dir.join("first.png").exists(),
        "nothing copied before the answer"
    );
    press(&mut v, Btn::C(Cmd::BackgroundCopy));
    assert_eq!(v.modal, None);
    assert!(dir.join("first.png").is_file());
    assert_eq!(
        v.ed.background().as_deref(),
        Some("bg.png"),
        "the background stays"
    );
    // A picture block takes the first picture in the folder, then the dropped one.
    v.set_time(3000.0);
    put_fx(&mut v, preset("Picture"));
    assert_eq!(
        picked_layer(&v).show,
        Show::Picture {
            file: "first.png".into()
        }
    );
    v.drop_picture(&outside.join("egg.png"));
    assert!(dir.join("egg.png").is_file());
    assert_eq!(
        picked_layer(&v).show,
        Show::Picture {
            file: "egg.png".into()
        }
    );
    // Dropped from the map's own folder, it is used where it is.
    v.drop_picture(&dir.join("first.png"));
    assert_eq!(
        picked_layer(&v).show,
        Show::Picture {
            file: "first.png".into()
        }
    );
}

#[test]
fn a_picture_is_picked_from_a_list_of_the_folder_in_columns_on_screen() {
    use crate::tko::clips::Show;
    let mut v = clips_view();
    let dir = v.ed.path.parent().unwrap().to_path_buf();
    let names: Vec<String> = (0..70).map(|i| format!("egg{i:02}.png")).collect();
    for n in &names {
        std::fs::write(dir.join(n), b"x").unwrap();
    }
    v.set_time(3000.0);
    put_fx(&mut v, preset("Picture"));
    draw(&mut v);
    press(&mut v, Btn::Fx(FxAct::Menu(2)));
    let c = draw(&mut v);
    let items: Vec<[f32; 4]> = v
        .buttons
        .iter()
        .filter(|(_, b)| matches!(b, Btn::Fx(FxAct::SetPicture(_))))
        .map(|(r, _)| *r)
        .collect();
    assert_eq!(items.len(), 70, "every picture is listed");
    let lefts: std::collections::BTreeSet<i32> = items.iter().map(|r| r[0] as i32).collect();
    assert!(lefts.len() > 1, "too many for one column");
    assert!(
        items
            .iter()
            .all(|r| r[0] >= 0.0 && r[0] + r[2] <= c.width && r[1] >= 0.0 && r[1] + r[3] <= 480.0),
        "all on screen"
    );
    press(&mut v, Btn::Fx(FxAct::SetPicture(42)));
    assert_eq!(
        picked_layer(&v).show,
        Show::Picture {
            file: "egg42.png".into()
        }
    );
}

#[test]
fn spin_is_set_in_a_layers_settings() {
    let mut v = clips_view();
    v.set_time(3000.0);
    put_fx(&mut v, preset("Picture"));
    // No picture in the folder: nothing is placed.
    assert!(v.fx_sel.is_none(), "{}", v.status);
    put_fx(&mut v, preset("Text"));
    draw(&mut v);
    press(&mut v, Btn::Inc(Field::Fx(CF::Spin)));
    assert_eq!(picked_layer(&v).spin, 15.0);
    v.clip_set(CF::Spin, 360.0);
    assert_eq!(picked_layer(&v).spin, 360.0);
    assert_eq!(picked_layer(&v).from.turn, 0.0, "the pose's turn stays");
}

#[test]
fn shift_mid_drag_places_a_picked_block_on_one_axis() {
    let mut v = clips_view();
    v.set_time(3000.0);
    put_fx(&mut v, preset("Text"));
    draw(&mut v);
    let from = picked_layer(&v).from;
    let [fx, fy, fw, fh] = v.layout.preview;
    let (x, y) = (fx + fw / 2.0, fy + fh / 2.0);
    let k = v.layout.preview[2] / crate::video::FRAME_VW;
    v.mouse_down(x, y, Keys::default(), None);
    v.mouse_move(x + 5.0 * k, y + 40.0 * k, Keys::default());
    v.keys_changed(Keys {
        shift: true,
        ..Keys::default()
    });
    v.mouse_up(x + 5.0 * k, y + 40.0 * k, Keys::default());
    let l = picked_layer(&v);
    assert_eq!(l.from.x, from.x, "straight down");
    assert!((l.from.y - from.y - 40.0).abs() <= 1.0);
    assert!(v.motion_keys().is_empty(), "no playfield keys");
}

#[test]
fn a_text_block_is_typed_and_placed_by_dragging_the_preview() {
    use crate::tko::clips::Show;
    let mut v = clips_view();
    v.set_time(3000.0);
    put_fx(&mut v, preset("Text"));
    draw(&mut v);
    assert_eq!(
        picked_layer(&v).show,
        Show::Text {
            text: "Text".into()
        }
    );
    // Typing starts from the words it has.
    press(&mut v, Btn::Edit(Field::FxText));
    assert!(v.wants_text());
    for _ in 0..4 {
        v.key(KeyCode::Backspace, false, Keys::default(), None);
    }
    v.type_text("Hi \u{0442}\u{0430}\u{043c}\n");
    v.key(KeyCode::Enter, false, Keys::default(), None);
    assert!(!v.wants_text());
    let words = "Hi \u{0442}\u{0430}\u{043c}".to_string();
    assert_eq!(picked_layer(&v).show, Show::Text { text: words });
    draw(&mut v);
    // A drag in the preview places the block, not the playfield.
    let from = picked_layer(&v).from;
    let k = v.layout.preview[2] / crate::video::FRAME_VW;
    gizmo_drag_by(&mut v, 40.0 * k, 10.0 * k, Keys::default());
    let l = picked_layer(&v);
    assert!((l.from.x - from.x - 40.0).abs() <= 1.0);
    assert!((l.from.y - from.y - 10.0).abs() <= 1.0);
    assert!(v.motion_keys().is_empty(), "no playfield keys");
    assert!(v.ed.undo(), "the drag is one undo step");
    assert_eq!(picked_layer(&v).from, from);
    // Its end pose: made its own and placed on its own.
    press(&mut v, Btn::Fx(FxAct::EndPose(true)));
    draw(&mut v);
    let ctrl = Keys {
        ctrl: true,
        ..Keys::default()
    };
    gizmo_drag_by(&mut v, 0.0, -60.0, ctrl);
    let l = picked_layer(&v);
    assert_eq!(l.from, from, "the start pose stays");
    assert!(
        (l.to.unwrap().size - from.size * 2.0).abs() <= 1.0,
        "up 60 doubles it"
    );
    press(&mut v, Btn::Fx(FxAct::Moves));
    assert!(picked_layer(&v).to.is_none());
    assert!(!v.fx_end);
    press(&mut v, Btn::Inc(Field::Fx(CF::Seen)));
    press(&mut v, Btn::Dec(Field::Fx(CF::Seen)));
    assert_eq!(picked_layer(&v).from.alpha, 0.95);
}

#[test]
fn a_picture_block_takes_its_pictures_from_the_maps_folder() {
    use crate::tko::clips::Show;
    let mut v = clips_view();
    let n = v.ed.clips().len();
    put_fx(&mut v, preset("Picture"));
    assert_eq!(v.ed.clips().len(), n, "no picture in the folder, no block");
    assert!(v.status.contains("folder"));
    let dir = v.ed.path.parent().unwrap().to_path_buf();
    for name in ["b.png", "a.jpg"] {
        image::RgbImage::new(4, 2).save(dir.join(name)).unwrap();
    }
    put_fx(&mut v, preset("Logo on the beat"));
    draw(&mut v);
    let l = picked_layer(&v);
    assert_eq!(
        l.show,
        Show::Picture {
            file: "a.jpg".into()
        }
    );
    assert!(l.behind);
    press(&mut v, Btn::Fx(FxAct::Picture(1)));
    assert_eq!(
        picked_layer(&v).show,
        Show::Picture {
            file: "b.png".into()
        }
    );
    press(&mut v, Btn::Fx(FxAct::LayerText(true)));
    assert!(matches!(picked_layer(&v).show, Show::Text { .. }));
    // Its other settings draw, and the shelf's < > don't turn it into another effect.
    press(&mut v, Btn::Fx(FxAct::What(1)));
    assert!(v.ed.clip(v.fx_sel.unwrap()).unwrap().layer.is_some());
    draw(&mut v);
    assert!(v.buttons.iter().any(|(_, b)| *b == Btn::Fx(FxAct::Behind)));
}

#[test]
fn keys_1_to_9_record_shelf_effects_live_on_the_clip_rows() {
    let mut v = clips_view();
    let n = v.ed.clips().len();
    let key = |v: &mut View, k: KeyCode| v.key(k, false, Keys::default(), None);
    v.set_time(2000.0);
    let a = v.ed.snapped(2000.0);
    key(&mut v, KeyCode::Digit2);
    assert_eq!(v.fx_live, vec![(1, a)]);
    assert_eq!(v.ed.clips().len(), n, "nothing until it ends");
    v.set_time(6000.0);
    draw(&mut v);
    let b = v.ed.snapped(6000.0);
    key(&mut v, KeyCode::Digit2);
    assert!(v.fx_live.is_empty());
    let made = &v.ed.clips()[n..];
    assert_eq!(made.len(), 1);
    assert_eq!((made[0].start, made[0].end), (a, b));
    let shelf = (crate::editor::clips::PRESETS[1].make)(a, b, 1.0);
    assert_eq!(
        made[0].what, shelf[0].what,
        "the second effect of the shelf"
    );
    assert!(v.ed.undo(), "one undo step");
    assert_eq!(v.ed.clips().len(), n);
    // Esc drops one being recorded; ending where it started makes it a beat long.
    key(&mut v, KeyCode::Digit1);
    key(&mut v, KeyCode::Escape);
    assert!(v.fx_live.is_empty());
    key(&mut v, KeyCode::Digit1);
    key(&mut v, KeyCode::Digit1);
    let c = v.ed.clips().last().unwrap();
    assert!((c.end - c.start - v.ed.beat_at(c.start)).abs() < 1e-6);
    // Elsewhere the digits still pick tools.
    press(&mut v, Btn::C(Cmd::Mode(Mode::Compose)));
    key(&mut v, KeyCode::Digit2);
    assert!(v.fx_live.is_empty());
    assert_eq!(v.ed.tool, Tool::Note);
}

#[test]
fn the_manuals_example_lays_clips_over_a_plain_map_in_one_undo_step() {
    crate::lang::set(crate::lang::Lang::En);
    let mut v = view();
    assert!(!v.ed.is_tko());
    let ch = manual_text::chapters()
        .iter()
        .position(|c| c.title == "Effect clips")
        .unwrap();
    v.open_manual();
    press(&mut v, Btn::Man(manual::ManAct::Chapter(ch as u8)));
    press(&mut v, Btn::Man(manual::ManAct::Try));
    assert!(v.modal.is_none());
    assert!(
        v.ed.is_tko() && v.clip_mode(),
        "made a .tko and opened the clips"
    );
    let clips = v.ed.clips().to_vec();
    assert!(clips.len() >= 5);
    assert!(clips.iter().any(|c| c.layer.is_some()), "with a title");
    let rows: std::collections::BTreeSet<u8> = clips.iter().map(|c| c.lane).collect();
    assert_eq!(rows.len(), clips.len(), "each on its own row");
    draw(&mut v);
    assert!(v.ed.undo());
    assert!(v.ed.clips().is_empty(), "one undo step takes it all away");
}
