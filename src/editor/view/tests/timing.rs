use std::time::Instant;

use winit::keyboard::KeyCode;

use super::super::cmd::Cmd;
use super::super::curves::{self, SAct, SF};
use super::super::lines::TAct;
use super::super::snap::SnapAct;
use super::super::{Btn, Drag, Field, Keys, Modal, Mode, View};
use super::{click, click_btn, crowd, ctrl, draw, key, lane_y, lines_view, press, view};
use crate::editor::chart::TimingPoint;
use crate::editor::sv_curves::Curve;
use crate::editor::svt::Shape;

#[test]
fn double_clicking_the_graph_adds_a_green_line_and_dragging_it_changes_its_velocity() {
    let mut v = view();
    v.run(Cmd::Mode(Mode::Timing), None);
    draw(&mut v);
    let g = v.layout.graph;
    let (x, y) = (v.x_of(2000.0), g[1] + g[3] / 2.0);
    click(&mut v, x, y);
    let count = |v: &View| v.ed.chart.timing.iter().filter(|p| !p.is_red()).count();
    assert_eq!(count(&v), 1, "one click only lets go of the selection");
    click(&mut v, x, y);
    assert_eq!(count(&v), 2, "a second click right after adds a line");
    let id = v.sel_line.unwrap();
    // Two clicks far apart in time are not a double click.
    v.g_click = None;
    let (far, _) = (v.x_of(3000.0), 0);
    click(&mut v, far, y);
    click(&mut v, x + 40.0, y);
    assert_eq!(count(&v), 2);
    v.g_click = None;
    // Drag the new dot up: its velocity changes, as one undo step.
    draw(&mut v);
    let before = v.ed.chart.timing_point(id).unwrap().sv();
    let range = v.graph_range();
    let (dx, dy) = (v.x_of(2000.0), v.sv_y(before, range));
    v.mouse_down(dx, dy, Keys::default(), None);
    for i in 1..=4 {
        v.mouse_move(dx, dy - 6.0 * i as f32, Keys::default());
    }
    v.mouse_up(dx, dy - 24.0, Keys::default());
    assert!(v.ed.chart.timing_point(id).unwrap().sv() > before);
    assert!(v.ed.undo());
    assert_eq!(v.ed.chart.timing_point(id).unwrap().sv(), before);
    assert!(v.ed.undo());
    assert_eq!(v.ed.chart.timing.iter().filter(|p| !p.is_red()).count(), 1);
}

fn greens(v: &View) -> Vec<TimingPoint> {
    v.ed.chart
        .timing
        .iter()
        .filter(|p| !p.is_red())
        .cloned()
        .collect()
}

