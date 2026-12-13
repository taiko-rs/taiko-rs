use winit::keyboard::KeyCode;

use super::super::clips;
use super::super::cmd::Cmd;
use super::super::keys::{KAct, KF};
use super::super::motion;
use super::super::nodes::{self, NAct};
use super::super::panel::{GFlag, GParam};
use super::super::{Btn, Drag, Field, Keys, Mode, View, hint_lines, inside};
use super::{click, clips_view, draw, key, nodes_view, press, view};
use crate::editor::state::Tool;
use crate::editor::tools::{GimmickTool, Target};
use crate::hit::Canvas;
use crate::tko::graph::Kind;

#[test]
fn the_gimmick_panel_applies_previews_and_cancels() {
    let mut v = view();
    press(&mut v, Btn::C(Cmd::Mode(Mode::Gimmicks)));
    assert_eq!(v.mode, Mode::Gimmicks);
    v.ed.time = 4000.0;
    let lines = v.ed.chart.timing.len();
    press(&mut v, Btn::GTool(GimmickTool::FakeNote));
    press(&mut v, Btn::GApply(Target::Playhead(true)));
    assert!(v.ed.chart.timing.len() > lines, "{}", v.status);
    assert!(!v.g_pending);
    assert!(v.ed.undo());
    // A preview can be cancelled, and kept.
    press(&mut v, Btn::GPreview);
    assert!(v.g_pending);
    press(&mut v, Btn::GCancel);
    assert_eq!(v.ed.chart.timing.len(), lines);
    press(&mut v, Btn::GPreview);
    press(&mut v, Btn::GKeep);
    assert!(!v.g_pending && v.ed.chart.timing.len() > lines);
    draw(&mut v);
}

#[test]
fn the_panels_numbers_and_switches_change_what_a_tool_writes() {
    let mut v = view();
    press(&mut v, Btn::GStep(GParam::GimmickBpm, 1));
    assert_eq!(v.ed.gimmick.gimmick_bpm, 61_000.0);
    press(&mut v, Btn::GStep(GParam::KatSpacing, 1));
    assert_eq!(
        (v.ed.gimmick.kat_spacing1_ms, v.ed.gimmick.kat_spacing2_ms),
        (2, 4)
    );
    press(&mut v, Btn::GFlag(GFlag::Hide));
    assert!(!v.ed.gimmick.hide_note);
}

#[test]
fn several_keys_are_picked_moved_copied_eased_and_deleted_together() {
    use crate::tko::track::Ease;
    let mut v = view();
    press(&mut v, Btn::GPage(2));
    draw(&mut v);
    press(&mut v, Btn::K(KAct::MakeTko));
    press(&mut v, Btn::K(KAct::Prop(3)));
    draw(&mut v);
    let g = v.layout.graph;
    let track = |v: &View| v.ed.track_of(v.subject()).unwrap().keys.clone();
    // Four keys, one click each.
    for x in [300.0, 380.0, 460.0, 540.0] {
        click(&mut v, x, g[1] + 30.0);
    }
    assert_eq!(track(&v).len(), 4);
    draw(&mut v);
    // A box over the first three picks them; the fourth stays out.
    let k = Keys::default();
    v.mouse_down(290.0, g[1] + 5.0, k, None);
    v.mouse_move(470.0, g[3] + g[1] - 5.0, k);
    draw(&mut v);
    v.mouse_up(470.0, g[3] + g[1] - 5.0, k);
    assert_eq!(v.picked_keys(), [0, 1, 2], "{}", v.status);
    // Shift+click takes one out, and back in.
    let shift = Keys {
        shift: true,
        ..Keys::default()
    };
    let at = |v: &View, i: usize| {
        let key = track(v)[i];
        (v.x_of(key.t), v.key_y(key.v, v.key_range()))
    };
    let (x1, y1) = at(&v, 1);
    v.mouse_down(x1, y1, shift, None);
    v.mouse_up(x1, y1, shift);
    assert_eq!(v.picked_keys(), [0, 2]);
    v.mouse_down(x1, y1, shift, None);
    v.mouse_up(x1, y1, shift);
    assert_eq!(v.picked_keys(), [0, 1, 2]);
    // Dragging one moves all three by as much, as one undo step.
    let before = track(&v);
    let (x0, y0) = at(&v, 0);
    v.mouse_down(x0, y0, k, None);
    v.mouse_move(x0 + 30.0, y0, k);
    v.mouse_move(x0 + 60.0, y0, k);
    v.mouse_up(x0 + 60.0, y0, k);
    let after = track(&v);
    assert_eq!(after.len(), 4);
    let dt = after[0].t - before[0].t;
    assert!(dt > 0.0);
    for i in 0..3 {
        assert!((after[i].t - before[i].t - dt).abs() < 1e-6, "{after:?}");
    }
    assert_eq!(after[3].t, before[3].t, "the key not picked stays");
    assert_eq!(v.picked_keys(), [0, 1, 2], "still picked after the move");
    assert!(v.ed.undo());
    assert_eq!(track(&v), before);
    v.pick_keys(vec![0, 1, 2], Some(0));
    // A click on one of them (no drag) picks it alone.
    v.mouse_down(x1, y1, k, None);
    v.mouse_up(x1, y1, k);
    assert_eq!(v.picked_keys(), [1]);
    // Ctrl+drag lays copies and leaves the originals.
    v.pick_keys(vec![0, 1], Some(0));
    let ctrl = Keys {
        ctrl: true,
        ..Keys::default()
    };
    v.mouse_down(x0, y0, ctrl, None);
    v.mouse_move(x0 + 400.0, y0, ctrl);
    v.mouse_up(x0 + 400.0, y0, ctrl);
    assert_eq!(track(&v).len(), 6, "{:?}", track(&v));
    assert_eq!(v.picked_keys().len(), 2, "the copies are picked");
    assert!(v.ed.undo());
    assert_eq!(track(&v), before);
    // Ctrl+click takes a key in.
    v.pick_keys(vec![0], Some(0));
    let (x3, y3) = at(&v, 3);
    v.mouse_down(x3, y3, ctrl, None);
    v.mouse_up(x3, y3, ctrl);
    assert_eq!(v.picked_keys(), [0, 3]);
    // The ease picked goes on every key picked.
    let cubic = Ease::ALL.iter().position(|e| *e == Ease::CubicOut).unwrap() as u8;
    press(&mut v, Btn::K(KAct::SetEase(cubic)));
    let eases: Vec<Ease> = track(&v).iter().map(|k| k.ease).collect();
    assert_eq!(eases[0], Ease::CubicOut);
    assert_eq!(eases[3], Ease::CubicOut);
    assert_eq!(eases[1], before[1].ease);
    // Ctrl+C / Ctrl+V lay both at the playhead, as far apart, and pick them.
    v.run(Cmd::CopyNotes, None);
    v.ed.time = 8000.0;
    v.run(Cmd::Paste, None);
    let now = track(&v);
    assert_eq!(now.len(), 6, "{now:?}");
    let laid: Vec<f64> = v.picked_keys().iter().map(|&i| now[i].t).collect();
    let at0 = v.ed.snapped(8000.0);
    assert_eq!(laid, [at0, at0 + (before[3].t - before[0].t)]);
    // Ctrl+A picks every key of the track; Delete removes them all as one step.
    v.run(Cmd::SelectAll, None);
    assert_eq!(v.picked_keys().len(), 6);
    v.run(Cmd::Delete, None);
    assert!(v.ed.track_of(v.subject()).is_none_or(|t| t.is_empty()));
    assert!(v.ed.undo());
    assert_eq!(track(&v).len(), 6);
    let _ = std::fs::remove_file(&v.ed.path);
}

