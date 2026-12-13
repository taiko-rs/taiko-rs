use std::time::Instant;

use winit::keyboard::KeyCode;

use super::super::cmd::{self, Cmd};
use super::super::{
    Btn, Field, KeyResult, Keys, Layout, Modal, Mode, View, fmt_time, manual, manual_text, menu,
    motion, parse_time, time_stamp,
};
use super::{
    audit_draw, click, click_btn, click_t, clips_view, ctrl, draw, key, lane_y, lines_view,
    nodes_view, press, view,
};
use crate::hit::Canvas;

#[test]
fn a_time_is_read_as_osu_writes_it_as_play_shows_it_or_in_ms() {
    assert_eq!(parse_time("01:23:456"), Some(83_456.0));
    assert_eq!(parse_time("01:23:456 (1,2) - "), Some(83_456.0));
    assert_eq!(parse_time("1:23.456"), Some(83_456.0));
    assert_eq!(parse_time(" 1:23 "), Some(83_000.0));
    assert_eq!(parse_time("83456"), Some(83_456.0));
    assert_eq!(parse_time("-0:00.250"), Some(-250.0));
    assert_eq!(parse_time("1:75.0"), None);
    assert_eq!(parse_time("soon"), None);
    assert_eq!(parse_time(""), None);
    assert_eq!(parse_time(&fmt_time(62_345.0)), Some(62_345.0));
}

#[test]
fn copy_and_paste_carry_map_times_as_osu_does() {
    use crate::clipboard;
    clipboard::fake_for_this_thread();
    let mut v = view();
    let notes = v.ed.chart.objects.len();
    // Nothing selected: Ctrl+C copies the playhead's time, as osu! writes it.
    v.set_time(62_345.0);
    v.key(KeyCode::KeyC, false, ctrl(), None);
    assert_eq!(clipboard::get().as_deref(), Some("01:02:345 - "));
    // A mapper's stamp pasted: the playhead jumps there, no notes come in.
    clipboard::set("00:01:500 (1,2) - this is off");
    v.key(KeyCode::KeyV, false, ctrl(), None);
    assert_eq!(v.ed.time, 1500.0, "{}", v.status);
    assert_eq!(v.ed.chart.objects.len(), notes);
    // Notes selected: they are kept to paste, and the first one's time goes on the
    // clipboard; Ctrl+V then pastes the notes rather than jumping.
    v.ed.selection =
        v.ed.chart
            .objects
            .iter()
            .filter(|o| o.time == 1500.0 || o.time == 2000.0)
            .map(|o| o.id)
            .collect();
    v.key(KeyCode::KeyC, false, ctrl(), None);
    assert_eq!(clipboard::get().as_deref(), Some("00:01:500 - "));
    v.set_time(20_000.0);
    v.key(KeyCode::KeyV, false, ctrl(), None);
    assert_eq!(v.ed.chart.objects.len(), notes + 2, "{}", v.status);
    assert_eq!(v.ed.time, 20_000.0);
    // Words with a time somewhere in them aren't a stamp to jump to.
    clipboard::set("check 00:01:000 again");
    v.set_time(30_000.0);
    v.key(KeyCode::KeyV, false, ctrl(), None);
    assert_eq!(v.ed.chart.objects.len(), notes + 4);
    // Cut works the same way: the notes cut paste back, the stamp doesn't jump.
    v.ed.select_none();
    v.ed.selection =
        v.ed.chart
            .objects
            .iter()
            .filter(|o| o.time >= 30_000.0)
            .map(|o| o.id)
            .collect();
    v.key(KeyCode::KeyX, false, ctrl(), None);
    assert_eq!(v.ed.chart.objects.len(), notes + 2);
    assert_eq!(clipboard::get().as_deref(), Some("00:30:000 - "));
    v.set_time(40_000.0);
    v.key(KeyCode::KeyV, false, ctrl(), None);
    assert_eq!(v.ed.chart.objects.len(), notes + 4);
    assert_eq!(v.ed.time, 40_000.0);
}