/// A stroke of the brush from (`t0`, `v0`) to (`t1`, `v1`) in the graph.
fn stroke(v: &mut View, (t0, v0): (f64, f64), (t1, v1): (f64, f64)) {
    let range = v.graph_range();
    let (a, b) = (
        (v.x_of(t0), v.val_y(v0, range)),
        (v.x_of(t1), v.val_y(v1, range)),
    );
    v.mouse_down(a.0, a.1, Keys::default(), None);
    v.mouse_move((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, Keys::default());
    v.mouse_move(b.0, b.1, Keys::default());
    draw(v);
    v.mouse_up(b.0, b.1, Keys::default());
}

#[test]
fn the_brush_draws_a_curve_over_the_notes_and_its_ends_reshape_it() {
    let mut v = view();
    v.run(Cmd::Mode(Mode::Timing), None);
    crowd(&mut v, 5000.0, 7000.0);
    press(&mut v, Btn::S(SAct::Brush));
    draw(&mut v);
    let before = greens(&v).len();
    stroke(&mut v, (5000.0, 1.0), (7000.0, 2.0));
    let made = greens(&v);
    assert_eq!(made.len(), before + 51, "one line for each of the 51 notes");
    let first = made
        .iter()
        .find(|p| p.time == 4999.0)
        .expect("a ms before the first note");
    assert!((first.sv() - 1.0).abs() < 0.02, "{}", first.sv());
    let last = made.iter().find(|p| p.time == 6999.0).unwrap();
    assert!((last.sv() - 2.0).abs() < 0.02, "{}", last.sv());
    assert!(v.svt.picked.is_some(), "the new curve is picked");
    // The chart reads it back as a curve with a chip, and the ends have handles.
    draw(&mut v);
    assert!(
        v.buttons
            .iter()
            .any(|(_, b)| matches!(b, Btn::S(SAct::Pick(_))))
    );
    assert_eq!(v.svt.handles.len(), 2);
    // Dragging the end handle up raises the last line and keeps the shape; one undo step.
    let (r, _) = v.svt.handles[1];
    let (hx, hy) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    v.mouse_down(hx, hy, Keys::default(), None);
    for i in 1..=4 {
        v.mouse_move(hx, hy - 5.0 * i as f32, Keys::default());
    }
    v.mouse_up(hx, hy - 20.0, Keys::default());
    let after = greens(&v);
    let raised = after.iter().find(|p| p.time == 6999.0).unwrap().sv();
    assert!(raised > last.sv() + 0.1, "{raised}");
    let mid = after.iter().find(|p| p.time == 5999.0).unwrap().sv();
    assert!(mid > 1.4 && mid < raised, "{mid}");
    assert!(v.ed.undo());
    let back = greens(&v);
    assert!((back.iter().find(|p| p.time == 6999.0).unwrap().sv() - last.sv()).abs() < 1e-6);
    assert!(v.ed.undo());
    assert_eq!(greens(&v).len(), before);
}

#[test]
fn brush_ends_cling_to_the_lines_close_by_and_go_free_away_from_them() {
    let mut v = view();
    v.run(Cmd::Mode(Mode::Timing), None);
    crowd(&mut v, 5000.0, 7000.0);
    let a = v.ed.add_green(4800.0, 0.8).unwrap();
    let b = v.ed.add_green(7200.0, 1.6).unwrap();
    press(&mut v, Btn::S(SAct::Brush));
    draw(&mut v);
    let range = v.graph_range();
    let dot = |v: &View, t: f64, sv: f64| (v.x_of(t), v.val_y(sv, range));
    let (ax, ay) = dot(&v, 4800.0, 0.8);
    let (bx, by) = dot(&v, 7200.0, 1.6);
    // A few pixels off each dot: the ends are taken for meaning those lines.
    v.mouse_down(ax + 4.0, ay - 5.0, Keys::default(), None);
    v.mouse_move((ax + bx) / 2.0, (ay + by) / 2.0, Keys::default());
    v.mouse_move(bx - 3.0, by + 6.0, Keys::default());
    assert!(
        matches!(
            v.drag,
            Drag::Brush {
                t0: 4800.0,
                v0: 0.8,
                t1: 7200.0,
                v1: 1.6
            }
        ),
        "the ends missed the lines"
    );
    let c = draw(&mut v);
    // Both caught ends are ringed.
    let rings = c
        .shapes
        .iter()
        .filter(|s| s.fill[3] == 0.0 && (s.half[0] - 9.5).abs() < 1.5)
        .count();
    assert!(rings >= 2, "{rings}");
    // Off to the side, the end goes free again; Alt keeps it free even on the dot.
    v.mouse_move(bx - 40.0, by - 30.0, Keys::default());
    let Drag::Brush { t1, .. } = v.drag else {
        panic!()
    };
    assert_ne!(t1, 7200.0);
    let alt = Keys {
        alt: true,
        ..Keys::default()
    };
    v.mouse_move(bx - 3.0, by + 6.0, alt);
    let Drag::Brush { v1, .. } = v.drag else {
        panic!()
    };
    assert_ne!(v1, 1.6);
    v.mouse_move(bx - 3.0, by + 6.0, Keys::default());
    draw(&mut v);
    v.mouse_up(bx - 3.0, by + 6.0, Keys::default());
    // The joined lines keep their speeds, and the curve runs between them.
    assert_eq!(v.ed.chart.timing_point(a).map(|p| p.sv()), Some(0.8));
    assert_eq!(v.ed.chart.timing_point(b).map(|p| p.sv()), Some(1.6));
    let g = greens(&v);
    assert_eq!(g.iter().filter(|p| p.time == 4800.0).count(), 1);
    assert_eq!(g.iter().filter(|p| p.time == 7200.0).count(), 1);
    let mid = g.iter().find(|p| p.time == 5999.0).unwrap().sv();
    assert!((mid - 1.2).abs() < 0.05, "{mid}");
}

#[test]
fn a_picked_curve_takes_another_shape_in_one_undo_step() {
    let mut v = view();
    v.run(Cmd::Mode(Mode::Timing), None);
    crowd(&mut v, 5000.0, 7000.0);
    press(&mut v, Btn::S(SAct::Brush));
    draw(&mut v);
    stroke(&mut v, (5000.0, 1.0), (7000.0, 2.0));
    press(&mut v, Btn::S(SAct::Brush));
    draw(&mut v);
    let at = |v: &View| greens(v).iter().find(|p| p.time == 5999.0).unwrap().sv();
    let linear = at(&v);
    assert!((linear - 1.5).abs() < 0.05, "{linear}");
    // Geometric: halfway is the geometric mean, sqrt(2).
    press(&mut v, Btn::S(SAct::Shape(1)));
    assert!((at(&v) - 2f64.sqrt()).abs() < 0.05, "{}", at(&v));
    draw(&mut v);
    assert!(v.svt.picked.is_some(), "still the same curve");
    assert!(v.ed.undo());
    assert!((at(&v) - linear).abs() < 1e-6);
}

#[test]
fn clicking_a_curve_picks_it_and_opens_its_editor() {
    let mut v = view();
    v.run(Cmd::Mode(Mode::Timing), None);
    crowd(&mut v, 5000.0, 7000.0);
    press(&mut v, Btn::S(SAct::Brush));
    draw(&mut v);
    stroke(&mut v, (5000.0, 1.0), (7000.0, 2.0));
    press(&mut v, Btn::S(SAct::Brush));
    // Let go of it, back on the Line tab.
    press(&mut v, Btn::S(SAct::Done));
    press(&mut v, Btn::S(SAct::Tab(0)));
    draw(&mut v);
    assert!(v.svt.picked.is_none());
    // A click on the curve (its dots are a few units apart here) picks it and shows the SV tool.
    let range = v.graph_range();
    // Halfway between two of its dots, so the press is on the line and not on a dot.
    let t = 5519.0;
    let run_v = 1.0 + (t - 5000.0) / 2000.0;
    let (x, y) = (v.x_of(t), v.sv_y(run_v, range));
    click(&mut v, x, y);
    assert!(v.svt.picked.is_some(), "the curve is picked");
    assert_eq!(v.svt.tab, 1, "its editor opens");
    draw(&mut v);
    assert_eq!(v.svt.handles.len(), 2);
    // The editor's end fields rewrite the curve, as one undo step.
    let svs = |v: &View| {
        greens(v)
            .iter()
            .map(|p| (p.time, p.sv()))
            .collect::<Vec<_>>()
    };
    let before = svs(&v);
    press(&mut v, Btn::Inc(Field::S(SF::ToSv)));
    assert_ne!(before, svs(&v));
    assert!(v.ed.undo());
    assert_eq!(svs(&v), before);
    // Clicking empty graph lets go of it.
    draw(&mut v);
    let g = v.layout.graph;
    let x = v.x_of(1500.0);
    click(&mut v, x, g[1] + g[3] - 6.0);
    draw(&mut v);
    assert!(v.svt.picked.is_none());
}

#[test]
fn the_sv_tools_exclusive_settings_are_dropdowns() {
    let (mut v, ids) = lines_view();
    v.sel_line = Some(ids[0]);
    v.sel_extra = [ids[2]].into();
    press(&mut v, Btn::S(SAct::Tab(1)));
    draw(&mut v);
    // Open the shape list: it offers the shapes, picking one sets it and closes the list.
    click_btn(&mut v, Btn::S(SAct::Drop(0)));
    assert!(v.svt.drop.is_some());
    draw(&mut v);
    click_btn(&mut v, Btn::S(SAct::Shape(3)));
    assert!(v.svt.drop.is_none());
    assert!(matches!(v.svt.params.shape, Shape::Between(Curve::Sin)));
    // Writing volume only: the speed fields go and the volume ones come.
    draw(&mut v);
    click_btn(&mut v, Btn::S(SAct::Drop(1)));
    draw(&mut v);
    click_btn(&mut v, Btn::S(SAct::Write(1)));
    assert!(!v.svt.params.write_sv && v.svt.params.write_volume);
    draw(&mut v);
    assert!(
        v.buttons
            .iter()
            .any(|(_, b)| *b == Btn::Edit(Field::S(SF::FromVol)))
    );
    assert!(
        !v.buttons
            .iter()
            .any(|(_, b)| *b == Btn::Edit(Field::S(SF::FromSv)))
    );
    // The places list takes several; it stays open while they are toggled, Esc closes it.
    click_btn(&mut v, Btn::S(SAct::Drop(2)));
    draw(&mut v);
    click_btn(&mut v, Btn::S(SAct::Snaps));
    assert!(v.svt.drop.is_some() && v.svt.params.snaps);
    v.key(KeyCode::Escape, false, Keys::default(), None);
    assert!(v.svt.drop.is_none());
    // A click elsewhere closes a list without doing anything else.
    click_btn(&mut v, Btn::S(SAct::Drop(1)));
    draw(&mut v);
    click(&mut v, 300.0, 470.0);
    assert!(v.svt.drop.is_none());
}

#[test]
fn every_sv_preset_sets_where_and_how_it_writes() {
    let mut v = view();
    press(&mut v, Btn::S(SAct::Tab(1)));
    for i in 0..curves::PRESET_COUNT {
        press(&mut v, Btn::S(SAct::Preset(i as u8)));
        let p = &v.svt.params;
        assert!(p.write_sv, "{i}");
        assert!(
            p.lines != p.hits,
            "{i}: written on lines or on notes, not both"
        );
    }
    press(&mut v, Btn::S(SAct::Preset(4)));
    assert!(matches!(
        v.svt.params.shape,
        crate::editor::svt::Shape::Between(crate::editor::sv_curves::Curve::Exp(n)) if n > 1.0
    ));
    press(&mut v, Btn::S(SAct::Preset(9)));
    assert!(v.svt.params.hits);
    // A number past the list does nothing.
    press(&mut v, Btn::S(SAct::Preset(200)));
    assert!(v.svt.params.hits);
    draw(&mut v);
}

#[test]
fn the_sv_tool_applies_between_selected_lines_and_previews_first() {
    let (mut v, ids) = lines_view();
    v.sel_line = Some(ids[0]);
    v.sel_extra = [ids[2]].into();
    press(&mut v, Btn::S(SAct::Tab(1)));
    press(&mut v, Btn::S(SAct::Preset(1)));
    draw(&mut v);
    // The ghost shows what Apply would do and nothing has been written yet.
    let ghost = v.svt.ghost.as_ref().unwrap().result.as_ref().unwrap();
    assert_eq!(
        ghost.timing.iter().map(|p| p.time).collect::<Vec<_>>(),
        vec![999.0, 1999.0, 2999.0]
    );
    assert_eq!(greens(&v).len(), 4, "the map's own line at 4000 stays");
    press(&mut v, Btn::S(SAct::Apply));
    let g = greens(&v);
    assert_eq!(g.len(), 4);
    let mid = g
        .iter()
        .find(|p| p.time == 1999.0)
        .expect("beside the old line");
    assert!((mid.sv() - 2f64.sqrt()).abs() < 1e-6, "{}", mid.sv());
    assert!(v.ed.undo());
    assert_eq!(
        greens(&v).iter().find(|p| p.time == 2000.0).unwrap().sv(),
        1.5
    );
}

#[test]
fn alt_adds_to_the_selected_dots_instead_of_scaling_them() {
    let (mut v, ids) = lines_view();
    v.sel_line = Some(ids[1]);
    v.sel_extra = [ids[2]].into();
    let range = v.graph_range();
    let (x, y) = (v.x_of(2000.0), v.sv_y(1.5, range));
    let drag = |v: &mut View, keys: Keys| {
        v.mouse_down(x, y, keys, None);
        v.mouse_move(x, y - 10.0, keys);
        v.mouse_up(x, y - 10.0, keys);
        let sv = |id| v.ed.chart.timing_point(id).unwrap().sv();
        (sv(ids[1]), sv(ids[2]))
    };
    let (a, b) = drag(&mut v, Keys::default());
    assert!(
        ((b / 2.0) - (a / 1.5)).abs() < 0.02,
        "scaled together: {a} {b}"
    );
    assert!(v.ed.undo());
    let alt = Keys {
        alt: true,
        ..Keys::default()
    };
    let (a, b) = drag(&mut v, alt);
    assert!(
        ((b - 2.0) - (a - 1.5)).abs() < 0.02,
        "moved by the same amount: {a} {b}"
    );
}

#[test]
fn the_volume_view_edits_volume_and_leaves_the_speed() {
    let (mut v, ids) = lines_view();
    press(&mut v, Btn::S(SAct::VolumeView(true)));
    draw(&mut v);
    let line = v.ed.chart.timing_point(ids[1]).unwrap().clone();
    let (x, y) = (
        v.x_of(2000.0),
        v.val_y(f64::from(line.volume), v.graph_range()),
    );
    v.mouse_down(x, y, Keys::default(), None);
    v.mouse_move(x, y + 15.0, Keys::default());
    v.mouse_move(x, y + 30.0, Keys::default());
    v.mouse_up(x, y + 30.0, Keys::default());
    let now = v.ed.chart.timing_point(ids[1]).unwrap().clone();
    assert!(
        now.volume < line.volume,
        "{} -> {}",
        line.volume,
        now.volume
    );
    assert_eq!(now.sv(), line.sv());
    assert_eq!(now.time, line.time);
    assert!(v.ed.undo());
    assert_eq!(v.ed.chart.timing_point(ids[1]).unwrap().volume, line.volume);
    draw(&mut v);
}

#[test]
fn a_number_of_the_sv_tool_is_typed_and_stepped() {
    let mut v = view();
    v.run(Cmd::Mode(Mode::Timing), None);
    press(&mut v, Btn::S(SAct::Tab(1)));
    draw(&mut v);
    press(&mut v, Btn::Edit(Field::S(SF::Offset)));
    for k in [KeyCode::Minus, KeyCode::Digit2, KeyCode::Enter] {
        v.key(k, false, Keys::default(), None);
    }
    assert_eq!(v.svt.params.offset, -2);
    press(&mut v, Btn::Inc(Field::S(SF::Offset)));
    assert_eq!(v.svt.params.offset, -1);
    press(&mut v, Btn::S(SAct::Shape(2)));
    press(&mut v, Btn::Inc(Field::S(SF::Exponent)));
    assert!(matches!(v.svt.params.shape, Shape::Between(Curve::Exp(n)) if (n - 0.6).abs() < 1e-9));
    draw(&mut v);
}

#[test]
fn a_box_in_the_graph_selects_lines_and_they_drag_together_as_one_undo() {
    let (mut v, ids) = lines_view();
    let g = v.layout.graph;
    // A box around all three dots.
    let (a, b) = (
        (v.x_of(900.0), g[1] + 4.0),
        (v.x_of(3100.0), g[1] + g[3] - 4.0),
    );
    v.mouse_down(a.0, a.1, Keys::default(), None);
    v.mouse_move(b.0, b.1, Keys::default());
    draw(&mut v);
    v.mouse_up(b.0, b.1, Keys::default());
    let mut got = v.selected_lines();
    got.sort_unstable();
    for id in &ids {
        assert!(got.contains(id), "{got:?}");
    }
    draw(&mut v);
    // Drag the middle one right and up: every selected line follows, in one step.
    let range = v.graph_range();
    let mid = v.ed.chart.timing_point(ids[1]).unwrap().clone();
    let (px, py) = (v.x_of(mid.time), v.sv_y(mid.sv(), range));
    let t0: Vec<f64> = ids
        .iter()
        .map(|i| v.ed.chart.timing_point(*i).unwrap().time)
        .collect();
    let sv0: Vec<f64> = ids
        .iter()
        .map(|i| v.ed.chart.timing_point(*i).unwrap().sv())
        .collect();
    v.mouse_down(px, py, Keys::default(), None);
    for i in 1..=5 {
        v.mouse_move(px + 5.0 * i as f32, py - 4.0 * i as f32, Keys::default());
    }
    v.mouse_up(px + 25.0, py - 20.0, Keys::default());
    for (i, id) in ids.iter().enumerate() {
        let p = v.ed.chart.timing_point(*id).unwrap();
        assert!(p.time > t0[i], "line {i} moved later");
        assert!(p.sv() > sv0[i], "line {i} got faster");
    }
    assert!(v.ed.undo());
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(v.ed.chart.timing_point(*id).unwrap().time, t0[i]);
    }
    assert!(matches!(v.drag, Drag::None) && v.g_frozen.is_none());
}