#[test]
fn a_keys_ease_is_picked_from_a_list_not_cycled() {
    use crate::tko::track::Ease;
    let mut v = view();
    press(&mut v, Btn::GPage(2));
    draw(&mut v);
    press(&mut v, Btn::K(KAct::MakeTko));
    press(&mut v, Btn::K(KAct::Prop(3)));
    draw(&mut v);
    let g = v.layout.graph;
    click(&mut v, 300.0, g[1] + 20.0);
    click(&mut v, 500.0, g[1] + 50.0);
    let keys = v.ed.track_of(v.subject()).unwrap().keys.clone();
    assert_eq!(v.k_sel, Some(1));
    // Ease opens a list of every ease, Step too.
    draw(&mut v);
    press(&mut v, Btn::K(KAct::Ease));
    assert!(
        v.fx_drop.is_some_and(|d| d.0 == clips::KEY_EASE_DROP),
        "Ease opens a list"
    );
    draw(&mut v);
    let offered: Vec<u8> = v
        .buttons
        .iter()
        .filter_map(|(_, b)| match b {
            Btn::K(KAct::SetEase(i)) => Some(*i),
            _ => None,
        })
        .collect();
    assert_eq!(offered.len(), Ease::ALL.len(), "every ease, once");
    assert_eq!(
        v.ed.track_of(v.subject()).unwrap().keys[1].ease,
        keys[1].ease,
        "opening the list changes nothing"
    );
    let cubic = Ease::ALL.iter().position(|e| *e == Ease::CubicOut).unwrap() as u8;
    let r = v
        .buttons
        .iter()
        .find(|(_, b)| *b == Btn::K(KAct::SetEase(cubic)))
        .unwrap()
        .0;
    click(&mut v, r[0] + 3.0, r[1] + 3.0);
    assert!(v.fx_drop.is_none(), "it closes");
    assert_eq!(
        v.ed.track_of(v.subject()).unwrap().keys[1].ease,
        Ease::CubicOut
    );
    // Pressing Ease again with the list open closes it.
    draw(&mut v);
    let r = v
        .buttons
        .iter()
        .find(|(_, b)| *b == Btn::K(KAct::Ease))
        .unwrap()
        .0;
    click(&mut v, r[0] + 3.0, r[1] + 3.0);
    assert!(v.fx_drop.is_some());
    draw(&mut v);
    click(&mut v, r[0] + 3.0, r[1] + 3.0);
    assert!(v.fx_drop.is_none(), "a second press closes it");
    // With no key picked, the ease picked is the next key's.
    v.k_sel = None;
    let step = Ease::ALL.iter().position(|e| *e == Ease::Step).unwrap() as u8;
    press(&mut v, Btn::K(KAct::SetEase(step)));
    assert_eq!(v.k_ease, Ease::Step);
    press(&mut v, Btn::K(KAct::KeyHere));
    assert!(
        v.ed.track_of(v.subject())
            .unwrap()
            .keys
            .iter()
            .any(|k| k.ease == Ease::Step)
    );
    let _ = std::fs::remove_file(&v.ed.path);
}