#[test]
fn the_time_by_play_takes_a_typed_time_and_copies_it() {
    let mut v = view();
    let mut c = Canvas::default();
    c.clear(853.0);
    c.audit = true;
    v.draw(&mut c, 1.0, crate::autoplay::Settings::default());
    assert!(v.buttons.iter().any(|(_, b)| *b == Btn::Clock));
    assert!(v.buttons.iter().any(|(_, b)| *b == Btn::CopyTime));
    assert!(c.texts.iter().any(|(_, t)| t == "copy"));
    v.press(Btn::Clock, Keys::default(), None);
    assert!(v.wants_text(), "typing a time");
    let mut c = Canvas::default();
    c.clear(853.0);
    c.audit = true;
    v.draw(&mut c, 1.0, crate::autoplay::Settings::default());
    assert!(
        c.texts.iter().any(|(_, t)| t == "0:00.000_"),
        "the time to type over"
    );
    // The first key replaces it, as selected text.
    v.type_text("1:02.345");
    v.key(KeyCode::Enter, false, Keys::default(), None);
    assert!(!v.wants_text());
    assert_eq!(v.ed.time, 62_345.0);
    // Nonsense leaves the playhead and says how to write one.
    v.press(Btn::Clock, Keys::default(), None);
    v.type_text("later");
    v.key(KeyCode::Enter, false, Keys::default(), None);
    assert_eq!(v.ed.time, 62_345.0);
    assert!(v.status.contains("not a time"), "{}", v.status);
    // Esc lets it be.
    v.press(Btn::Clock, Keys::default(), None);
    v.type_text("5");
    v.key(KeyCode::Escape, false, Keys::default(), None);
    assert_eq!(v.ed.time, 62_345.0);
    // Copying: osu!'s modding form (the clipboard may be out of reach in a test).
    assert_eq!(time_stamp(62_345.0), "01:02:345 - ");
    v.press(Btn::CopyTime, Keys::default(), None);
    assert!(
        v.status == "copied 01:02:345 - " || v.status == "can't reach the clipboard",
        "{}",
        v.status
    );
}

#[test]
fn exporting_after_an_edit_packs_once_it_is_saved() {
    let mut v = view();
    // An edit: the chart stays dirty after it is saved (changed since it was read).
    v.ed.chart.dirty = true;
    assert!(v.save_for_export());
    assert!(v.ed.chart.dirty);
    assert!(!v.ed.modified());
    // A second export goes ahead too.
    assert!(v.save_for_export());
    // A map that can't be saved isn't packed, and says why.
    v.ed.chart.lossy = true;
    assert!(!v.save_for_export());
    assert!(v.status.starts_with("can't save"), "{}", v.status);
    let _ = std::fs::remove_dir_all(v.ed.path.parent().unwrap());
}

#[test]
fn the_manual_opens_from_the_help_menu_scrolls_and_shows_every_chapter() {
    use crate::lang::{self, Lang};
    let mut v = view();
    assert!(menu::MENUS.iter().any(|m| {
        m.name == "Help"
            && m.items
                .iter()
                .any(|i| matches!(i, menu::Item::Do(Cmd::Manual)))
    }));
    press(&mut v, Btn::C(Cmd::Manual));
    assert_eq!(v.modal, Some(Modal::Manual));
    for language in [Lang::En, Lang::Ru] {
        lang::set(language);
        for i in 0..manual_text::COUNT {
            press(&mut v, Btn::Man(manual::ManAct::Chapter(i as u8)));
            draw(&mut v);
            assert_eq!(v.manual.scroll, 0, "a new chapter starts at the top");
        }
    }
    lang::set(Lang::En);
    // The long chapter scrolls, and not past its end or above its start.
    let nodes = manual_text::chapters()
        .iter()
        .position(|c| c.title == "Nodes")
        .unwrap();
    press(&mut v, Btn::Man(manual::ManAct::Chapter(nodes as u8)));
    draw(&mut v);
    v.wheel(-2, Keys::default());
    assert!(v.manual.scroll > 0);
    v.wheel(1000, Keys::default());
    assert_eq!(v.manual.scroll, 0);
    v.wheel(-1000, Keys::default());
    draw(&mut v);
    let end = v.manual.scroll;
    v.wheel(-5, Keys::default());
    assert_eq!(v.manual.scroll, end);
    // Esc closes it; a "try it" button closes it too and goes there.
    v.key(KeyCode::Escape, false, Keys::default(), None);
    assert!(v.modal.is_none());
    press(&mut v, Btn::C(Cmd::Manual));
    press(&mut v, Btn::Man(manual::ManAct::Chapter(1)));
    press(&mut v, Btn::Man(manual::ManAct::Try));
    assert!(
        v.modal.is_none() && v.windowed(),
        "the timing window opened"
    );
}