#[test]
fn shift_click_adds_to_the_selection_and_the_tools_set_scale_and_ramp() {
    let (mut v, ids) = lines_view();
    let range = v.graph_range();
    let at = |v: &View, id: u64| {
        let p = v.ed.chart.timing_point(id).unwrap();
        (v.x_of(p.time), v.sv_y(p.sv(), range))
    };
    let shift = Keys {
        shift: true,
        ..Keys::default()
    };
    // (A plain click on a dot of a curve would pick the whole curve; Shift takes single lines.)
    for id in &ids {
        let (x, y) = at(&v, *id);
        v.mouse_down(x, y, shift, None);
        v.mouse_up(x, y, shift);
    }
    assert_eq!(v.selected_lines().len(), 3);
    let c = draw(&mut v);
    assert!(!c.shapes.is_empty(), "the tools panel draws");
    let sv = |v: &View, i: usize| v.ed.chart.timing_point(ids[i]).unwrap().sv();
    // One typed speed and one volume for all of them; a red line among them keeps its BPM.
    let red =
        v.ed.chart
            .timing
            .iter()
            .find(|p| p.is_red())
            .unwrap()
            .clone();
    v.sel_extra.insert(red.id);
    let k = Keys::default();
    press(&mut v, Btn::Edit(Field::Sv));
    for key in [
        KeyCode::Digit1,
        KeyCode::Period,
        KeyCode::Digit5,
        KeyCode::Enter,
    ] {
        v.key(key, false, k, None);
    }
    press(&mut v, Btn::Edit(Field::Volume));
    for key in [KeyCode::Digit3, KeyCode::Digit5, KeyCode::Enter] {
        v.key(key, false, k, None);
    }
    assert!((0..3).all(|i| (sv(&v, i) - 1.5).abs() < 1e-9));
    let vol = |v: &View, i: usize| v.ed.chart.timing_point(ids[i]).unwrap().volume;
    assert!((0..3).all(|i| vol(&v, i) == 35));
    let now = v.ed.chart.timing_point(red.id).unwrap();
    assert_eq!((now.beat_length, now.volume), (red.beat_length, 35));
    v.sel_extra.remove(&red.id);
    press(&mut v, Btn::Inc(Field::Volume));
    assert!((0..3).all(|i| vol(&v, i) == 40));
    draw(&mut v);
    assert!(v.buttons.iter().any(|(_, b)| *b == Btn::Kiai));
    // The ramps and multiplying live in the SV tool, one press away.
    press(&mut v, Btn::S(SAct::Tab(1)));
    assert_eq!(v.svt.tab, 1);
    press(&mut v, Btn::T(TAct::Copy));
    v.ed.time = 20000.0;
    press(&mut v, Btn::T(TAct::Paste));
    assert_eq!(v.ed.chart.timing.iter().filter(|p| !p.is_red()).count(), 7);
    press(&mut v, Btn::T(TAct::Delete));
    assert_eq!(v.ed.chart.timing.iter().filter(|p| !p.is_red()).count(), 4);
    assert!(v.selected_lines().is_empty());
}