#[test]
fn the_keyframe_page_makes_a_tko_and_keys_a_track() {
    use crate::editor::keyframes::Subject;
    use crate::tko::gimmick::FieldProp;
    use crate::tko::track::Ease;
    let mut v = view();
    press(&mut v, Btn::GPage(2));
    assert_eq!(v.mode, Mode::Effects);
    draw(&mut v);
    assert!(!v.ed.is_tko());
    // A click on a plain chart's graph still means a green line, not a key.
    press(&mut v, Btn::K(KAct::MakeTko));
    assert!(v.ed.is_tko(), "{}", v.status);
    assert!(v.ed.path.extension().is_some_and(|e| e == "tko"));
    press(&mut v, Btn::K(KAct::Prop(3)));
    assert_eq!(v.subject(), Subject::Field(FieldProp::Zoom));
    draw(&mut v);
    // Click the graph twice: two keys on the zoom track.
    let g = v.layout.graph;
    click(&mut v, 300.0, g[1] + 20.0);
    click(&mut v, 500.0, g[1] + 50.0);
    let keys = v.ed.track_of(v.subject()).unwrap().keys.clone();
    assert_eq!(keys.len(), 2);
    assert!(keys[0].t < keys[1].t);
    assert_eq!(v.k_sel, Some(1));
    // Drag the second key: one undo step.
    v.mouse_down(500.0, g[1] + 50.0, Keys::default(), None);
    v.mouse_move(560.0, g[1] + 30.0, Keys::default());
    v.mouse_up(560.0, g[1] + 30.0, Keys::default());
    let moved = v.ed.track_of(v.subject()).unwrap().keys[1];
    assert!(moved.t > keys[1].t);
    assert!(v.ed.undo());
    assert_eq!(v.ed.track_of(v.subject()).unwrap().keys[1].t, keys[1].t);
    // The easing of the selected key (from the list, see the test below), then its value,
    // then deleting it.
    let cubic = Ease::ALL.iter().position(|e| *e == Ease::CubicOut).unwrap() as u8;
    press(&mut v, Btn::K(KAct::SetEase(cubic)));
    assert_eq!(
        v.ed.track_of(v.subject()).unwrap().keys[1].ease,
        Ease::CubicOut
    );
    press(&mut v, Btn::Inc(Field::Key(KF::Value)));
    assert!(v.ed.track_of(v.subject()).unwrap().keys[1].v > keys[1].v);
    // Its value typed, and Enter puts it in.
    draw(&mut v);
    press(&mut v, Btn::Edit(Field::Key(KF::Value)));
    for k in [
        KeyCode::Digit1,
        KeyCode::Period,
        KeyCode::Digit2,
        KeyCode::Digit5,
    ] {
        v.key(k, false, Keys::default(), None);
    }
    v.key(KeyCode::Enter, false, Keys::default(), None);
    assert_eq!(v.ed.track_of(v.subject()).unwrap().keys[1].v, 1.25);
    // Ctrl+C / Ctrl+V lay a copy of it at the playhead.
    v.run(Cmd::CopyNotes, None);
    v.ed.time = 4000.0;
    v.run(Cmd::Paste, None);
    let now = v.ed.track_of(v.subject()).unwrap().keys.clone();
    assert_eq!(now.len(), 3, "{now:?}");
    assert!(
        now.iter()
            .any(|k| (k.t - v.ed.snapped(4000.0)).abs() < 1e-6 && k.v == 1.25)
    );
    assert!(v.ed.undo(), "one undo step");
    v.k_sel = Some(1);
    press(&mut v, Btn::K(KAct::DeleteKey));
    assert_eq!(v.ed.track_of(v.subject()).unwrap().keys.len(), 1);
    // Right-click deletes too. A group needs notes selected first.
    let (kx, ky) = {
        let r = v.key_range();
        (
            v.x_of(v.ed.track_of(v.subject()).unwrap().keys[0].t),
            v.key_y(v.ed.track_of(v.subject()).unwrap().keys[0].v, r),
        )
    };
    v.right_click(kx, ky);
    assert!(v.ed.track_of(v.subject()).is_none_or(|t| t.is_empty()));
    press(&mut v, Btn::K(KAct::NewGroup));
    assert!(v.status.contains("select"), "{}", v.status);
    v.ed.select_all();
    press(&mut v, Btn::K(KAct::NewGroup));
    assert!(!v.k_field);
    draw(&mut v);
    press(&mut v, Btn::K(KAct::KeyHere));
    assert_eq!(v.ed.track_of(v.subject()).unwrap().keys.len(), 1);
    // The preview still builds from the chart with its gimmick.
    draw(&mut v);
    assert!(v.game.is_some(), "{:?}", v.game_err);
    let _ = std::fs::remove_file(&v.ed.path);
}

#[test]
fn a_wall_without_notes_says_why_and_writes_nothing() {
    let mut v = view();
    v.ed.chart.objects.clear();
    press(&mut v, Btn::GTool(GimmickTool::AntiBarline));
    let lines = v.ed.chart.timing.len();
    press(&mut v, Btn::GApply(Target::Selection));
    assert_eq!(v.ed.chart.timing.len(), lines);
    assert!(v.status.contains("no notes"), "{}", v.status);
}

#[test]
fn many_moving_groups_stay_on_one_line_and_the_page_fits() {
    use motion::MAct;
    let mut v = clips_view();
    press(&mut v, Btn::GPage(motion::PAGE));
    // One group of one note each, 40 of them, all flying in.
    let first = v.ed.chart.objects[0].clone();
    for i in 0..40u64 {
        let mut o = first.clone();
        o.id = 10_000 + i;
        o.time = 12_000.0 + i as f64 * 100.0;
        v.ed.chart.objects.push(o);
    }
    for i in 0..40u64 {
        v.ed.selection = [10_000 + i].into();
        press(&mut v, Btn::M(MAct::UseSelection));
    }
    let last = v.m_group.unwrap();
    draw(&mut v);
    let picks = |v: &View| -> Vec<(f32, usize)> {
        v.buttons
            .iter()
            .filter_map(|(r, b)| match b {
                Btn::M(MAct::Pick(i)) => Some((r[1], *i)),
                _ => None,
            })
            .collect()
    };
    let shown = picks(&v);
    assert!(shown.len() > 2 && shown.len() < 40, "{}", shown.len());
    assert!(
        shown.iter().all(|(y, _)| *y == shown[0].0),
        "the groups take one line"
    );
    assert!(
        shown.iter().any(|(_, i)| *i == last),
        "the group being shaped is in sight"
    );
    let [_, py, _, ph] = v.layout.inspector;
    assert!(
        v.buttons
            .iter()
            .filter(|(_, b)| matches!(b, Btn::M(_)))
            .all(|(r, _)| r[1] + r[3] / 2.0 <= py + ph),
        "nothing is drawn below the panel"
    );
    assert_eq!(v.m_page_most, 0.0, "the path tab fits the panel");
    assert!(v.buttons.iter().any(|(_, b)| *b == Btn::M(MAct::Pace(1))));
    // The arrows page back to the first groups and on again.
    for _ in 0..40 {
        press(&mut v, Btn::M(MAct::Groups(false)));
    }
    draw(&mut v);
    let start = picks(&v);
    assert_eq!(start[0].1, v.moving_groups()[0].0, "back at the start");
    press(&mut v, Btn::M(MAct::Groups(true)));
    draw(&mut v);
    let next = picks(&v);
    assert!(next[0].1 > start[start.len() - 1].1, "a page on");
    // The wheel over the row pages it too, and leaves the playhead alone.
    let [sx, sy, _, sh] = v.m_strip;
    v.mouse = (sx + 30.0, sy + sh / 2.0);
    v.wheel(1, Keys::default());
    draw(&mut v);
    assert!(picks(&v)[0].1 < next[0].1);
    assert_eq!(v.ed.time, 0.0);
}