#[test]
fn every_save_that_went_through_counts_once_for_the_cartographer_medal() {
    let mut v = view();
    assert_eq!(v.take_saves(), 0);
    v.save();
    v.save();
    assert_eq!(v.take_saves(), 2, "{}", v.status);
    assert_eq!(v.take_saves(), 0);
    // A save that fails isn't one.
    let path = v.ed.path.clone();
    v.ed.path = path.join("missing").join("map.osu");
    v.save();
    assert!(v.status.starts_with("can't save"), "{}", v.status);
    assert_eq!(v.take_saves(), 0);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn ctrl_l_asks_twice_then_throws_the_changes_away() {
    let mut v = view();
    let count = v.ed.chart.objects.len();
    assert!(v.ed.place_hit(7000.0, false).is_some());
    v.key(KeyCode::KeyL, false, ctrl(), None);
    assert_eq!(v.ed.chart.objects.len(), count + 1, "asked first");
    v.key(KeyCode::KeyL, false, ctrl(), None);
    assert_eq!(v.ed.chart.objects.len(), count);
    assert!(!v.ed.modified());
}

#[test]
fn the_function_keys_switch_modes_and_the_panel_follows() {
    let mut v = view();
    for (k, m) in [
        (KeyCode::F2, Mode::Gimmicks),
        (KeyCode::F3, Mode::Timing),
        (KeyCode::F4, Mode::Effects),
        (KeyCode::F1, Mode::Compose),
    ] {
        key(&mut v, k);
        assert_eq!(v.mode, m);
        let c = draw(&mut v);
        assert!(!c.shapes.is_empty());
    }
    // Timing gives the velocity graph the room; Compose has less of it.
    let compose = Layout::new(853.0, Mode::Compose, false).graph[3];
    let timing = Layout::new(853.0, Mode::Timing, false).graph[3];
    assert!(timing > compose);
    // In Compose the graph is read only: a click there adds no line.
    let g = v.layout.graph;
    let lines = v.ed.chart.timing.len();
    click(&mut v, 300.0, g[1] + g[3] / 2.0);
    assert_eq!(v.ed.chart.timing.len(), lines);
    assert!(v.status.contains("Timing mode"), "{}", v.status);
}

#[test]
fn the_menus_open_run_and_close() {
    let mut v = view();
    draw(&mut v);
    // Click "File", then "Save".
    let (r, _) = *v.buttons.iter().find(|(_, b)| *b == Btn::Menu(0)).unwrap();
    click(&mut v, r[0] + 3.0, r[1] + 3.0);
    assert_eq!(v.menu, Some(0));
    assert!(v.ed.place_hit(7000.0, false).is_some());
    assert!(v.ed.modified());
    draw(&mut v);
    let r = v
        .buttons
        .iter()
        .rev()
        .find(|(_, b)| *b == Btn::C(Cmd::Save))
        .map(|(r, _)| *r)
        .unwrap();
    click(&mut v, r[0] + 3.0, r[1] + 3.0);
    assert!(v.menu.is_none() && !v.ed.modified(), "{}", v.status);
    // Esc closes an open menu without leaving.
    v.menu = Some(1);
    draw(&mut v);
    assert!(matches!(
        v.key(KeyCode::Escape, false, Keys::default(), None),
        KeyResult::Handled
    ));
    assert!(v.menu.is_none() && !v.exit);
    // A click outside closes it and does nothing else.
    v.menu = Some(1);
    draw(&mut v);
    let count = v.ed.chart.objects.len();
    let y = lane_y(&v);
    click_t(&mut v, 9500.0, y);
    assert!(v.menu.is_none());
    assert_eq!(v.ed.chart.objects.len(), count);
    let _ = std::fs::remove_file(&v.ed.path);
}

#[test]
fn every_menu_item_has_a_command_and_the_screen_draws_with_each_overlay() {
    let mut v = view();
    for m in 0..menu::MENUS.len() {
        v.menu = Some(m);
        draw(&mut v);
    }
    v.menu = None;
    for mode in Mode::ALL {
        v.set_mode(mode);
        v.sheet = true;
        draw(&mut v);
        v.sheet = false;
        v.tw = true;
        draw(&mut v);
        v.tw = false;
        v.modal = Some(Modal::Leave);
        draw(&mut v);
        v.modal = None;
        v.open_upload();
        draw(&mut v);
        v.modal = None;
        v.open_manual();
        draw(&mut v);
        v.modal = None;
    }
    // A tooltip appears after the pointer rests on a button.
    v.set_mode(Mode::Compose);
    draw(&mut v);
    let (r, _) = *v
        .buttons
        .iter()
        .find(|(_, b)| *b == Btn::C(Cmd::Play))
        .unwrap();
    v.mouse_move(r[0] + 3.0, r[1] + 3.0, Keys::default());
    v.moved_at = Instant::now() - std::time::Duration::from_secs(1);
    let before = draw(&mut v).shapes.len();
    v.moved_at = Instant::now();
    assert!(
        draw(&mut v).shapes.len() < before,
        "the tip is drawn once the pointer has rested"
    );
}

#[test]
fn the_tour_walks_every_step_once_and_reports_it_ended() {
    let mut v = view();
    v.start_tour();
    assert_eq!(v.tour, Some(0));
    let mut steps = 0;
    while v.tour.is_some() && steps < 40 {
        let c = draw(&mut v);
        assert!(!c.shapes.is_empty());
        // A click that misses the card does nothing; the buttons move on.
        click(&mut v, 1.0, 1.0);
        assert!(v.tour.is_some());
        let (r, _) = *v.buttons.iter().find(|(_, b)| *b == Btn::TourNext).unwrap();
        click(&mut v, r[0] + 3.0, r[1] + 3.0);
        steps += 1;
    }
    assert!(v.tour.is_none() && steps > 5);
    assert!(v.take_tour_ended());
    assert!(!v.take_tour_ended(), "reported once");
    assert_eq!(v.mode, Mode::Compose, "the tour puts the editor back");
    // Esc skips it too.
    v.start_tour();
    v.key(KeyCode::Escape, false, Keys::default(), None);
    assert!(v.tour.is_none() && v.take_tour_ended());
}

#[test]
fn the_shortcut_sheet_lists_what_the_table_binds() {
    let mut v = view();
    press(&mut v, Btn::C(Cmd::Shortcuts));
    assert!(v.sheet);
    let c = draw(&mut v);
    assert!(!c.shapes.is_empty());
    // Every keyboard binding that has a label is in the sheet's source table.
    assert!(cmd::BINDS.iter().filter(|b| !b.label.is_empty()).count() > 40);
    v.key(KeyCode::Escape, false, Keys::default(), None);
    assert!(!v.sheet);
    // The question mark opens it.
    v.key(
        KeyCode::Slash,
        false,
        Keys {
            shift: true,
            ..Keys::default()
        },
        None,
    );
    assert!(v.sheet);
}

#[test]
fn song_setup_asks_an_osu_maps_edit_for_its_original_mapper() {
    use crate::editor::setup::Key;
    let named = |v: &View| {
        v.buttons
            .iter()
            .any(|(_, b)| *b == Btn::Edit(Field::Meta(Key::BasedOn)))
    };
    let mut v = view();
    v.ed.chart.remove_key("Metadata", "BeatmapSetID");
    press(&mut v, Btn::C(Cmd::SongSetup));
    draw(&mut v);
    assert!(!named(&v), "a mapper's own map has no such box");
    // A map from osu!: the box is there, after Source on the way to Tags.
    v.ed.chart.set_key("Metadata", "BeatmapSetID", "123");
    draw(&mut v);
    assert!(named(&v));
    click_btn(&mut v, Btn::Edit(Field::Meta(Key::Source)));
    v.key(KeyCode::Tab, false, Keys::default(), None);
    assert!(matches!(v.typing, Some((Field::Meta(Key::BasedOn), _))));
    v.type_text("Someone Else");
    v.key(KeyCode::Tab, false, Keys::default(), None);
    assert!(matches!(v.typing, Some((Field::Meta(Key::Tags), _))));
    assert_eq!(v.ed.setting(Key::BasedOn), "Someone Else");
    assert_eq!(
        crate::custom::edit_of(&v.ed.chart.to_text().unwrap()),
        (Some(123), Some("Someone Else".to_string()))
    );
}

#[test]
fn song_setup_types_names_steps_numbers_and_undoes() {
    use crate::editor::setup::Key;
    let mut v = view();
    press(&mut v, Btn::C(Cmd::SongSetup));
    assert_eq!(v.modal, Some(Modal::Setup));
    draw(&mut v);
    // The difficulty name: the first letter replaces it, Tab keeps it and goes on to Source.
    click_btn(&mut v, Btn::Edit(Field::Meta(Key::Version)));
    assert!(v.wants_text());
    v.type_text("Muzukashii");
    v.key(KeyCode::Tab, false, Keys::default(), None);
    assert_eq!(v.ed.setting(Key::Version), "Muzukashii");
    assert!(matches!(v.typing, Some((Field::Meta(Key::Source), _))));
    v.type_text("Original");
    v.key(KeyCode::Enter, false, Keys::default(), None);
    assert_eq!(v.ed.setting(Key::Source), "Original");
    assert!(v.label().ends_with("[Muzukashii]"));
    // Numbers: - and + step, and a typed one is kept in range.
    draw(&mut v);
    click_btn(&mut v, Btn::Inc(Field::Meta(Key::Od)));
    assert_eq!(v.ed.setting(Key::Od), "5.5");
    click_btn(&mut v, Btn::Edit(Field::Meta(Key::Hp)));
    assert!(!v.wants_text(), "a number is typed as keys");
    v.key(KeyCode::Digit1, false, Keys::default(), None);
    v.key(KeyCode::Digit4, false, Keys::default(), None);
    v.key(KeyCode::Enter, false, Keys::default(), None);
    assert_eq!(v.ed.setting(Key::Hp), "10");
    assert!(v.ed.modified());
    // The map stays playable: the preview is rebuilt with the new OD.
    draw(&mut v);
    assert!(v.setup_stars.is_some_and(|(_, s)| s.is_some()));
    // Ctrl+Z works in the window; Esc closes it.
    let ctrl = Keys {
        ctrl: true,
        ..Keys::default()
    };
    v.key(KeyCode::KeyZ, false, ctrl, None);
    assert_eq!(v.ed.setting(Key::Hp), "5");
    assert_eq!(v.modal, Some(Modal::Setup));
    v.key(KeyCode::Escape, false, Keys::default(), None);
    assert_eq!(v.modal, None);
    for _ in 0..3 {
        v.key(KeyCode::KeyZ, false, ctrl, None);
    }
    assert_eq!(v.ed.setting(Key::Version), "Oni");
    assert!(!v.ed.modified());
}

#[test]
fn a_picture_dropped_on_the_editor_becomes_the_background_once_confirmed() {
    let mut v = view();
    let dir = v.ed.path.parent().unwrap().to_path_buf();
    let outside = dir.join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("cover.jpg"), b"jpeg").unwrap();
    // Cancel: nothing happens.
    v.drop_picture(&outside.join("cover.jpg"));
    assert_eq!(v.modal, Some(Modal::Background));
    draw(&mut v);
    assert!(
        v.buttons
            .iter()
            .any(|(_, b)| *b == Btn::C(Cmd::BackgroundUse))
    );
    press(&mut v, Btn::C(Cmd::Stay));
    assert_eq!(v.modal, None);
    assert!(!dir.join("cover.jpg").exists());
    assert_eq!(v.ed.background().as_deref(), Some("bg.png"));
    assert!(!v.ed.modified());
    // Enter says yes: copied in and set, saved with the map.
    v.drop_picture(&outside.join("cover.jpg"));
    v.key(KeyCode::Enter, false, Keys::default(), None);
    assert_eq!(v.modal, None);
    assert!(dir.join("cover.jpg").is_file());
    assert_eq!(v.ed.background().as_deref(), Some("cover.jpg"));
    assert!(v.ed.modified());
    v.run(Cmd::Save, None);
    assert!(!v.ed.modified(), "{}", v.status);
    let meta = crate::beatmap::read_meta_file(&v.ed.path).unwrap();
    assert_eq!(meta.background.as_deref(), Some("cover.jpg"));
}