#[test]
fn a_value_can_be_typed_into_a_timing_line() {
    let mut v = view();
    draw(&mut v);
    v.sel_line = Some(v.ed.chart.timing[0].id);
    v.press(Btn::Edit(Field::Bpm), Keys::default(), None);
    for k in [KeyCode::Digit1, KeyCode::Digit8, KeyCode::Digit0] {
        v.key(k, false, Keys::default(), None);
    }
    v.key(KeyCode::Enter, false, Keys::default(), None);
    assert_eq!(v.ed.chart.timing[0].bpm(), Some(180.0));
    // Not allowed: a zero velocity.
    v.sel_line = Some(v.ed.chart.timing[1].id);
    v.press(Btn::Edit(Field::Sv), Keys::default(), None);
    v.key(KeyCode::Digit0, false, Keys::default(), None);
    v.key(KeyCode::Enter, false, Keys::default(), None);
    assert_eq!(v.ed.chart.timing[1].sv(), 2.0);
}

#[test]
fn a_snap_preset_limits_the_wheel_and_the_snap_follows_to_its_nearest() {
    let ctrl = Keys {
        ctrl: true,
        ..Keys::default()
    };
    let mut v = view();
    v.ed.snap = 4;
    // Make 1/3 1/6 1/12 through the popover.
    press(&mut v, Btn::Snap(SnapAct::Open));
    assert!(v.snap_pop.is_some());
    press(&mut v, Btn::Snap(SnapAct::New));
    for d in [12, 3, 6] {
        press(&mut v, Btn::Snap(SnapAct::Draft(d)));
    }
    press(&mut v, Btn::Snap(SnapAct::Create));
    assert_eq!(v.snap_presets.len(), 1);
    assert_eq!(v.snap_presets[0].name, "1/3 1/6 1/12");
    assert_eq!(v.snap_active, Some(0));
    assert!(v.snap_dirty);
    assert_eq!(v.ed.snap, 3, "4 is not in it: the nearest is 3");
    v.wheel(1, ctrl);
    assert_eq!(v.ed.snap, 6);
    v.wheel(5, ctrl);
    assert_eq!(v.ed.snap, 12, "stops at its finest");
    v.wheel(-1, ctrl);
    v.wheel(-1, ctrl);
    v.wheel(-1, ctrl);
    assert_eq!(v.ed.snap, 3, "and at its coarsest");
    // Back to All: the full list again.
    press(&mut v, Btn::Snap(SnapAct::All));
    v.wheel(1, ctrl);
    assert_eq!(v.ed.snap, 4);
    // Deleting asks first: Delete once, then Keep it, and the preset stays.
    press(&mut v, Btn::Snap(SnapAct::Preset(0)));
    if v.snap_pop.is_none() {
        press(&mut v, Btn::Snap(SnapAct::Open));
    }
    press(&mut v, Btn::Snap(SnapAct::Delete));
    assert_eq!(v.snap_presets.len(), 1, "one press only asks");
    assert!(v.snap_pop.as_ref().is_some_and(|p| p.deleting));
    press(&mut v, Btn::Snap(SnapAct::Cancel));
    press(&mut v, Btn::Snap(SnapAct::Delete));
    assert_eq!(v.snap_presets.len(), 1, "Keep it disarmed the first press");
    // A second press deletes it, and the preset in use falls back to All.
    press(&mut v, Btn::Snap(SnapAct::Delete));
    assert!(v.snap_presets.is_empty());
    assert_eq!(v.snap_active, None);
    // What the config holds loads back, a name that is gone means All.
    v.set_snap_presets(&["1,2,4,8|Basic".to_string()], "Basic");
    assert_eq!(v.snap_active, Some(0));
    assert_eq!(
        v.snap_config(),
        (vec!["1,2,4,8|Basic".to_string()], "Basic".to_string())
    );
    v.set_snap_presets(&["1,2,4,8|Basic".to_string()], "Gone");
    assert_eq!(v.snap_active, None);
}