#[test]
fn a_moving_group_is_renamed_by_a_double_click_on_its_button() {
    use motion::MAct;
    let mut v = clips_view();
    press(&mut v, Btn::GPage(motion::PAGE));
    let ids: Vec<u64> = v.ed.chart.objects.iter().take(3).map(|o| o.id).collect();
    v.ed.selection = ids.into_iter().collect();
    press(&mut v, Btn::M(MAct::UseSelection));
    let name = |v: &View| v.ed.gimmick().unwrap().groups[0].name.clone();
    let old = name(&v);
    draw(&mut v);
    let chip = |v: &View| {
        v.buttons
            .iter()
            .find(|(_, b)| *b == Btn::M(MAct::Pick(0)))
            .map(|(r, _)| *r)
    };
    let r = chip(&v).expect("the group's button");
    assert!(
        v.tips
            .iter()
            .any(|(tr, t)| *tr == r && t.contains("Double-click to rename")),
        "its tip says how"
    );
    // One click picks it, and types nothing.
    click(&mut v, r[0] + 3.0, r[1] + 3.0);
    assert!(v.typing.is_none());
    // A second one soon after types its name, ready to be typed over.
    click(&mut v, r[0] + 3.0, r[1] + 3.0);
    assert_eq!(v.typing, Some((Field::GroupName(0), old.clone())));
    draw(&mut v);
    assert!(chip(&v).is_none(), "the box stands in its place");
    assert!(
        v.buttons
            .iter()
            .any(|(_, b)| *b == Btn::Edit(Field::GroupName(0)))
    );
    v.type_text("Spin intro");
    key(&mut v, KeyCode::Enter);
    assert!(v.typing.is_none());
    assert_eq!(name(&v), "Spin intro");
    assert_eq!(v.status, "renamed to Spin intro");
    draw(&mut v);
    assert!(
        v.buttons.iter().any(|(_, b)| *b == Btn::M(MAct::Pick(0))),
        "the button is back, with its new name"
    );
    assert!(v.ed.undo(), "one undo step");
    assert_eq!(name(&v), old);
    // An empty name, or Esc, leaves it as it was.
    v.rename_group(0);
    v.type_text("   ");
    key(&mut v, KeyCode::Enter);
    assert_eq!(name(&v), old);
    v.rename_group(0);
    v.type_text("Nope");
    key(&mut v, KeyCode::Escape);
    assert_eq!(name(&v), old);
}

#[test]
fn the_motion_page_deletes_the_group_it_shapes() {
    use motion::MAct;
    let mut v = clips_view();
    press(&mut v, Btn::GPage(motion::PAGE));
    let has = |v: &View, b: Btn| v.buttons.iter().any(|(_, x)| *x == b);
    draw(&mut v);
    assert!(!has(&v, Btn::M(MAct::DeleteGroup)), "no group yet");
    let ids: Vec<u64> = v.ed.chart.objects.iter().take(3).map(|o| o.id).collect();
    v.ed.selection = ids.into_iter().collect();
    press(&mut v, Btn::M(MAct::UseSelection));
    assert_eq!(v.ed.gimmick().unwrap().groups.len(), 1);
    draw(&mut v);
    assert!(has(&v, Btn::M(MAct::DeleteGroup)));
    press(&mut v, Btn::M(MAct::DeleteGroup));
    assert!(v.ed.gimmick().unwrap().groups.is_empty());
    assert!(v.status.contains("deleted"), "{}", v.status);
    assert_eq!(v.m_group, None);
    draw(&mut v);
    assert!(
        !has(&v, Btn::M(MAct::DeleteGroup)),
        "nothing left to delete"
    );
    assert!(v.ed.undo());
    assert_eq!(
        v.ed.gimmick().unwrap().groups.len(),
        1,
        "Ctrl+Z brings it back"
    );
}

#[test]
fn picked_notes_get_a_path_shaped_by_hand_in_the_preview() {
    use motion::MAct;
    let mut v = clips_view();
    press(&mut v, Btn::GPage(motion::PAGE));
    assert!(v.motion_mode());
    draw(&mut v);
    // With nothing picked the page says how to pick, and a path pressed says it again.
    let has = |v: &View, b: Btn| v.buttons.iter().any(|(_, x)| *x == b);
    assert!(!has(&v, Btn::M(MAct::UseSelection)));
    assert!(
        has(&v, Btn::M(MAct::Path(2))),
        "the paths show from the start"
    );
    press(&mut v, Btn::M(MAct::Path(2)));
    assert!(v.status.contains("press 1"), "{}", v.status);
    assert!(v.ed.gimmick().unwrap().groups.is_empty());
    let ids: Vec<u64> = v.ed.chart.objects.iter().take(4).map(|o| o.id).collect();
    v.ed.selection = ids.into_iter().collect();
    draw(&mut v);
    assert!(has(&v, Btn::M(MAct::UseSelection)));
    press(&mut v, Btn::M(MAct::UseSelection));
    let g = v.m_group.unwrap();
    let points = |v: &View| v.ed.path_of(g).unwrap().points.clone();
    assert_eq!(points(&v), crate::editor::motion::PATHS[0].1.to_vec());
    draw(&mut v);
    assert!(v.buttons.iter().any(|(_, b)| *b == Btn::M(MAct::Path(4))));
    // Dragging the point moves it, one undo step for the whole drag.
    let (hx, hy) = v.path_handles()[0];
    v.mouse_down(hx, hy, Keys::default(), None);
    v.mouse_move(hx + 5.0, hy + 2.0, Keys::default());
    v.mouse_move(hx + 10.0, hy + 4.0, Keys::default());
    v.mouse_up(hx + 10.0, hy + 4.0, Keys::default());
    let k = v.path_scale();
    let moved = points(&v)[0];
    let want = [
        (PATHS0[0] as f32 + 10.0 / k).round() as f64,
        (PATHS0[1] as f32 + 4.0 / k).round() as f64,
    ];
    assert!((moved[0] - want[0]).abs() <= 1.0 && (moved[1] - want[1]).abs() <= 1.0);
    assert!(v.ed.undo());
    assert_eq!(points(&v)[0], PATHS0);
    // With Shift the point keeps plumb over where it was, however the mouse wanders off
    // sideways; dragged further sideways than up or down it stays level with it instead
    // (it doesn't jump onto the drum's line).
    let shift = Keys {
        shift: true,
        ..Keys::default()
    };
    v.mouse_down(hx, hy, Keys::default(), None);
    v.mouse_move(hx + 6.0, hy - 15.0, shift);
    assert_eq!(points(&v)[0][0], PATHS0[0], "{:?}", points(&v));
    assert!(points(&v)[0][1] < PATHS0[1]);
    v.mouse_move(hx - 60.0, hy + 4.0, shift);
    v.mouse_up(hx - 60.0, hy + 4.0, shift);
    assert_eq!(points(&v)[0][1], PATHS0[1], "{:?}", points(&v));
    assert!(points(&v)[0][0] < PATHS0[0]);
    assert!(v.ed.undo());
    assert_eq!(points(&v)[0], PATHS0);
    // A double click on the preview adds a point between the start and the drum.
    let (dx, dy) = v.drum_in_preview();
    let (mx, my) = ((hx + dx) / 2.0 + 20.0, (hy + dy) / 2.0);
    click(&mut v, mx, my);
    click(&mut v, mx, my);
    assert_eq!(points(&v).len(), 2);
    assert_eq!(points(&v)[0], PATHS0, "the start stays first");
    // A right click on it takes it away; the last point stays.
    let (ax, ay) = v.path_handles()[1];
    v.right_click(ax, ay);
    assert_eq!(points(&v).len(), 1);
    v.right_click(hx, hy);
    assert_eq!(points(&v).len(), 1);
    // The pace, the switch and the show button.
    press(&mut v, Btn::M(MAct::Pace(1)));
    assert!(!v.ed.path_of(g).unwrap().pace.is_empty());
    v.ed.time = 2000.0;
    press(&mut v, Btn::M(MAct::Switch(false)));
    assert_eq!(v.ed.path_of(g).unwrap().weight.keys.len(), 2);
    press(&mut v, Btn::M(MAct::Always));
    assert!(v.ed.path_of(g).unwrap().weight.is_empty());
    press(&mut v, Btn::M(MAct::Show));
    assert!(v.ed.path_of(g).unwrap().show);
    // Its motion copies onto other notes.
    press(&mut v, Btn::M(MAct::Copy));
    let other = v.ed.chart.objects[4].id;
    v.ed.selection = [other].into();
    press(&mut v, Btn::M(MAct::Paste));
    let h = v.m_group.unwrap();
    assert_ne!(h, g);
    assert_eq!(v.ed.path_of(h), v.ed.path_of(g));
    draw(&mut v);
}