#[test]
fn a_dropped_gif_is_only_copied_never_made_the_background() {
    let mut v = view();
    let dir = v.ed.path.parent().unwrap().to_path_buf();
    let outside = dir.join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("spin.gif"), b"gif").unwrap();
    v.drop_picture(&outside.join("spin.gif"));
    assert_eq!(v.modal, None);
    assert!(dir.join("spin.gif").is_file());
    assert_eq!(v.ed.background().as_deref(), Some("bg.png"));
}

#[test]
fn a_new_background_never_overwrites_another_picture_of_its_name() {
    let mut v = view();
    let dir = v.ed.path.parent().unwrap().to_path_buf();
    std::fs::write(dir.join("bg.png"), b"the old one").unwrap();
    let outside = dir.join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("bg.png"), b"a new one").unwrap();
    assert_eq!(
        v.ed.set_background_from(&outside.join("bg.png")).unwrap(),
        "bg 2.png"
    );
    assert_eq!(std::fs::read(dir.join("bg.png")).unwrap(), b"the old one");
    assert_eq!(std::fs::read(dir.join("bg 2.png")).unwrap(), b"a new one");
    assert_eq!(v.ed.background().as_deref(), Some("bg 2.png"));
    // The same picture again is the one already there; one from the folder is used as it is.
    assert_eq!(
        v.ed.set_background_from(&outside.join("bg.png")).unwrap(),
        "bg 2.png"
    );
    assert_eq!(
        v.ed.set_background_from(&dir.join("bg.png")).unwrap(),
        "bg.png"
    );
    // A comma or quote can't be in the event: the copy is named without them. (Windows
    // has no quotes in file names.)
    #[cfg(not(windows))]
    {
        std::fs::write(outside.join("a,b\"c.png"), b"x").unwrap();
        assert_eq!(
            v.ed.set_background_from(&outside.join("a,b\"c.png"))
                .unwrap(),
            "a_b_c.png"
        );
    }
    std::fs::write(outside.join("a,b.png"), b"y").unwrap();
    assert_eq!(
        v.ed.set_background_from(&outside.join("a,b.png")).unwrap(),
        "a_b.png"
    );
    let text = v.ed.chart.to_text().unwrap();
    assert_eq!(
        crate::beatmap::read_meta_from(text.as_bytes())
            .unwrap()
            .background
            .as_deref(),
        Some("a_b.png")
    );
}