#[test]
fn the_snap_popover_closes_on_esc_and_outside_clicks_and_leaves_keys_alone() {
    let mut v = view();
    // Closed, Esc is not its business.
    assert!(v.snap_pop.is_none());
    press(&mut v, Btn::Snap(SnapAct::Open));
    draw(&mut v);
    assert!(
        v.buttons
            .iter()
            .any(|(_, b)| *b == Btn::Snap(SnapAct::Div(4))),
        "the snaps are offered"
    );
    let [px, py, pw, ph] = v.snap_pop.as_ref().unwrap().rect;
    assert!(pw > 0.0 && ph > 0.0);
    // A click on a bare spot of the popover keeps it open.
    click(&mut v, px + pw - 2.0, py + ph - 2.0);
    assert!(v.snap_pop.is_some());
    // Picking a division directly works and keeps it open.
    let r = v
        .buttons
        .iter()
        .find(|(_, b)| *b == Btn::Snap(SnapAct::Div(8)))
        .unwrap()
        .0;
    click(&mut v, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    assert_eq!(v.ed.snap, 8);
    assert!(v.snap_pop.is_some());
    v.key(KeyCode::Escape, false, Keys::default(), None);
    assert!(v.snap_pop.is_none(), "Esc closes it");
    press(&mut v, Btn::Snap(SnapAct::Open));
    click(&mut v, 5.0, 470.0);
    assert!(v.snap_pop.is_none(), "so does a click outside");
    // Closed, the number keys still change the snap.
    v.key(
        KeyCode::Digit3,
        false,
        Keys {
            shift: true,
            ..Keys::default()
        },
        None,
    );
    assert_eq!(v.ed.snap, 3);
}

#[test]
fn the_timing_window_selects_seeks_and_leaves_the_timeline_alive() {
    let mut v = view();
    press(&mut v, Btn::C(Cmd::TimingList));
    assert!(v.tw);
    draw(&mut v);
    assert!(v.windowed());
    let [_, wy, _, wh] = v.layout.window;
    assert!(
        v.layout.timeline[1] > wy + wh,
        "the timeline sits under the window"
    );
    let green =
        v.ed.chart
            .timing
            .iter()
            .find(|p| !p.is_red())
            .unwrap()
            .clone();
    let row = |v: &View, id: u64| {
        v.buttons
            .iter()
            .find(|(_, b)| *b == Btn::Line(id))
            .map(|(r, _)| *r)
            .unwrap()
    };
    let r = row(&v, green.id);
    click(&mut v, r[0] + 5.0, r[1] + 5.0);
    assert_eq!(v.sel_line, Some(green.id));
    assert_eq!(v.ed.time, green.time);
    // Ctrl adds the red row, Shift takes the range between.
    draw(&mut v);
    let red = v.ed.chart.timing.iter().find(|p| p.is_red()).unwrap().id;
    let r = row(&v, red);
    v.mouse_down(
        r[0] + 5.0,
        r[1] + 5.0,
        Keys {
            ctrl: true,
            ..Keys::default()
        },
        None,
    );
    v.mouse_up(r[0] + 5.0, r[1] + 5.0, Keys::default());
    assert_eq!(v.selected_lines().len(), 2);
    // The filter chips narrow the table.
    press(&mut v, Btn::TwFilter(1));
    assert!(
        v.tw_ids()
            .iter()
            .all(|id| v.ed.chart.timing_point(*id).unwrap().is_red())
    );
    press(&mut v, Btn::TwFilter(0));
    // The timeline still takes presses while the window is open: a note is selected.
    draw(&mut v);
    let o = v.ed.chart.objects[0].clone();
    let (x, y) = (v.x_of(o.time), lane_y(&v));
    click(&mut v, x, y);
    assert!(v.ed.selection.contains(&o.id));
    // Esc closes the window; so does the Close button.
    v.key(KeyCode::Escape, false, Keys::default(), None);
    assert!(!v.tw);
    press(&mut v, Btn::C(Cmd::TimingList));
    press(&mut v, Btn::C(Cmd::TimingList));
    assert!(!v.tw);
}

#[test]
fn the_timing_window_takes_copy_paste_and_delete_keys_on_any_page() {
    let mut v = view();
    assert_eq!(v.mode, Mode::Compose);
    press(&mut v, Btn::C(Cmd::TimingList));
    draw(&mut v);
    let greens = |v: &View| v.ed.chart.timing.iter().filter(|p| !p.is_red()).count();
    let ids: Vec<u64> =
        v.ed.chart
            .timing
            .iter()
            .filter(|p| !p.is_red())
            .map(|p| p.id)
            .collect();
    let n = ids.len();
    v.sel_line = Some(ids[0]);
    v.sel_extra = ids.iter().copied().collect();
    // Lines selected in F6 on the Compose page: Ctrl+C copies them, not the notes.
    v.key(KeyCode::KeyC, false, ctrl(), None);
    assert_eq!(v.status, format!("copied {n} lines"));
    v.ed.time = 20000.0;
    v.key(KeyCode::KeyV, false, ctrl(), None);
    assert_eq!(v.status, format!("pasted {n} lines"));
    assert_eq!(greens(&v), 2 * n);
    // Ctrl+A selects every line, Delete removes the selected ones.
    v.key(KeyCode::KeyA, false, ctrl(), None);
    assert_eq!(v.selected_lines().len(), v.ed.chart.timing.len());
    v.select_line(None);
    v.sel_line = Some(ids[0]);
    key(&mut v, KeyCode::Delete);
    assert_eq!(greens(&v), 2 * n - 1);
    // With F6 closed the keys go back to the notes.
    v.key(KeyCode::Escape, false, Keys::default(), None);
    v.ed.select_all();
    v.key(KeyCode::KeyC, false, ctrl(), None);
    assert_eq!(
        v.status,
        format!(
            "copied {} (00:01:000 - on the clipboard)",
            v.ed.chart.objects.len()
        )
    );
}

#[test]
fn the_timing_window_edits_every_selected_line() {
    let mut v = view();
    press(&mut v, Btn::C(Cmd::TimingList));
    draw(&mut v);
    let all: Vec<u64> = v.ed.chart.timing.iter().map(|p| p.id).collect();
    v.sel_line = all.last().copied();
    v.sel_extra = all.iter().copied().collect();
    press(&mut v, Btn::Inc(Field::Volume));
    let vols: Vec<i32> = v.ed.chart.timing.iter().map(|p| p.volume).collect();
    assert!(vols.windows(2).all(|w| w[0] == w[1]), "{vols:?}");
    let set = v.ed.chart.timing[0].sample_set;
    press(&mut v, Btn::Inc(Field::Sample));
    let want = (set + 1).rem_euclid(4);
    assert!(v.ed.chart.timing.iter().all(|p| p.sample_set == want));
    // The index belongs to the same group; one undo takes back one edit.
    let idx = v.ed.chart.timing[0].sample_index;
    press(&mut v, Btn::Inc(Field::Index));
    assert!(v.ed.chart.timing.iter().all(|p| p.sample_index == idx + 1));
    v.ed.undo();
    assert!(v.ed.chart.timing.iter().all(|p| p.sample_index == idx));
}

#[test]
fn the_timing_window_scrolls_and_follows_the_selection() {
    let mut v = view();
    for i in 0..40 {
        let _ =
            v.ed.chart
                .insert_timing(crate::editor::chart::TimingPoint::green(
                    5000.0 + i as f64 * 100.0,
                    1.0,
                ));
    }
    press(&mut v, Btn::C(Cmd::TimingList));
    draw(&mut v);
    let rows = v.tw_rows();
    let n = v.tw_ids().len();
    assert!(n > rows);
    v.mouse_move(100.0, 100.0, Keys::default());
    v.wheel(-2, Keys::default());
    assert_eq!(v.tw_scroll, 6);
    // Walking down past the last visible row scrolls the table along.
    let first = v.tw_ids()[0];
    v.pick_row(first, Keys::default(), None);
    for _ in 0..rows + 3 {
        assert!(v.tw_key(KeyCode::ArrowDown, Keys::default(), None));
        draw(&mut v);
    }
    let at = v
        .tw_ids()
        .iter()
        .position(|i| Some(*i) == v.sel_line)
        .unwrap();
    assert!(at >= v.tw_scroll && at < v.tw_scroll + rows);
    // The scroll bar drags.
    let [bx, by, bw, bh] = v.tw_bar;
    assert!(bh > 0.0);
    v.mouse_down(bx + bw / 2.0, by + bh, Keys::default(), None);
    assert_eq!(v.tw_scroll, n - rows);
    v.mouse_up(bx, by, Keys::default());
}

fn red_id(v: &View) -> u64 {
    v.ed.chart.timing.iter().find(|p| p.is_red()).unwrap().id
}

#[test]
fn the_timing_panel_moves_a_red_line_by_bars_and_beats_one_undo_step_each() {
    let mut v = view();
    v.run(Cmd::Mode(Mode::Timing), None);
    let id = red_id(&v);
    v.select_line(Some(id));
    let notes: Vec<f64> = v.ed.chart.objects.iter().map(|o| o.time).collect();
    let time = |v: &View| v.ed.chart.timing_point(id).unwrap().time;
    press(&mut v, Btn::T(TAct::Bars(1)));
    assert_eq!(time(&v), 2000.0, "a bar of 4 beats of 500 ms");
    press(&mut v, Btn::T(TAct::Beats(-1)));
    assert_eq!(time(&v), 1500.0);
    press(&mut v, Btn::T(TAct::Ms(10)));
    press(&mut v, Btn::T(TAct::Ms(-1)));
    assert_eq!(time(&v), 1509.0);
    let after: Vec<f64> = v.ed.chart.objects.iter().map(|o| o.time).collect();
    assert_eq!(after, notes, "the notes stay where they are");
    // One undo per press.
    v.ed.undo();
    assert_eq!(time(&v), 1510.0);
    v.ed.undo();
    v.ed.undo();
    assert_eq!(time(&v), 2000.0);
    // Back before the song starts is allowed.
    press(&mut v, Btn::T(TAct::Bars(-2)));
    assert_eq!(time(&v), -2000.0);
}

#[test]
fn the_timing_panel_changes_the_bpm_by_steps_and_a_time_can_be_typed_negative() {
    let mut v = view();
    v.run(Cmd::Mode(Mode::Timing), None);
    let id = red_id(&v);
    v.select_line(Some(id));
    let bpm = |v: &View| v.ed.chart.timing_point(id).unwrap().bpm().unwrap();
    assert_eq!(bpm(&v), 120.0);
    press(&mut v, Btn::T(TAct::Bpm(100)));
    assert!((bpm(&v) - 121.0).abs() < 1e-9);
    press(&mut v, Btn::T(TAct::Bpm(-1)));
    assert!((bpm(&v) - 120.99).abs() < 1e-6);
    press(&mut v, Btn::T(TAct::BpmTimes(true)));
    assert!((bpm(&v) - 241.98).abs() < 1e-6);
    press(&mut v, Btn::T(TAct::BpmTimes(false)));
    assert!((bpm(&v) - 120.99).abs() < 1e-6);
    // Typing a time before zero.
    v.typing = Some((Field::Time, "-120".to_string()));
    v.commit_typing();
    assert_eq!(v.ed.chart.timing_point(id).unwrap().time, -120.0);
    // The - and + step it by a millisecond, past zero too.
    v.change(Field::Time, -1.0, Keys::default());
    assert_eq!(v.ed.chart.timing_point(id).unwrap().time, -121.0);
    // The green line after it is not a red line: the buttons refuse it.
    let green = v.ed.chart.timing.iter().find(|p| !p.is_red()).unwrap().id;
    v.select_line(Some(green));
    press(&mut v, Btn::T(TAct::Bars(1)));
    assert_eq!(v.ed.chart.timing_point(green).unwrap().time, 4000.0);
}

#[test]
fn a_typed_bpm_reaches_the_file_on_ctrl_s_and_on_save_and_exit() {
    let ctrl = Keys {
        ctrl: true,
        ..Keys::default()
    };
    let type_bpm = |v: &mut View, digits: &[KeyCode]| {
        v.run(Cmd::Mode(Mode::Timing), None);
        let id = red_id(v);
        v.select_line(Some(id));
        v.press(Btn::Edit(Field::Bpm), Keys::default(), None);
        for k in digits {
            v.key(*k, false, Keys::default(), None);
        }
        id
    };
    let saved_bpm = |v: &View| {
        let again = View::open(v.ed.path.clone(), 0).unwrap();
        let id = red_id(&again);
        again.ed.chart.timing_point(id).unwrap().bpm().unwrap()
    };
    let digits = [KeyCode::Digit1, KeyCode::Digit7, KeyCode::Digit4];
    // Ctrl+S in the middle of typing takes the number and saves it.
    let mut v = view();
    let id = type_bpm(&mut v, &digits);
    v.key(KeyCode::KeyS, false, ctrl, None);
    assert!(v.typing.is_none());
    assert_eq!(v.ed.chart.timing_point(id).unwrap().bpm(), Some(174.0));
    assert!(!v.ed.modified(), "{}", v.status);
    assert_eq!(saved_bpm(&v), 174.0);
    // Leaving with a number typed asks about it, and Save and exit writes it.
    let mut v = view();
    type_bpm(&mut v, &digits);
    v.run(Cmd::Leave, None);
    assert_eq!(v.modal, Some(Modal::Leave));
    v.run(Cmd::LeaveSave, None);
    assert!(v.exit);
    assert_eq!(saved_bpm(&v), 174.0);
    // The step buttons reach a whole BPM from a detected one a hair off it.
    let mut v = view();
    let id = type_bpm(&mut v, &[KeyCode::Digit1, KeyCode::Digit7, KeyCode::Digit3]);
    v.key(KeyCode::Period, false, Keys::default(), None);
    for _ in 0..2 {
        v.key(KeyCode::Digit9, false, Keys::default(), None);
    }
    v.key(KeyCode::Digit8, false, Keys::default(), None);
    v.key(KeyCode::Enter, false, Keys::default(), None);
    let bpm = |v: &View| v.ed.chart.timing_point(id).unwrap().bpm().unwrap();
    assert!((bpm(&v) - 173.998).abs() < 1e-9, "{} {}", bpm(&v), v.status);
    press(&mut v, Btn::T(TAct::Bpm(1)));
    assert!((bpm(&v) - 174.0).abs() < 1e-9, "{}", bpm(&v));
}

#[test]
fn the_metronome_follows_every_red_line_and_its_key_toggles_it() {
    let mut v = view();
    v.run(Cmd::Mode(Mode::Timing), None);
    assert!(!v.metronome);
    v.key(KeyCode::KeyT, false, Keys::default(), None);
    assert!(v.metronome);
    // A faster red line in 3/4 further on; the green line in between is no section.
    let id = v.ed.add_red(8000.0, 180.0).unwrap();
    v.ed.edit_timing(id, |p| p.meter = 3, false).unwrap();
    let s = v.click_sections();
    assert_eq!(s.len(), 2);
    assert_eq!((s[0].time, s[0].beat, s[0].per_bar), (0.0, 500.0, 4));
    assert_eq!(s[1].time, 8000.0);
    assert!((s[1].beat - 60_000.0 / 180.0).abs() < 1e-9);
    assert_eq!(s[1].per_bar, 3);
    // Playing: an edit of the timing has the music cut out again with the new clicks.
    v.playing = Some((Instant::now(), 0.0));
    v.reseek = false;
    v.mark_stale();
    assert!(v.reseek);
    v.key(KeyCode::KeyT, false, Keys::default(), None);
    assert!(!v.metronome);
}