const PATHS0: [f64; 2] = crate::editor::motion::PATHS[0].1[0];

#[test]
fn shift_keeps_a_dragged_path_point_level_or_plumb_with_its_start() {
    use motion::MAct;
    let mut v = clips_view();
    press(&mut v, Btn::GPage(motion::PAGE));
    draw(&mut v);
    let ids: Vec<u64> = v.ed.chart.objects.iter().take(4).map(|o| o.id).collect();
    v.ed.selection = ids.into_iter().collect();
    draw(&mut v);
    press(&mut v, Btn::M(MAct::UseSelection));
    let g = v.m_group.unwrap();
    let point = |v: &View| v.ed.path_of(g).unwrap().points[0];
    let start = point(&v);
    let shift = Keys {
        shift: true,
        ..Keys::default()
    };
    let (hx, hy) = v.path_handles()[0];
    // Shift from the press: mostly up, so it stays plumb over where it was.
    v.mouse_down(hx, hy, shift, None);
    v.mouse_move(hx - 6.0, hy - 30.0, shift);
    let p = point(&v);
    assert_eq!(p[0], start[0], "plumb: {p:?} from {start:?}");
    assert!(p[1] < start[1], "and up: {p:?}");
    // Let go of Shift with the pointer still: free where the pointer is.
    v.keys_changed(Keys::default());
    assert_ne!(point(&v)[0], start[0], "free again");
    // Pressed again mid-drag: back onto the line, not onto the lane.
    v.keys_changed(shift);
    assert_eq!(point(&v)[0], start[0]);
    v.mouse_up(hx - 6.0, hy - 30.0, shift);
    assert!(v.ed.undo(), "one undo step");
    assert_eq!(point(&v), start);
}

#[test]
fn a_path_point_dragged_off_the_preview_can_be_picked_up_again() {
    use motion::MAct;
    let mut v = clips_view();
    press(&mut v, Btn::GPage(motion::PAGE));
    draw(&mut v);
    let ids: Vec<u64> = v.ed.chart.objects.iter().take(4).map(|o| o.id).collect();
    v.ed.selection = ids.into_iter().collect();
    draw(&mut v);
    press(&mut v, Btn::M(MAct::UseSelection));
    let g = v.m_group.unwrap();
    let points = |v: &View| v.ed.path_of(g).unwrap().points.clone();
    // Dragged past the preview's right edge, the point goes off screen (a path may come in
    // from there)...
    let [fx, fy, fw, fh] = v.layout.preview;
    let (hx, hy) = v.path_handles()[0];
    v.mouse_down(hx, hy, Keys::default(), None);
    v.mouse_move(fx + fw + 40.0, hy, Keys::default());
    v.mouse_up(fx + fw + 40.0, hy, Keys::default());
    draw(&mut v);
    let (ox, _) = v.path_handles()[0];
    assert!(
        ox > fx + fw,
        "the point is off the preview: {ox} > {}",
        fx + fw
    );
    // ...and its handle waits on the edge, where a press takes it and brings it back in.
    let (ex, ey) = v.handle_spots()[0];
    assert!(inside(v.layout.preview, ex, ey));
    assert!(ex > fx + fw - 8.0, "on the right edge: {ex}");
    let (bx, by) = (fx + fw / 2.0, fy + fh / 2.0);
    v.mouse_down(ex, ey, Keys::default(), None);
    v.mouse_move(bx, by, Keys::default());
    v.mouse_up(bx, by, Keys::default());
    let (nx, ny) = v.path_handles()[0];
    assert!(
        (nx - bx).abs() <= 1.0 && (ny - by).abs() <= 1.0,
        "{nx}, {ny}"
    );
    assert_ne!(points(&v)[0], PATHS0);
    // A point off the preview can be right clicked away on its edge too.
    let n = points(&v).len();
    let (dx, dy) = v.drum_in_preview();
    let (mx, my) = ((nx + dx) / 2.0, (ny + dy) / 2.0 + 15.0);
    click(&mut v, mx, my);
    click(&mut v, mx, my);
    assert_eq!(points(&v).len(), n + 1);
    let (ax, ay) = v.path_handles()[1];
    v.mouse_down(ax, ay, Keys::default(), None);
    v.mouse_move(fx - 60.0, ay, Keys::default());
    v.mouse_up(fx - 60.0, ay, Keys::default());
    let (sx, sy) = v.handle_spots()[1];
    v.right_click(sx, sy);
    assert_eq!(points(&v).len(), n);
}

#[test]
fn a_long_preview_hint_breaks_between_tips_instead_of_being_cut() {
    let parts = [
        "drag a point: move it",
        "double click: add one",
        "right click: take it away",
    ];
    let one = parts.join("   ");
    let wide = Canvas::text_width(5.5, &one);
    assert_eq!(hint_lines(5.5, wide, &parts), vec![one.clone()]);
    let lines = hint_lines(5.5, wide * 0.7, &parts);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines.join("   "), one, "every tip whole, none cut");
    assert!(
        lines
            .iter()
            .all(|l| Canvas::text_width(5.5, l) <= wide * 0.7)
    );
}