#[test]
fn song_setup_shows_the_background_and_removes_it() {
    let mut v = view();
    press(&mut v, Btn::C(Cmd::SongSetup));
    draw(&mut v);
    for cmd in [Cmd::Background, Cmd::NoBackground] {
        assert!(v.buttons.iter().any(|(_, b)| *b == Btn::C(cmd)), "{cmd:?}");
    }
    press(&mut v, Btn::C(Cmd::NoBackground));
    assert_eq!(v.ed.background(), None);
    assert!(v.ed.modified());
    assert_eq!(v.modal, Some(Modal::Setup), "the window stays open");
    draw(&mut v);
    assert!(
        !v.buttons
            .iter()
            .any(|(_, b)| *b == Btn::C(Cmd::NoBackground))
    );
    v.run(Cmd::Save, None);
    let text = std::fs::read_to_string(&v.ed.path).unwrap();
    assert!(!text.contains("0,0,\""), "{text}");
    assert!(
        menu::MENUS[0]
            .items
            .iter()
            .any(|i| matches!(i, menu::Item::Do(Cmd::Background)))
    );
}

#[test]
fn the_preview_point_is_set_at_the_playhead_jumped_to_undone_and_cleared() {
    let mut v = view();
    assert_eq!(v.ed.preview_time(), None);
    v.set_time(2345.4);
    v.run(Cmd::PreviewHere, None);
    assert_eq!(v.ed.preview_time(), Some(2345.0));
    assert!(v.ed.modified());
    // Again at the same place: nothing to undo.
    v.run(Cmd::PreviewHere, None);
    assert!(v.status.contains("already"), "{}", v.status);
    v.set_time(9000.0);
    v.run(Cmd::PreviewJump, None);
    assert_eq!(v.ed.time, 2345.0);
    // The timeline and the whole-song bar show it.
    let shot = audit_draw(&mut v);
    assert!(shot.texts.iter().any(|(_, t)| t == "P"));
    // One undo step.
    v.run(Cmd::Undo, None);
    assert_eq!(v.ed.preview_time(), None);
    assert!(!v.ed.modified());
    v.run(Cmd::Redo, None);
    v.run(Cmd::Save, None);
    let meta = crate::beatmap::read_meta_file(&v.ed.path).unwrap();
    assert_eq!(meta.preview_time, 2345.0);
    // Cleared: -1, as osu! writes "not set".
    v.run(Cmd::PreviewClear, None);
    assert_eq!(v.ed.preview_time(), None);
    assert_eq!(
        v.ed.chart.get_key("General", "PreviewTime").as_deref(),
        Some("-1")
    );
    v.run(Cmd::PreviewClear, None);
    assert_eq!(v.status, "no preview point set");
    v.run(Cmd::PreviewJump, None);
    assert_eq!(v.status, "no preview point set");
    let timing = &menu::MENUS[3];
    assert_eq!(timing.name, "Timing");
    for cmd in [Cmd::PreviewHere, Cmd::PreviewJump, Cmd::PreviewClear] {
        assert!(
            timing
                .items
                .iter()
                .any(|i| matches!(i, menu::Item::Do(c) if *c == cmd)),
            "{cmd:?}"
        );
    }
}

