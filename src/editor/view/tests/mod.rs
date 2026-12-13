mod clips;
mod effects;
mod overlays;
mod timeline;
mod timing;

use std::sync::atomic::{AtomicUsize, Ordering};

use winit::keyboard::KeyCode;

use super::cmd::Cmd;
use super::keys::KAct;
use super::{Btn, Keys, Layout, Mode, View};
use crate::editor::chart::tests::MAP;
use crate::hit::Canvas;

fn view() -> View {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "taiko-rs-editor-view-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("map.osu");
    std::fs::write(&path, MAP).unwrap();
    let mut v = View::open(path, 0).unwrap();
    v.layout = Layout::new(853.0, Mode::Compose, false);
    v.view_start = 0.0;
    v.ms_per_px = 10.0;
    v
}

/// A frame with its texts kept (`Canvas::texts`).
fn audit_draw(v: &mut View) -> Canvas {
    let mut c = Canvas::default();
    c.clear(853.0);
    c.audit = true;
    v.draw(&mut c, 1.0, crate::autoplay::Settings::default());
    c
}

fn draw(v: &mut View) -> Canvas {
    let mut c = Canvas::default();
    c.clear(853.0);
    v.draw(&mut c, 1.0, crate::autoplay::Settings::default());
    c
}

/// A y inside the notes' lane.
fn lane_y(v: &View) -> f32 {
    v.lane_cy()
}

/// A click at map time `t` and height `y`.
fn click_t(v: &mut View, t: f64, y: f32) {
    let x = v.x_of(t);
    click(v, x, y);
}

/// Clicks the middle of the button `b` as drawn last.
fn click_btn(v: &mut View, b: Btn) {
    let (r, _) = *v
        .buttons
        .iter()
        .rev()
        .find(|(_, x)| *x == b)
        .unwrap_or_else(|| panic!("no button {b:?} on screen"));
    click(v, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
}

fn click(v: &mut View, x: f32, y: f32) {
    v.mouse_down(x, y, Keys::default(), None);
    v.mouse_up(x, y, Keys::default());
}

/// Notes every 40 ms from `a` to `b`: closer together than they are wide.
fn crowd(v: &mut View, a: f64, b: f64) {
    let mut t = a;
    while t <= b {
        v.ed.place_hit(t, false);
        t += 40.0;
    }
}

/// A Timing-mode view with green lines at 1000, 2000 and 3000 ms, velocities 1.0, 1.5, 2.0.
fn lines_view() -> (View, Vec<u64>) {
    let mut v = view();
    v.run(Cmd::Mode(Mode::Timing), None);
    let ids = [(1000.0, 1.0), (2000.0, 1.5), (3000.0, 2.0)]
        .iter()
        .map(|(t, sv)| v.ed.add_green(*t, *sv).unwrap())
        .collect();
    draw(&mut v);
    (v, ids)
}

fn press(v: &mut View, b: Btn) {
    v.press(b, Keys::default(), None);
}

fn clips_view() -> View {
    let mut v = view();
    press(&mut v, Btn::C(Cmd::Mode(Mode::Effects)));
    assert_eq!(v.g_page, 4, "Effects opens on the clips");
    press(&mut v, Btn::K(KAct::MakeTko));
    draw(&mut v);
    v
}

/// A view of a `.tko` map on the Nodes page.
fn nodes_view() -> View {
    let mut v = view();
    press(&mut v, Btn::GPage(2));
    press(&mut v, Btn::K(KAct::MakeTko));
    press(&mut v, Btn::GPage(3));
    draw(&mut v);
    v
}

fn key(v: &mut View, code: KeyCode) {
    v.key(code, false, Keys::default(), None);
}

fn ctrl() -> Keys {
    Keys {
        ctrl: true,
        ..Keys::default()
    }
}

fn shift() -> Keys {
    Keys {
        shift: true,
        ..Keys::default()
    }
}