#[test]
fn on_the_motion_page_key_1_picks_notes_and_a_path_goes_on_what_is_picked() {
    use motion::MAct;
    let mut v = clips_view();
    press(&mut v, Btn::GPage(motion::PAGE));
    v.ed.tool = Tool::Note;
    // 1 is the Select tool and the page stays; 2 places notes, in Compose.
    key(&mut v, KeyCode::Digit1);
    assert_eq!(v.ed.tool, Tool::Select);
    assert!(v.motion_mode(), "still on the Motion page");
    draw(&mut v);
    // A click on a note picks it; on the Effects pages the timeline never places notes.
    v.ed.tool = Tool::Note;
    let n = v.ed.chart.objects.len();
    let o = v.ed.chart.objects[1].clone();
    let (x, y) = (
        v.x_of(o.time),
        v.layout.timeline[1] + v.layout.timeline[3] * 0.6,
    );
    click(&mut v, x, y);
    assert_eq!(v.ed.chart.objects.len(), n);
    assert_eq!(v.ed.selection, [o.id].into());
    // It becomes a fake, and From behind goes on it straight from the path button.
    press(&mut v, Btn::M(MAct::Tab(4)));
    press(&mut v, Btn::M(MAct::ToggleFake));
    assert!(v.ed.chart.object(o.id).unwrap().fake);
    press(&mut v, Btn::M(MAct::Tab(0)));
    press(&mut v, Btn::M(MAct::Path(2)));
    let g = v.motion_group().expect("the picked fake has a group");
    assert_eq!(
        v.ed.path_of(g).unwrap().points,
        crate::editor::motion::PATHS[2].1.to_vec()
    );
    let text = v.ed.chart.to_text().unwrap();
    let gm = crate::beatmap::from_text(&text).unwrap().gimmick.unwrap();
    assert_eq!(gm.fakes.len(), 1);
    assert!(gm.groups[0].path.is_some());
    key(&mut v, KeyCode::Digit2);
    assert_eq!(v.mode, Mode::Compose);
}

#[test]
fn the_scroll_tab_keys_the_shared_scroll_with_buttons_and_on_the_graph() {
    use motion::MAct;
    let mut v = clips_view();
    press(&mut v, Btn::GPage(motion::PAGE));
    press(&mut v, Btn::M(MAct::Tab(motion::SCROLL_TAB)));
    assert!(v.scroll_mode() && v.keyframe_mode());
    draw(&mut v);
    let scroll = |v: &View| v.ed.gimmick().unwrap().scroll.clone();
    // 0x at the playhead freezes from there.
    v.ed.time = 1000.0;
    press(&mut v, Btn::M(MAct::Speed(0)));
    assert_eq!(v.ed.scroll_speed(1500.0), 0.0);
    press(&mut v, Btn::M(MAct::Nudge(true)));
    assert!((v.ed.scroll_speed(1500.0) - 0.05).abs() < 1e-9);
    // A click on the graph under the timeline adds a speed key there.
    let [gx, gy, gw, gh] = v.layout.graph;
    let x = gx + gw * 0.8;
    click(&mut v, x, gy + gh / 2.0);
    assert_eq!(scroll(&v).keys.len(), 2);
    assert!(v.ed.undo());
    press(&mut v, Btn::M(MAct::Move(0)));
    assert!(scroll(&v).keys.len() >= 2);
    press(&mut v, Btn::M(MAct::ClearScroll));
    assert!(scroll(&v).is_empty());
    // The other tabs leave the keyframe graph alone.
    press(&mut v, Btn::M(MAct::Tab(0)));
    assert!(!v.keyframe_mode());
}

#[test]
fn picked_notes_get_a_move_before_their_hit_keyed_on_the_graph() {
    use motion::MAct;
    let mut v = clips_view();
    press(&mut v, Btn::GPage(motion::PAGE));
    press(&mut v, Btn::M(MAct::Tab(1)));
    let ids: Vec<u64> = v.ed.chart.objects.iter().take(3).map(|o| o.id).collect();
    v.ed.selection = ids.into_iter().collect();
    press(&mut v, Btn::M(MAct::UseSelection));
    let g = v.m_group.unwrap();
    assert!(v.ed.path_of(g).is_none(), "a move alone gives no path");
    let before = |v: &View| v.ed.before_of(g).unwrap().clone();
    // A ready-made move, and the graph turns to what it keys.
    press(&mut v, Btn::M(MAct::Before(3)));
    assert!(before(&v).contains_key("scale"));
    assert_eq!(
        motion::GRAPH_PROPS[v.m_prop].0,
        crate::tko::gimmick::NoteProp::Scale
    );
    draw(&mut v);
    // On the graph: a click adds a key on the beat grid, a drag moves it, one undo step.
    press(&mut v, Btn::M(MAct::Prop(2)));
    draw(&mut v);
    let [gx, gy, gw, gh] = v.m_graph;
    assert!(gw > 0.0 && gh > 0.0);
    // 3 beats before the hit, near the top.
    let at = |b: f32| gx + (4.0 - b) / 4.5 * gw;
    v.mouse_down(at(3.0) + 0.4, gy + 2.0, Keys::default(), None);
    v.mouse_move(at(2.0) + 0.4, gy + gh / 2.0, Keys::default());
    v.mouse_up(at(2.0) + 0.4, gy + gh / 2.0, Keys::default());
    let keys = before(&v)["dy"].keys.clone();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].t, 2.0);
    assert!(keys[0].v.abs() < 10.0, "{}", keys[0].v);
    assert!(v.ed.undo());
    assert!(!before(&v).contains_key("dy"));
    assert!(v.ed.redo());
    // A right click on it takes it away.
    draw(&mut v);
    v.right_click(at(2.0), gy + gh / 2.0);
    assert!(!before(&v).contains_key("dy"));
    assert!(before(&v).contains_key("scale"), "other keys stay");
    press(&mut v, Btn::M(MAct::Before(0)));
    assert!(before(&v).is_empty());
}

fn put(v: &mut View, kind: Kind, x: f32, y: f32) -> u32 {
    let id = v.ed.add_node(kind, x, y).unwrap();
    draw(v);
    id
}