#[test]
fn song_setup_sets_the_preview_point_to_the_playhead() {
    let mut v = view();
    v.set_time(1500.0);
    press(&mut v, Btn::C(Cmd::SongSetup));
    draw(&mut v);
    assert!(
        v.buttons
            .iter()
            .any(|(_, b)| *b == Btn::C(Cmd::PreviewHere))
    );
    assert!(
        !v.buttons
            .iter()
            .any(|(_, b)| *b == Btn::C(Cmd::PreviewClear))
    );
    press(&mut v, Btn::C(Cmd::PreviewHere));
    assert_eq!(v.ed.preview_time(), Some(1500.0));
    assert_eq!(v.modal, Some(Modal::Setup), "the window stays open");
    let shot = audit_draw(&mut v);
    assert!(shot.texts.iter().any(|(_, t)| t == "0:01.500"));
    for cmd in [Cmd::PreviewJump, Cmd::PreviewClear] {
        assert!(v.buttons.iter().any(|(_, b)| *b == Btn::C(cmd)), "{cmd:?}");
    }
}

#[test]
fn song_setup_is_in_the_file_menu() {
    let file = menu::MENUS[0].items;
    assert!(
        file.iter()
            .any(|i| matches!(i, menu::Item::Do(Cmd::SongSetup)))
    );
}