/// Drags from the output of `from` to input `port` of `to` with the mouse.
fn wire_up(v: &mut View, from: u32, to: u32, port: usize) {
    let a = v.out_pos(v.ed.node(from).unwrap());
    let b = v.in_pos(v.ed.node(to).unwrap(), port);
    v.mouse_down(a.0, a.1, Keys::default(), None);
    v.mouse_move((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, Keys::default());
    v.mouse_up(b.0, b.1, Keys::default());
}

#[test]
fn the_nodes_page_needs_a_tko_and_replaces_the_timeline_with_a_canvas() {
    let mut v = view();
    press(&mut v, Btn::GPage(3));
    draw(&mut v);
    assert!(!v.node_mode(), "a plain .osu has no nodes");
    let mut v = nodes_view();
    assert!(v.node_mode(), "{}", v.status);
    let c = draw(&mut v);
    assert!(!c.shapes.is_empty());
    // A click on the strip moves the playhead; one on the canvas does not.
    let s = v.layout.strip;
    click(&mut v, 400.0, s[1] + 10.0);
    assert!((v.ed.time - v.t_at(400.0)).abs() < 1.0);
    let _ = std::fs::remove_file(&v.ed.path);
}

#[test]
fn nodes_are_added_from_the_palette_wired_by_dragging_and_edited() {
    let mut v = nodes_view();
    press(&mut v, Btn::N(NAct::Add(Kind::OnBeat)));
    let beat = v.n_sel.unwrap();
    press(&mut v, Btn::N(NAct::Cat(4)));
    press(&mut v, Btn::N(NAct::Add(Kind::Pulse)));
    let pulse = v.n_sel.unwrap();
    assert_ne!(beat, pulse);
    // Far apart, so the boxes don't cover each other's dots.
    v.ed.move_node(beat, 20.0, 20.0, false);
    v.ed.move_node(pulse, 260.0, 20.0, false);
    draw(&mut v);
    let wave = put(&mut v, Kind::Wave, 20.0, 90.0);
    // A number into a trigger input is refused with a reason, and is no undo step.
    wire_up(&mut v, wave, pulse, 0);
    assert_eq!(v.ed.node(pulse).unwrap().inputs, [None, None]);
    assert!(v.status.contains("trigger"), "{}", v.status);
    wire_up(&mut v, beat, pulse, 0);
    assert_eq!(v.ed.node(pulse).unwrap().inputs, [Some(beat), None]);
    // The wire is drawn and the preview still builds.
    draw(&mut v);
    assert!(v.game.is_some(), "{:?}", v.game_err);
    // Numbers, target and easing of the selected node.
    v.n_sel = Some(pulse);
    press(&mut v, Btn::N(NAct::Param(0, 1)));
    assert!(v.ed.node(pulse).unwrap().param(0) > 0.1);
    press(
        &mut v,
        Btn::N(NAct::SetTarget(crate::tko::graph::Target::Field(
            crate::tko::gimmick::FieldProp::Zoom,
        ))),
    );
    assert!(v.ed.node(pulse).unwrap().target.is_some());
    let ease = v.ed.node(pulse).unwrap().ease;
    press(&mut v, Btn::N(NAct::Ease));
    assert_ne!(v.ed.node(pulse).unwrap().ease, ease);
    press(&mut v, Btn::N(NAct::NoTarget));
    assert!(v.ed.node(pulse).unwrap().target.is_none());
    // Right-click on an input dot lifts the wire; undo puts it back.
    let p = v.in_pos(v.ed.node(pulse).unwrap(), 0);
    v.right_click(p.0, p.1);
    assert_eq!(v.ed.node(pulse).unwrap().inputs, [None, None]);
    assert!(v.ed.undo());
    assert_eq!(v.ed.node(pulse).unwrap().inputs, [Some(beat), None]);
    let _ = std::fs::remove_file(&v.ed.path);
}

#[test]
fn a_node_number_is_typed_picked_from_a_list_and_made_from_a_recipe() {
    use crate::tko::graph::Target;
    use crate::tko::recipes::Recipe;
    let mut v = nodes_view();
    press(&mut v, Btn::N(NAct::Cat(4)));
    press(&mut v, Btn::N(NAct::Add(Kind::Pulse)));
    let pulse = v.n_sel.unwrap();
    // Click a number, type over it, Enter applies it (clamped by the node's own range).
    press(&mut v, Btn::N(NAct::Edit(0)));
    assert!(v.n_typing.is_some());
    for k in [KeyCode::Digit0, KeyCode::Period, KeyCode::Digit2] {
        v.key(k, false, Keys::default(), None);
    }
    v.key(KeyCode::Enter, false, Keys::default(), None);
    assert!(v.n_typing.is_none());
    assert!((v.ed.node(pulse).unwrap().param(0) - 0.2).abs() < 1e-9);
    // Escape throws the typing away.
    press(&mut v, Btn::N(NAct::Edit(0)));
    v.key(KeyCode::Digit9, false, Keys::default(), None);
    v.key(KeyCode::Escape, false, Keys::default(), None);
    assert!((v.ed.node(pulse).unwrap().param(0) - 0.2).abs() < 1e-9);
    // The target comes from a dropdown that closes once something is picked.
    press(&mut v, Btn::N(NAct::Open(nodes::Pick::Target)));
    assert_eq!(v.n_pick, Some(nodes::Pick::Target));
    draw(&mut v);
    press(
        &mut v,
        Btn::N(NAct::SetTarget(Target::Field(
            crate::tko::gimmick::FieldProp::Glitch,
        ))),
    );
    assert_eq!(v.n_pick, None);
    assert_eq!(
        v.ed.node(pulse).unwrap().target,
        Some(Target::Field(crate::tko::gimmick::FieldProp::Glitch))
    );
    // A recipe drops its wired nodes in one undo step.
    let before = v.ed.gimmick().unwrap().graph.nodes.len();
    press(&mut v, Btn::N(NAct::AddRecipe(Recipe::KiaiDrop)));
    let after = v.ed.gimmick().unwrap().graph.nodes.len();
    assert_eq!(after, before + 4);
    draw(&mut v);
    assert!(v.game.is_some(), "{:?}", v.game_err);
    v.ed.undo();
    assert_eq!(v.ed.gimmick().unwrap().graph.nodes.len(), before);
    let _ = std::fs::remove_file(&v.ed.path);
}

#[test]
fn m_drops_a_mark_on_the_playhead_and_shift_m_takes_it_away() {
    let mut v = nodes_view();
    v.ed.time = 3000.0;
    v.run(Cmd::EffectMark, None);
    assert_eq!(v.ed.gimmick().unwrap().marks.len(), 1);
    v.run(Cmd::EffectMark, None);
    assert_eq!(v.ed.gimmick().unwrap().marks.len(), 1, "no doubles");
    draw(&mut v);
    v.ed.time = 3200.0;
    v.run(Cmd::EffectUnmark, None);
    assert!(v.ed.gimmick().unwrap().marks.is_empty());
    let _ = std::fs::remove_file(&v.ed.path);
}

#[test]
fn a_wire_picked_up_by_its_end_moves_and_dropping_on_nothing_removes_it() {
    let mut v = nodes_view();
    let beat = put(&mut v, Kind::OnBeat, 20.0, 20.0);
    let a = put(&mut v, Kind::Once, 260.0, 20.0);
    let b = put(&mut v, Kind::Once, 260.0, 90.0);
    wire_up(&mut v, beat, a, 0);
    assert_eq!(v.ed.node(a).unwrap().inputs, [Some(beat)]);
    // Take it off `a` and drop it on `b`.
    let from = v.in_pos(v.ed.node(a).unwrap(), 0);
    let to = v.in_pos(v.ed.node(b).unwrap(), 0);
    v.mouse_down(from.0, from.1, Keys::default(), None);
    assert!(matches!(v.drag, Drag::Wire { from } if from == beat));
    v.mouse_up(to.0, to.1, Keys::default());
    assert_eq!(v.ed.node(a).unwrap().inputs, [None]);
    assert_eq!(v.ed.node(b).unwrap().inputs, [Some(beat)]);
    // Dropped on nothing: gone.
    let from = v.in_pos(v.ed.node(b).unwrap(), 0);
    v.mouse_down(from.0, from.1, Keys::default(), None);
    v.mouse_up(from.0 + 5.0, from.1 + 60.0, Keys::default());
    assert_eq!(v.ed.node(b).unwrap().inputs, [None]);
    let _ = std::fs::remove_file(&v.ed.path);
}

#[test]
fn nodes_drag_the_canvas_pans_and_zooms_and_delete_unwires() {
    let mut v = nodes_view();
    let a = put(&mut v, Kind::OnStart, 20.0, 20.0);
    let b = put(&mut v, Kind::Once, 260.0, 20.0);
    wire_up(&mut v, a, b, 0);
    // Drag a node by its header: one undo step.
    let r = v.node_rect(v.ed.node(b).unwrap());
    let (x, y) = (r[0] + 30.0, r[1] + 4.0);
    v.mouse_down(x, y, Keys::default(), None);
    for i in 1..=8 {
        v.mouse_move(x + i as f32 * 6.0, y + i as f32 * 3.0, Keys::default());
    }
    v.mouse_up(x + 48.0, y + 24.0, Keys::default());
    let moved = v.ed.node(b).unwrap().x;
    assert!(moved > 260.0 && v.n_sel == Some(b));
    assert!(v.ed.undo());
    assert_eq!(v.ed.node(b).unwrap().x, 260.0);
    // Dragging empty canvas pans it; the wheel zooms about the pointer.
    let n = v.layout.nodes;
    let (ex, ey) = (n[0] + n[2] - 40.0, n[1] + n[3] - 40.0);
    v.mouse_down(ex, ey, Keys::default(), None);
    v.mouse_move(ex - 30.0, ey - 10.0, Keys::default());
    v.mouse_up(ex - 30.0, ey - 10.0, Keys::default());
    assert!(v.n_pan.0 > 0.0 && v.n_pan.1 > 0.0);
    assert!(v.n_sel.is_none());
    let before = v.to_world(ex, ey);
    v.mouse = (ex, ey);
    v.wheel(3, Keys::default());
    assert!(v.n_zoom > 1.0 && v.n_zoom <= nodes::MAX_ZOOM);
    let after = v.to_world(ex, ey);
    assert!((before.0 - after.0).abs() < 0.01 && (before.1 - after.1).abs() < 0.01);
    for _ in 0..60 {
        v.wheel(-1, Keys::default());
    }
    assert_eq!(v.n_zoom, nodes::MIN_ZOOM);
    // Far out the canvas still draws (boxes shrink to blocks), and Fit frames every node.
    draw(&mut v);
    v.node_fit();
    assert!(v.n_zoom >= nodes::MIN_ZOOM && v.n_zoom <= 1.0);
    draw(&mut v);
    // Deleting a node (right-click on its body) unwires what it fed.
    let r = v.node_rect(v.ed.node(a).unwrap());
    v.right_click(r[0] + r[2] / 2.0, r[1] + 3.0);
    assert!(v.ed.node(a).is_none());
    assert_eq!(v.ed.node(b).unwrap().inputs, [None]);
    // Delete key on the selected node.
    v.n_sel = Some(b);
    v.key(KeyCode::Delete, false, Keys::default(), None);
    assert!(v.ed.node(b).is_none());
    assert!(v.ed.chart.dirty);
    let _ = std::fs::remove_file(&v.ed.path);
}

#[test]
fn a_node_lights_up_while_it_fires_in_the_preview() {
    let mut v = nodes_view();
    let beat = put(&mut v, Kind::OnBeat, 20.0, 20.0);
    let start = v.ed.chart.timing[0].time;
    v.mark_stale();
    v.set_time(start + 50.0);
    draw(&mut v);
    assert!(v.lit(beat), "just after a beat");
    v.set_time(start + 400.0);
    draw(&mut v);
    assert!(!v.lit(beat), "between beats");
    let _ = std::fs::remove_file(&v.ed.path);
}

#[test]
fn the_seed_steps_and_saves_with_the_map() {
    let mut v = nodes_view();
    press(&mut v, Btn::N(NAct::Seed(1)));
    press(&mut v, Btn::N(NAct::Seed(1)));
    assert_eq!(v.ed.gimmick().unwrap().graph.seed, 2);
    press(&mut v, Btn::N(NAct::Seed(-1)));
    assert_eq!(v.ed.gimmick().unwrap().graph.seed, 1);
    put(&mut v, Kind::Random, 20.0, 20.0);
    let text = v.ed.chart.to_text().unwrap();
    let back = crate::editor::chart::Chart::parse_tko(&text).unwrap();
    assert_eq!(back.gimmick.unwrap().graph, v.ed.gimmick().unwrap().graph);
    let _ = std::fs::remove_file(&v.ed.path);
}