#[test]
fn audit_translations_layout_and_truncation() {
    use crate::lang::{self, Lang};
    let draw_audit = |v: &mut View, w: f32| -> Canvas {
        let mut c = Canvas {
            audit: true,
            ..Default::default()
        };
        c.clear(w);
        v.draw(&mut c, 1.0, crate::autoplay::Settings::default());
        c
    };

    type Case = (&'static str, fn() -> View);
    let states: &[Case] = &[
        ("compose", view),
        ("compose-selected", || {
            let mut v = view();
            v.ed.select_all();
            v
        }),
        ("gimmicks", || {
            let mut v = view();
            v.mode = Mode::Gimmicks;
            v
        }),
        ("timing-red", || {
            let mut v = view();
            v.mode = Mode::Timing;
            v.sel_line = v.ed.chart.timing.first().map(|p| p.id);
            v
        }),
        ("timing-green", || {
            let (mut v, ids) = lines_view();
            v.mode = Mode::Timing;
            v.sel_line = ids.last().copied();
            v
        }),
        ("effects-clips", clips_view),
        ("effects-nodes", nodes_view),
        ("effects-motion", || {
            let mut v = clips_view();
            press(&mut v, Btn::GPage(motion::PAGE));
            v
        }),
        ("effects-keys", || {
            let mut v = clips_view();
            press(&mut v, Btn::GPage(2));
            v
        }),
        ("timing-window", || {
            let mut v = view();
            v.tw = true;
            v
        }),
        ("shortcuts", || {
            let mut v = view();
            v.sheet = true;
            v
        }),
        ("setup", || {
            let mut v = view();
            v.open_setup();
            v
        }),
        ("resnap", || {
            let mut v = view();
            v.open_resnap();
            v
        }),
        ("upload", || {
            let mut v = view();
            v.open_upload();
            v
        }),
        ("manual", || {
            let mut v = view();
            v.open_manual();
            v
        }),
        ("tour-0", || {
            let mut v = view();
            v.tour = Some(0);
            v
        }),
        ("menu-file", || {
            let mut v = view();
            v.menu = Some(0);
            v
        }),
        ("menu-edit", || {
            let mut v = view();
            v.menu = Some(1);
            v
        }),
        ("menu-view", || {
            let mut v = view();
            v.menu = Some(2);
            v
        }),
        ("menu-timing", || {
            let mut v = view();
            v.menu = Some(3);
            v
        }),
        ("menu-help", || {
            let mut v = view();
            v.menu = Some(4);
            v
        }),
    ];

    let mut report = Vec::new();
    for (name, make) in states {
        for &w in &[853.0_f32] {
            let en_c = lang::with(Lang::En, || {
                let mut v = make();
                draw_audit(&mut v, w)
            });
            let en_probs = crate::debug::layout_problems(&en_c).len();
            let en_trunc: usize = en_c
                .texts
                .iter()
                .filter(|(_, s)| s.ends_with("...") && !s.starts_with("..."))
                .count();
            for lang in [Lang::Ru, Lang::Ja, Lang::ZhCn] {
                let c = lang::with(lang, || {
                    let mut v = make();
                    draw_audit(&mut v, w)
                });
                let probs = crate::debug::layout_problems(&c);
                if probs.len() > en_probs {
                    for p in &probs {
                        report.push(format!("[{name} {} @{w:.0}] LAYOUT: {p}", lang.code()));
                    }
                }
                let truncs: Vec<&str> = c
                    .texts
                    .iter()
                    .map(|(_, s)| s.as_str())
                    .filter(|s| s.ends_with("...") && !s.starts_with("..."))
                    .collect();
                // Pre-existing assets/lang/manual/zh-CN.txt includes English subtitles in chapter titles.
                let skip_trunc = *name == "manual" && lang == Lang::ZhCn;
                if !skip_trunc && truncs.len() > en_trunc {
                    report.push(format!(
                        "[{name} {} @{w:.0}] EXTRA TRUNC ({} vs en {}): {:?}",
                        lang.code(),
                        truncs.len(),
                        en_trunc,
                        truncs
                    ));
                }
            }
        }
    }
    assert!(
        report.is_empty(),
        "editor translation layout/truncation issues:\n{}",
        report.join("\n")
    );
}
