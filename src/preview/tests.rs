use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::audio::{self, Engine};
use crate::beatmap;
use crate::difficulty;
use crate::hit::{Canvas, Hit};
use crate::library::Entry;

use super::panel::{SPLIT_LANE_FILL, SPLIT_REACH_MIN, Split, SplitLane};
use super::playback::{
    RATE_DEBOUNCE, audio_path, beat_at, new_preview_game, played_long_enough, song_length,
};
use super::reach::{FOUR_THREE, SIXTEEN_NINE, lane_fit, lane_reach};
use super::timeline::{BARE_GRAPH_H, draw_graph};
use super::types::{Details, PpSim, Preview};

mod beat_tests {
    #[test]
    fn a_shown_rating_counts_to_the_new_one_and_keeps_its_value_while_none_comes() {
        let mut shown = None;
        assert_eq!(
            follow(&mut shown, Some(3.0), 16.0),
            Some(3.0),
            "at once from nothing"
        );
        assert_eq!(
            follow(&mut shown, None, 16.0),
            None,
            "nothing shown while it's worked out"
        );
        assert_eq!(shown, Some(3.0), "kept to count from");
        let mut last = 3.0;
        for _ in 0..40 {
            let v = follow(&mut shown, Some(5.5), 16.0).expect("a value");
            assert!(v >= last && v <= 5.5, "counting up: {last} then {v}");
            last = v;
        }
        assert_eq!(last, 5.5, "there in the end");
        let mut pp = Some([100.0, 90.0, 80.0]);
        for _ in 0..40 {
            follow_pp(&mut pp, Some([200.0, 180.0, 160.0]), 16.0);
        }
        assert_eq!(pp, Some([200.0, 180.0, 160.0]));
    }

    use super::super::bare::{follow, follow_pp};
    use super::*;
    use crate::beatmap::ControlPoint;

    #[test]
    fn details_show_with_the_map_and_the_autoplay_waits_for_its_music() {
        let map = beatmap::calibration_map(500.0, 4, 16);
        let library = [Entry::new(
            PathBuf::from("/nonexistent/a.osu"),
            map.meta.clone(),
        )];
        let mut p = Preview {
            seen: Some(0),
            ..Default::default()
        };
        let draw = |p: &mut Preview| {
            let mut c = Canvas::default();
            c.clear(853.3);
            let autoplay = p
                .draw_panel(
                    &mut c,
                    &library,
                    500.0,
                    40.0,
                    340.0,
                    400.0,
                    1.0,
                    None,
                    Some(("Play from", "Shift+Enter")),
                    None,
                    None,
                )
                .is_some();
            (autoplay, c.shapes.len())
        };
        let (_, empty) = draw(&mut p);
        p.game = Some(new_preview_game(&map, 1.0));
        p.map = Some((0, map.clone(), Details::of(&map), difficulty::analyze(&map)));
        let (autoplay, with_map) = draw(&mut p);
        assert!(!autoplay);
        assert!(with_map > empty, "the details are there before the music");
        assert!(
            p.graph_rect.is_none() && p.play_rect.is_none(),
            "nothing to seek in yet"
        );

        p.ready_for = Some(0);
        assert!(draw(&mut p).0);
        assert!(p.graph_rect.is_some());
    }

    #[test]
    fn a_map_reaching_off_the_lane_grows_the_box_into_the_room_below() {
        let map = beatmap::calibration_map(500.0, 4, 16);
        let library = [Entry::new(
            PathBuf::from("/nonexistent/a.osu"),
            map.meta.clone(),
        )];
        let mut p = Preview {
            seen: Some(0),
            map: Some((0, map.clone(), Details::of(&map), difficulty::analyze(&map))),
            ..Default::default()
        };
        let box_h = |p: &mut Preview, h: f32| {
            let mut c = Canvas::default();
            c.clear(853.3);
            p.draw_panel(
                &mut c, &library, 500.0, 40.0, 340.0, h, 1.0, None, None, None, None,
            );
            p.box_rect.unwrap()[3]
        };
        let plain = box_h(&mut p, 1000.0);
        // Picked long ago: no easing left.
        let lane = lane_reach();
        let at = Instant::now() - Duration::from_secs(5);
        p.reach = (lane, [lane[0] - 40.0, lane[1] + 60.0], Some(at));
        let tall = box_h(&mut p, 1000.0);
        let k = plain / (lane[1] - lane[0]);
        assert!((tall - plain - 100.0 * k).abs() < 0.5, "{plain} -> {tall}");
        // No room under the panel: the lane's height, no more.
        let cramped = box_h(&mut p, 0.0);
        assert!((cramped - plain).abs() < 0.5, "{plain} -> {cramped}");
    }

    #[test]
    fn whatever_is_drawn_over_the_preview_takes_the_pointer() {
        let map = beatmap::calibration_map(500.0, 4, 16);
        let library = [Entry::new(
            PathBuf::from("/nonexistent/a.osu"),
            map.meta.clone(),
        )];
        let mut p = Preview {
            seen: Some(0),
            ready_for: Some(0),
            game: Some(new_preview_game(&map, 1.0)),
            map: Some((0, map.clone(), Details::of(&map), difficulty::analyze(&map))),
            marker: Some((audio_path(&library[0]), 1000.0)),
            ..Default::default()
        };
        let mut c = Canvas::default();
        c.clear(853.3);
        p.draw_panel(
            &mut c,
            &library,
            500.0,
            40.0,
            340.0,
            400.0,
            1.0,
            None,
            Some(("Play from", "Shift+Enter")),
            None,
            None,
        );
        let top = |c: &Canvas, x: f32, y: f32| {
            c.hits
                .iter()
                .rev()
                .find(|h| h.contains(x, y))
                .map(|h| h.hit)
        };
        let [bx, by, bw, bh] = p.box_rect.unwrap();
        let [gx, gy, gw, gh] = p.graph_rect.unwrap();
        let [px, py, pw, ph] = p.play_rect.unwrap();
        let spots = [
            (bx + bw / 2.0, by + bh / 2.0),
            (gx + gw / 2.0, gy + gh / 2.0),
            (px + pw / 2.0, py + ph / 2.0),
        ];
        for (x, y) in spots {
            assert!(matches!(top(&c, x, y), Some(Hit::Preview)));
        }
        // An overlay over everything, like the friends panel.
        c.hit(0.0, 0.0, 853.3, 480.0, Hit::SocialPanel);
        for (x, y) in spots {
            assert!(matches!(top(&c, x, y), Some(Hit::SocialPanel)));
        }
    }

    /// Notes a TJA chart brings in from above or below the lane (#SCROLL with an imaginary
    /// part) are cut to the lane's box, hard: none of them shows over what's above or under it.
    #[test]
    fn notes_from_above_or_below_are_cut_to_the_lane() {
        // Without the interface's animations: the lane all there at once.
        crate::render::set_frame_theme(Some(crate::render::Theme {
            animations: false,
            ..crate::render::Theme::default()
        }));
        let text = format!(
            "TITLE:Sideways\nBPM:120\nOFFSET:0\nCOURSE:Oni\n#START\n#SCROLL 0.5+2i\n{}#END\n",
            "1111,\n".repeat(8)
        );
        let map = taiko_logic::tja::parse(&text)
            .unwrap()
            .courses
            .remove(0)
            .map;
        let library = [Entry::new(
            PathBuf::from("/nonexistent/a.tja"),
            map.meta.clone(),
        )];
        let mut game = new_preview_game(&map, 1.0);
        game.game.set_time(3000.0);
        let mut p = Preview {
            seen: Some(0),
            ready_for: Some(0),
            game: Some(game),
            map: Some((0, map.clone(), Details::of(&map), difficulty::analyze(&map))),
            bare: true,
            ..Default::default()
        };
        let mut c = Canvas::default();
        c.clear(853.3);
        p.draw_panel(
            &mut c, &library, 500.0, 40.0, 340.0, 400.0, 1.0, None, None, None, None,
        );
        let [bx, by, bw, bh] = p.box_rect.expect("the lane");
        let (mut seen, mut outside) = (0, 0);
        for (k, sh) in c.shapes.iter().enumerate() {
            let red = sh.fill[3] > 0.5 && sh.fill[0] > 0.8 && sh.fill[1] < 0.4 && sh.fill[2] < 0.4;
            let round = sh.half[0] > 1.5 && (sh.half[0] - sh.half[1]).abs() < 0.01;
            if !red || !round || sh.center[0] < bx || sh.center[0] > bx + bw {
                continue;
            }
            let drawn = [
                sh.center[0] - sh.half[0],
                sh.center[1] - sh.half[1],
                sh.center[0] + sh.half[0],
                sh.center[1] + sh.half[1],
            ];
            if drawn[1] < by - 0.5 || drawn[3] > by + bh + 0.5 {
                outside += 1;
            }
            // Where it shows: cut by every clip it's under.
            let mut r = drawn;
            for (range, [x, y, w, h]) in &c.clips {
                if range.contains(&k) {
                    r = [r[0].max(*x), r[1].max(*y), r[2].min(x + w), r[3].min(y + h)];
                }
            }
            if r[0] >= r[2] || r[1] >= r[3] {
                continue;
            }
            seen += 1;
            assert!(
                r[1] >= by - 0.5 && r[3] <= by + bh + 0.5,
                "a note shows at {r:?}, outside the lane {by}..{}",
                by + bh
            );
        }
        assert!(seen > 0, "notes in the lane");
        assert!(outside > 0, "notes drawn from outside the lane, to be cut");
    }

    /// Song select's preview section: the scale comes from the section's whole height, once. A
    /// plain map's lane at most its usual size; a .tko map reaching all over the screen fitted
    /// whole into the box, never smaller than half a plain map's (no dots), bigger the taller
    /// the section; the density graph taller than the bare timeline.
    #[test]
    fn split_the_lanes_scale_fits_a_tko_maps_whole_reach_and_never_makes_it_tiny() {
        let (band, k_max) = (100.0, 0.7);
        let plain = SplitLane::new([0.0, 400.0], band, band, k_max);
        assert!(plain.k <= k_max + 1e-6, "{plain:?}");
        assert!(
            plain.k * band <= plain.lane[1] * SPLIT_LANE_FILL + 1e-3,
            "{plain:?}"
        );
        assert_eq!(plain.fit, 1.0);
        assert!(plain.graph_h > BARE_GRAPH_H, "{plain:?}");
        let tko = SplitLane::new([0.0, 400.0], band, 480.0, k_max);
        assert!(
            tko.k * 480.0 <= tko.lane[1] + 0.01,
            "the whole reach in: {tko:?}"
        );
        assert_eq!(tko.fit, 1.0, "{tko:?}");
        assert!(tko.k >= plain.k * SPLIT_REACH_MIN - 1e-6, "{tko:?}");
        assert!(tko.k > 0.5 * plain.k, "not tiny: {tko:?} vs {plain:?}");
        let short = SplitLane::new([0.0, 200.0], band, 480.0, k_max);
        let short_plain = (short.lane[1] * SPLIT_LANE_FILL / band).min(k_max);
        assert!(
            tko.k > short.k,
            "bigger in a taller section: {tko:?} {short:?}"
        );
        assert!(
            (short.k - short_plain * SPLIT_REACH_MIN).abs() < 1e-4 && short.fit < 1.0,
            "at least half a plain map's, the rest cut: {short:?}"
        );
    }

    /// In song select's sections (split), the lane's notes and drum are scaled to the lane's box
    /// with room round them: big ones reach neither its edges nor the hint along its bottom.
    #[test]
    fn split_the_notes_fit_the_lane_with_room_and_clear_the_hint() {
        crate::render::set_frame_theme(Some(crate::render::Theme {
            animations: false,
            ..crate::render::Theme::default()
        }));
        let text = format!(
            "TITLE:Big\nBPM:120\nOFFSET:0\nCOURSE:Oni\n#START\n{}#END\n",
            "3434,\n".repeat(16)
        );
        let map = taiko_logic::tja::parse(&text)
            .unwrap()
            .courses
            .remove(0)
            .map;
        let library = [Entry::new(
            PathBuf::from("/nonexistent/a.tja"),
            map.meta.clone(),
        )];
        let mut game = new_preview_game(&map, 1.0);
        game.game.set_time(3000.0);
        let mut p = Preview {
            seen: Some(0),
            ready_for: Some(0),
            game: Some(game),
            map: Some((0, map.clone(), Details::of(&map), difficulty::analyze(&map))),
            bare: true,
            split: Some(Split {
                head: 120.0,
                area: Some([200.0, 200.0]),
            }),
            ..Default::default()
        };
        let mut c = Canvas {
            audit: true,
            ..Canvas::default()
        };
        c.clear(853.3);
        p.draw_panel(
            &mut c,
            &library,
            500.0,
            40.0,
            340.0,
            400.0,
            1.0,
            None,
            Some(("Play from", "Shift+Enter")),
            None,
            None,
        );
        let [bx, by, _, bh] = p.box_rect.expect("the lane");
        let hint = c
            .texts
            .iter()
            .find(|(_, t)| t.starts_with("click: fullscreen"))
            .map(|(r, _)| {
                c.shapes[r.clone()].iter().fold(
                    [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
                    |[x0, y0, x1, y1], g| {
                        [
                            x0.min(g.center[0] - g.half[0]),
                            y0.min(g.center[1] - g.half[1]),
                            x1.max(g.center[0] + g.half[0]),
                            y1.max(g.center[1] + g.half[1]),
                        ]
                    },
                )
            })
            .expect("the hint");
        let mut seen = 0;
        for sh in &c.shapes {
            let circle = sh.half[0] > 3.0
                && (sh.half[0] - sh.half[1]).abs() < 0.01
                && sh.params[0] >= sh.half[0] - 0.01
                && sh.params[3] < 10.0
                && sh.fill[3] > 0.5;
            let near = sh.center[0] >= bx && (sh.center[1] - (by + bh / 2.0)).abs() < bh;
            if !circle || !near {
                continue;
            }
            seen += 1;
            let r = [
                sh.center[0] - sh.half[0],
                sh.center[1] - sh.half[1],
                sh.center[0] + sh.half[0],
                sh.center[1] + sh.half[1],
            ];
            // An eighth of the lane at least above and under the biggest of them.
            let room = bh * 0.12;
            assert!(
                r[1] >= by + room && r[3] <= by + bh - room,
                "a circle at {}..{}, in the lane {by}..{}",
                r[1],
                r[3],
                by + bh
            );
            let apart = r[2] <= hint[0] || r[0] >= hint[2] || r[3] <= hint[1] || r[1] >= hint[3];
            assert!(apart, "a circle {r:?} over the hint {hint:?}");
        }
        assert!(seen > 3, "notes on the lane: {seen}");
    }

    #[test]
    fn bare_the_timeline_is_as_wide_as_the_lanes_tile() {
        let map = beatmap::calibration_map(500.0, 4, 16);
        let library = [Entry::new(
            PathBuf::from("/nonexistent/a.osu"),
            map.meta.clone(),
        )];
        let mut p = Preview {
            seen: Some(0),
            ready_for: Some(0),
            game: Some(new_preview_game(&map, 1.0)),
            map: Some((0, map.clone(), Details::of(&map), difficulty::analyze(&map))),
            bare: true,
            ..Default::default()
        };
        let mut c = Canvas::default();
        c.clear(853.3);
        p.draw_panel(
            &mut c, &library, 500.0, 40.0, 340.0, 400.0, 1.0, None, None, None, None,
        );
        let [_, by, _, bh] = p.box_rect.expect("the lane");
        let fill = crate::style::surface_fill(crate::style::Surface::Raised);
        let tile = c
            .shapes
            .iter()
            .find(|sh| {
                sh.fill == fill
                    && sh.params[0] == crate::style::radius::SMALL
                    && (sh.center[1] - (by + bh / 2.0)).abs() < 0.5
                    && (sh.half[1] * 2.0 - bh).abs() < 0.5
            })
            .expect("the lane's tile");
        let (left, right) = (tile.center[0] - tile.half[0], tile.center[0] + tile.half[0]);
        let [gx, _, gw, _] = p.graph_rect.expect("the timeline");
        assert!(
            (gx - left).abs() < 0.01 && (gx + gw - right).abs() < 0.01,
            "the timeline {gx}..{} under the tile {left}..{right}",
            gx + gw
        );
    }

    #[test]
    fn bare_the_drum_starts_the_lanes_tile_unless_its_off() {
        let map = beatmap::calibration_map(500.0, 4, 16);
        let library = [Entry::new(
            PathBuf::from("/nonexistent/a.osu"),
            map.meta.clone(),
        )];
        let panel_ink = crate::render::rgba(0x191921, 1.0);
        for hide_drum in [false, true] {
            let mut p = Preview {
                seen: Some(0),
                ready_for: Some(0),
                game: Some(new_preview_game(&map, 1.0)),
                map: Some((0, map.clone(), Details::of(&map), difficulty::analyze(&map))),
                bare: true,
                hide_drum,
                ..Default::default()
            };
            let mut c = Canvas::default();
            c.clear(853.3);
            let (_, clip) = p
                .draw_panel(
                    &mut c, &library, 500.0, 40.0, 340.0, 400.0, 1.0, None, None, None, None,
                )
                .expect("the lane drawn");
            let [_, by, _, bh] = p.box_rect.expect("the lane");
            let fill = crate::style::surface_fill(crate::style::Surface::Raised);
            let tile = c
                .shapes
                .iter()
                .find(|sh| {
                    sh.fill == fill
                        && sh.params[0] == crate::style::radius::SMALL
                        && (sh.center[1] - (by + bh / 2.0)).abs() < 0.5
                        && (sh.half[1] * 2.0 - bh).abs() < 0.5
                })
                .expect("the lane's tile");
            let left = tile.center[0] - tile.half[0];
            // The tile on the details' line either way, the lane cut at its edge.
            assert!((left - 514.0).abs() < 0.01, "the tile from {left}");
            assert!(
                (clip.x * 853.3 - left).abs() < 0.01,
                "cut from {}",
                clip.x * 853.3
            );
            let panels: Vec<&crate::render::Shape> = c
                .shapes
                .iter()
                .filter(|sh| {
                    sh.fill[3] > 0.0
                        && sh.fill[..3] == panel_ink[..3]
                        && (sh.half[1] * 2.0 - bh).abs() < 1.0
                })
                .collect();
            if hide_drum {
                assert!(panels.is_empty(), "no drum panel: {}", panels.len());
            } else {
                // Round at the tile's edge, square against the lane.
                assert!(
                    panels
                        .iter()
                        .any(|sh| (sh.center[0] - sh.half[0] - left).abs() < 0.01
                            && sh.params[0] == crate::style::radius::SMALL),
                    "the drum's panel from the tile's edge, round"
                );
                assert!(
                    panels.iter().any(|sh| sh.params[0] == 0.0),
                    "its square half"
                );
            }
        }
    }

    #[test]
    fn the_timelines_lines_stay_on_it_at_its_very_ends() {
        let g = difficulty::Graph {
            start: 0.0,
            end: 10_000.0,
            peaks: vec![0.5; 10],
            peaks_start: 0.0,
            section: 1000.0,
            peak_nps: 7.0,
            peak_nps_at: 1000.0,
            kiai: vec![(9000.0, 10_000.0)],
        };
        let rect = [100.0, 50.0, 300.0, 32.0];
        for boxed in [false, true] {
            // The playhead, the preview point and the start point at the start, then at the end.
            for (now, at) in [(0.0, 0.0), (10_000.0, 10_000.0)] {
                let mut c = Canvas::default();
                draw_graph(&mut c, &g, rect, now, at, Some(at), None, boxed);
                for sh in &c.shapes {
                    let (l, r) = (sh.center[0] - sh.half[0], sh.center[0] + sh.half[0]);
                    assert!(
                        l >= rect[0] - 1e-3 && r <= rect[0] + rect[2] + 1e-3,
                        "boxed {boxed}, at {at}: {l}..{r} out of {}..{}",
                        rect[0],
                        rect[0] + rect[2]
                    );
                }
            }
        }
    }

    #[test]
    fn another_map_picked_drops_the_start_point_even_on_the_same_song() {
        let map = beatmap::calibration_map(500.0, 4, 16);
        // Two difficulties of a set: one song.
        let library = [
            Entry::new(PathBuf::from("/nonexistent/a.osu"), map.meta.clone()),
            Entry::new(PathBuf::from("/nonexistent/b.osu"), map.meta.clone()),
        ];
        assert_eq!(audio_path(&library[0]), audio_path(&library[1]));
        let mut p = Preview {
            seen: Some(0),
            marker: Some((audio_path(&library[0]), 1000.0)),
            ..Default::default()
        };
        let now = Instant::now();
        let update = |p: &mut Preview, selected| {
            p.update(
                now,
                &library,
                selected,
                None,
                false,
                true,
                0.0,
                (1.0, false),
            );
        };
        update(&mut p, Some(0));
        assert_eq!(p.marker(&library[0]), Some(1000.0), "kept on its own map");
        update(&mut p, Some(1));
        assert_eq!(p.marker(&library[1]), None, "not on the other difficulty");
        update(&mut p, Some(0));
        assert_eq!(p.marker(&library[0]), None, "nor back on the first");
    }

    #[test]
    fn a_new_speed_doesnt_change_how_long_the_song_is() {
        let known = (PathBuf::from("a.mp3"), 214_000.0);
        assert_eq!(
            song_length(Some(214_500.0), Some(&known), Path::new("a.mp3"), 180_000.0),
            214_500.0
        );
        assert_eq!(
            song_length(None, Some(&known), Path::new("a.mp3"), 180_000.0),
            214_000.0,
            "its quick part stands in"
        );
        assert_eq!(
            song_length(None, Some(&known), Path::new("b.mp3"), 180_000.0),
            180_000.0,
            "a song not heard whole yet"
        );
        assert_eq!(
            song_length(None, None, Path::new("a.mp3"), 180_000.0),
            180_000.0
        );
    }

    #[test]
    fn green_lines_dont_move_the_beat() {
        let line = |time: f64, sv: f64| ControlPoint {
            time,
            beat_origin: 100.0,
            beat_length: 400.0,
            sv,
            kiai: false,
            volume: 1.0,
        };
        let points = [line(100.0, 1.0), line(1234.0, 1.5), line(2345.0, 0.75)];
        for t in [1200.0, 1300.0, 2400.0] {
            assert_eq!(beat_at(&points, t), Some((t - 100.0, 400.0)));
        }
    }
}

mod lane_fit_tests {
    use super::*;

    #[test]
    fn four_three_by_default_widening_to_sixteen_nine() {
        // At or under the default width: a 4:3 lane, scaled to the panel.
        assert_eq!(lane_fit(380.0, 380.0).1, FOUR_THREE);
        assert_eq!(lane_fit(300.0, 380.0).1, FOUR_THREE);
        // Wider: the same height, more lane.
        let (k, lane) = lane_fit(470.0, 380.0);
        assert!(
            (k - lane_fit(380.0, 380.0).0).abs() < 1e-5 && lane > FOUR_THREE && lane < SIXTEEN_NINE
        );
        // Much wider: 16:9 at most, scaled up past that.
        let (k, lane) = lane_fit(900.0, 380.0);
        assert_eq!(lane, SIXTEEN_NINE);
        assert!(k > lane_fit(380.0, 380.0).0);
    }

    #[test]
    fn a_song_just_put_on_cant_be_over_by_the_last_ones_position() {
        let now = Instant::now();
        let t = |ms: u64| now - Duration::from_millis(ms);
        assert!(
            !played_long_enough(Some(t(900)), now, 180_000.0),
            "under 3 s in"
        );
        assert!(played_long_enough(Some(t(3100)), now, 180_000.0));
        assert!(
            played_long_enough(None, now, 180_000.0),
            "nothing put on: no wait"
        );
        assert!(
            !played_long_enough(Some(t(900)), now, 4000.0),
            "half of a short one"
        );
        assert!(played_long_enough(Some(t(2100)), now, 4000.0));
    }
}

mod background_tests {
    use super::super::types::Image;
    use super::*;
    use crate::beatmap::Meta;

    /// The background asked for last, once it's read.
    fn shown(p: &mut Preview) -> (PathBuf, Option<Image>) {
        for _ in 0..500 {
            if let Some(read) = p.bg_rx.poll() {
                return read;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("no background read");
    }

    fn entry(path: &Path, title: &str, background: Option<&str>) -> Entry {
        let meta = Meta {
            title: title.into(),
            background: background.map(Into::into),
            ..Default::default()
        };
        Entry::new(path.to_path_buf(), meta)
    }

    #[test]
    fn a_tja_chart_without_a_picture_gets_one_drawn_and_an_osu_map_none() {
        let dir = std::env::temp_dir().join(format!("taiko-backdrop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbaImage::from_pixel(4, 2, image::Rgba([200, 10, 10, 255]))
            .save(dir.join("bg.png"))
            .unwrap();
        let chart = dir.join("song.tja#oni");
        let mut p = Preview::default();

        // Its own picture, as the chart names it.
        p.show_background_for(&entry(&chart, "Song", Some("bg.png")));
        let (path, img) = shown(&mut p);
        assert_eq!(path, dir.join("bg.png"));
        assert_eq!(img.map(|i| (i.width, i.height)), Some((4, 2)));

        // None, or one that isn't there: one drawn.
        for named in [None, Some("missing.png")] {
            let e = entry(&chart, "Song", named);
            p.show_background_for(&e);
            let (_, img) = shown(&mut p);
            let img = img.expect("drawn");
            assert_eq!(
                (img.width, img.height),
                (crate::backdrop::WIDTH, crate::backdrop::HEIGHT)
            );
        }

        // An osu! map without one stays without.
        p.show_background_for(&entry(&dir.join("a.osu"), "Song", None));
        assert!(p.bg_path.is_none() && !p.has_background);
        assert!(matches!(p.bg_upload, Some(None)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod sim_tests {
    use super::PpSim;

    #[test]
    fn a_simulated_play_comes_as_near_its_accuracy_as_whole_hits_can() {
        let sim = PpSim {
            accuracy: 0.98,
            misses: 2,
        };
        let (great, ok, miss) = sim.counts(1000);
        assert_eq!(great + ok + miss, 1000);
        assert_eq!(miss, 2);
        let acc = (f64::from(great) + f64::from(ok) / 2.0) / 1000.0;
        assert!((acc - 0.98).abs() <= 0.0005, "{acc}");
        // More accuracy than the misses leave room for: all the rest greats.
        let sim = PpSim {
            accuracy: 1.0,
            misses: 10,
        };
        assert_eq!(sim.counts(100), (90, 0, 10));
        // More misses than notes.
        assert_eq!(
            PpSim {
                accuracy: 0.9,
                misses: 500
            }
            .counts(100),
            (0, 0, 100)
        );
    }

    #[test]
    fn its_steps_stay_in_reach() {
        let mut sim = PpSim {
            accuracy: 0.998,
            misses: 0,
        };
        sim.step(0, 1);
        assert_eq!(sim.accuracy, 1.0);
        sim.step(1, -1);
        assert_eq!(sim.misses, 0);
        sim.step(1, 1);
        sim.step(0, -1);
        assert_eq!(sim.misses, 1);
        assert!((sim.accuracy - 0.995).abs() < 1e-9);
    }
}

mod rate_tests {
    use super::super::playback::DEBOUNCE;
    use super::*;
    use crate::regression::{harness, maps};
    use winit::keyboard::KeyCode;

    fn write_music(entry: &Entry, sample_rate: u32) {
        let data_len = sample_rate * 2 * 12;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        wav.extend_from_slice(b"\x02\0\x10\0data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        wav.resize(wav.len() + data_len as usize, 0);
        std::fs::write(audio_path(entry), wav).unwrap();
    }

    #[test]
    fn a_burst_of_rate_changes_keeps_the_preview_playing_until_one_final_decode() {
        let songs = harness::Songs::new("preview-rate", &[maps::basics()]);
        let library = songs.entries();
        let sample_rate = 8_000;
        let engine = Engine::silent_for_tests(sample_rate);
        write_music(&library[0], sample_rate);

        let mut state = harness::state_with(harness::config(), library);
        let mut now = Instant::now();
        harness::ready(&mut state, &mut now);
        state.open_preview();
        state.audio = Some(engine);
        state.preview.forget();
        assert!(harness::wait_for(&mut state, &mut now, |s| {
            s.preview.audio.as_ref().is_some_and(|song| song.full) && s.preview.ready(&s.library, 0)
        }));
        let original_job = state.preview.music_job.clone().unwrap();
        let chart_path = songs.paths[0].clone();
        let chart = std::fs::read(&chart_path).unwrap();
        std::fs::remove_file(&chart_path).unwrap();

        for expected in [1.05, 1.10, 1.15] {
            now += Duration::from_millis(50);
            harness::press(&mut state, KeyCode::BracketRight, now);
            harness::frame(&mut state, now);
            assert!((state.cfg.rate - expected).abs() < 1e-9);
            assert!(
                Arc::ptr_eq(state.preview.music_job.as_ref().unwrap(), &original_job),
                "an intermediate rate started decoding"
            );
            assert_eq!(
                state.preview.game_for(&state.library, 0).unwrap().rate(),
                1.0
            );
        }
        now += Duration::from_millis(149);
        harness::frame(&mut state, now);
        assert!(Arc::ptr_eq(
            state.preview.music_job.as_ref().unwrap(),
            &original_job
        ));

        // Hold the full decode so the audible time advances while the worker is pending.
        let decode_turn = audio::prepare_alone().unwrap();
        now += Duration::from_millis(1);
        state.audio.as_ref().unwrap().stamp_for_tests(now, 3_000.0);
        harness::frame(&mut state, now);
        let final_job = state.preview.music_job.clone().unwrap();
        assert!(!Arc::ptr_eq(&final_job, &original_job));
        assert_eq!(
            state.preview.game_for(&state.library, 0).unwrap().rate(),
            1.0
        );
        now += Duration::from_millis(400);
        state.audio.as_ref().unwrap().stamp_for_tests(now, 3_400.0);
        drop(decode_turn);
        assert!(harness::wait_for(&mut state, &mut now, |s| {
            s.preview.is_idle()
                && s.preview
                    .cached_track(&s.library[0], 1.15, s.cfg.rate_keep_pitch)
                    .is_some()
        }));
        assert!(Arc::ptr_eq(
            state.preview.music_job.as_ref().unwrap(),
            &final_job
        ));
        assert_eq!(
            state.preview.game_for(&state.library, 0).unwrap().rate(),
            1.15
        );
        assert!((state.preview.map.as_ref().unwrap().3.section - 460.0).abs() < 1e-9);
        let resume = state.audio.as_ref().unwrap().start_ms_for_tests() * 1.15;
        assert!(resume >= 3_399.9, "the audio jumped back to {resume} ms");

        std::fs::write(chart_path, chart).unwrap();
        now += Duration::from_millis(16);
        harness::press(&mut state, KeyCode::BracketRight, now);
        harness::frame(&mut state, now);
        assert_eq!(
            state.preview.game_for(&state.library, 0).unwrap().rate(),
            1.15
        );
        harness::press(&mut state, KeyCode::Enter, now);
        assert!(harness::wait_for(&mut state, &mut now, |s| s
            .scene
            .is_play()));
        assert_eq!(state.game().unwrap().rate(), 1.20);
    }

    /// Discord bug: a speed change in the paused fullscreen preview threw it back to 0:00 with
    /// no notes, and the new track played on behind the pause (paused, the music has no clock
    /// to carry on from).
    #[test]
    fn a_speed_change_while_held_keeps_the_preview_where_it_stood() {
        let songs = harness::Songs::new("held-speed", &[maps::basics()]);
        let library = songs.entries();
        let sample_rate = 8_000;
        write_music(&library[0], sample_rate);
        let engine = Engine::silent_for_tests(sample_rate);
        let mut p = Preview::default();
        let mut now = Instant::now();
        let update = |p: &mut Preview, now: Instant, rate| {
            p.update(
                now,
                &library,
                Some(0),
                Some(&engine),
                true,
                true,
                0.0,
                (rate, false),
            );
        };
        update(&mut p, now, 1.10);
        while !p.is_idle() && now.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(1));
            update(&mut p, Instant::now(), 1.10);
        }
        assert!(p.is_idle());
        p.held = true;
        engine.set_paused(true);
        p.game_for(&library, 0)
            .expect("initial preview")
            .seek(5_000.0, None, 0.0);
        now = Instant::now();
        update(&mut p, now, 1.05);
        assert_eq!(p.held_time(), Some(5_000.0));
        now += RATE_DEBOUNCE;
        update(&mut p, now, 1.05);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !p.is_idle() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
            update(&mut p, now, 1.05);
        }
        assert!(p.is_idle());
        let game = p.game_for(&library, 0).expect("preview at the new rate");
        assert_eq!(game.rate(), 1.05);
        assert_eq!(game.time(), 5_000.0);
        assert!(engine.paused_for_tests());
    }

    fn write_music_secs(path: &Path, sample_rate: u32, secs: u32) {
        let data_len = sample_rate * 2 * secs;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        wav.extend_from_slice(b"\x02\0\x10\0data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        wav.resize(wav.len() + data_len as usize, 0);
        std::fs::write(path, wav).unwrap();
    }

    #[test]
    fn returning_to_1x_while_playing_quick_part_decodes_full_track_and_swaps_in() {
        let songs = harness::Songs::new("preview-return-1x-part", &[maps::basics()]);
        let library = songs.entries();
        let sample_rate = 8_000;
        write_music(&library[0], sample_rate);
        let engine = Engine::silent_for_tests(sample_rate);
        let mut p = Preview::default();
        let mut now = Instant::now();

        // Hold the full decode so the quick snippet (!full) starts playing first.
        let decode_turn = audio::prepare_alone().unwrap();
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.0, false),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !p.audio.as_ref().is_some_and(|s| !s.full) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
            p.update(
                now,
                &library,
                Some(0),
                Some(&engine),
                true,
                true,
                0.0,
                (1.0, false),
            );
        }
        assert!(p.audio.as_ref().is_some_and(|s| !s.full && s.rate == 1.0));
        assert!(p.audio_active);

        // Move to 1.15x past debounce (cancels the 1.0x full decode), then return to 1.0x.
        now += Duration::from_millis(20);
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.15, false),
        );
        now += RATE_DEBOUNCE;
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.15, false),
        );
        assert_eq!(p.requested_rate, (1.15, false));

        now += Duration::from_millis(20);
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.0, false),
        );
        now += RATE_DEBOUNCE;
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.0, false),
        );
        assert_eq!(p.requested_rate, (1.0, false));
        drop(decode_turn);

        let deadline = Instant::now() + Duration::from_secs(5);
        while !p.is_idle() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
            p.update(
                now,
                &library,
                Some(0),
                Some(&engine),
                true,
                true,
                0.0,
                (1.0, false),
            );
        }
        assert!(p.is_idle());
        let song = p.audio.as_ref().expect("full 1.0x song loaded");
        assert!(song.full, "quick part upgraded to full track");
        assert_eq!((song.rate, song.keep_pitch), (1.0, false));
        assert!(p.audio_active);
    }

    #[test]
    fn toggling_keep_pitch_redecodes_audio_without_recomputing_strain_curve() {
        let songs = harness::Songs::new("preview-keep-pitch", &[maps::basics()]);
        let library = songs.entries();
        let sample_rate = 8_000;
        write_music(&library[0], sample_rate);
        let engine = Engine::silent_for_tests(sample_rate);
        let mut p = Preview::default();
        let mut now = Instant::now();

        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.15, false),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !p.is_idle() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
            p.update(
                now,
                &library,
                Some(0),
                Some(&engine),
                true,
                true,
                0.0,
                (1.15, false),
            );
        }
        assert!(p.is_idle());
        let before_job = p.music_job.clone().unwrap();

        now += Duration::from_millis(20);
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.15, true),
        );
        now += RATE_DEBOUNCE;
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.15, true),
        );
        assert!(
            p.curve_rx.is_idle(),
            "toggling rate_keep_pitch must not recompute strain_curve"
        );
        assert!(!Arc::ptr_eq(p.music_job.as_ref().unwrap(), &before_job));

        let deadline = Instant::now() + Duration::from_secs(5);
        while !p.is_idle() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
            p.update(
                now,
                &library,
                Some(0),
                Some(&engine),
                true,
                true,
                0.0,
                (1.15, true),
            );
        }
        assert!(p.is_idle());
        let song = p.audio.as_ref().unwrap();
        assert_eq!((song.rate, song.keep_pitch), (1.15, true));
    }

    #[test]
    fn switching_map_during_rate_debounce_loads_new_map_at_latest_rate() {
        let songs =
            harness::Songs::new("preview-switch-debounce", &[maps::basics(), maps::basics()]);
        let library = songs.entries();
        let sample_rate = 8_000;
        write_music(&library[0], sample_rate);
        write_music(&library[1], sample_rate);
        let engine = Engine::silent_for_tests(sample_rate);
        let mut p = Preview::default();
        let mut now = Instant::now();

        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.0, false),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !p.is_idle() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
            p.update(
                now,
                &library,
                Some(0),
                Some(&engine),
                true,
                true,
                0.0,
                (1.0, false),
            );
        }
        assert!(p.is_idle());

        // Start a rate change (debounce pending) and immediately switch to song 1.
        now += Duration::from_millis(20);
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.25, false),
        );
        now += Duration::from_millis(30);
        p.update(
            now,
            &library,
            Some(1),
            Some(&engine),
            true,
            true,
            0.0,
            (1.25, false),
        );
        now += DEBOUNCE;
        p.update(
            now,
            &library,
            Some(1),
            Some(&engine),
            true,
            true,
            0.0,
            (1.25, false),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !p.is_idle() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
            p.update(
                now,
                &library,
                Some(1),
                Some(&engine),
                true,
                true,
                0.0,
                (1.25, false),
            );
        }
        assert!(p.is_idle());
        assert_eq!(p.requested, Some(1));
        assert_eq!(p.requested_rate, (1.25, false));
        let song = p.audio.as_ref().unwrap();
        assert_eq!(song.path, audio_path(&library[1]));
        assert_eq!(song.rate, 1.25);
    }

    #[test]
    fn download_clip_rate_change_restarts_from_clip_start_when_out_of_range() {
        let songs = harness::Songs::new("preview-download-clip", &[maps::basics()]);
        let mut library = songs.entries();
        let clip_name = format!("{}999.wav", crate::download::CLIP_PREFIX);
        library[0].meta.audio_file = clip_name;
        library[0].meta.preview_time = 5_000.0;
        let sample_rate = 8_000;
        write_music_secs(&audio_path(&library[0]), sample_rate, 2);
        let engine = Engine::silent_for_tests(sample_rate);
        let mut p = Preview::default();
        let mut now = Instant::now();

        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.0, false),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !p.is_idle() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
            p.update(
                now,
                &library,
                Some(0),
                Some(&engine),
                true,
                true,
                0.0,
                (1.0, false),
            );
        }
        assert!(p.is_idle());
        assert!(p.audio.as_ref().is_some_and(|s| !s.full && s.rate == 1.0));

        // Position outside the 2 s clip range at 1.20x: clip must not be dropped, restarts at song.start.
        engine.stamp_for_tests(now, 15_000.0);
        now += Duration::from_millis(20);
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.20, false),
        );
        now += RATE_DEBOUNCE;
        engine.stamp_for_tests(now, 15_000.0);
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.20, false),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !p.is_idle() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
            p.update(
                now,
                &library,
                Some(0),
                Some(&engine),
                true,
                true,
                0.0,
                (1.20, false),
            );
        }
        assert!(p.is_idle());
        let song = p.audio.as_ref().unwrap();
        assert_eq!(song.rate, 1.20);
        assert!((engine.start_ms_for_tests() - 5_000.0 / 1.20).abs() < 1.0);
    }

    #[test]
    fn leaving_menu_before_rate_debounce_defers_decode_until_return() {
        let songs = harness::Songs::new("preview-leave-menu", &[maps::basics()]);
        let library = songs.entries();
        let sample_rate = 8_000;
        write_music(&library[0], sample_rate);
        let engine = Engine::silent_for_tests(sample_rate);
        let mut p = Preview::default();
        let mut now = Instant::now();

        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.0, false),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !p.is_idle() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
            p.update(
                now,
                &library,
                Some(0),
                Some(&engine),
                true,
                true,
                0.0,
                (1.0, false),
            );
        }
        assert!(p.is_idle());
        let original_job = p.music_job.clone().unwrap();

        // Change rate in menu, then enter Play (in_menu = false) before RATE_DEBOUNCE elapses.
        now += Duration::from_millis(20);
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.20, false),
        );
        now += RATE_DEBOUNCE + Duration::from_millis(50);
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            false,
            false,
            0.0,
            (1.20, false),
        );
        assert!(
            p.is_idle(),
            "no background decode starts while outside menu"
        );
        assert!(Arc::ptr_eq(p.music_job.as_ref().unwrap(), &original_job));
        assert_eq!(p.requested_rate, (1.0, false));

        // Returning to menu triggers the deferred rate decode immediately.
        p.update(
            now,
            &library,
            Some(0),
            Some(&engine),
            true,
            true,
            0.0,
            (1.20, false),
        );
        assert_eq!(p.requested_rate, (1.20, false));
        let deadline = Instant::now() + Duration::from_secs(5);
        while !p.is_idle() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
            p.update(
                now,
                &library,
                Some(0),
                Some(&engine),
                true,
                true,
                0.0,
                (1.20, false),
            );
        }
        assert!(p.is_idle());
        assert_eq!(p.audio.as_ref().unwrap().rate, 1.20);
    }
}

mod end_marker_tests {
    use super::*;

    #[test]
    fn end_marker_sets_clamps_clears_and_resets_on_map_change() {
        let map = beatmap::calibration_map(500.0, 4, 16);
        let mut meta2 = map.meta.clone();
        meta2.version = "Other".into();
        let library = [
            Entry::new(PathBuf::from("/nonexistent/a.osu"), map.meta.clone()),
            Entry::new(PathBuf::from("/nonexistent/b.osu"), meta2),
        ];
        let mut p = Preview {
            seen: Some(0),
            requested: Some(0),
            ready_for: Some(0),
            game: Some(new_preview_game(&map, 1.0)),
            map: Some((0, map.clone(), Details::of(&map), difficulty::analyze(&map))),
            marker: Some((audio_path(&library[0]), 1000.0)),
            timeline: (0.0, 10_000.0),
            ..Default::default()
        };

        // Setting end > start succeeds and clamps to timeline end.
        assert_eq!(p.set_end_marker(&library[0], 5000.0), Some(5000.0));
        assert_eq!(p.end_marker(&library[0]), Some(5000.0));
        assert_eq!(p.set_end_marker(&library[0], 25_000.0), Some(10_000.0));
        assert_eq!(p.end_marker(&library[0]), Some(10_000.0));

        // Setting end <= start clears the end marker.
        assert_eq!(p.set_end_marker(&library[0], 1000.0), None);
        assert_eq!(p.end_marker(&library[0]), None);
        assert_eq!(p.set_end_marker(&library[0], 500.0), None);
        assert_eq!(p.end_marker(&library[0]), None);

        // Drawing with both markers exposes both Play and End/clear buttons in solo mode,
        // and hides the End button in lobby mode.
        assert_eq!(p.set_end_marker(&library[0], 6000.0), Some(6000.0));
        let mut c = Canvas::default();
        c.clear(853.3);
        p.draw_panel(
            &mut c,
            &library,
            500.0,
            40.0,
            340.0,
            400.0,
            1.0,
            None,
            Some(("Play from", "Shift+Enter")),
            None,
            None,
        );
        assert!(p.play_rect.is_some(), "play button drawn");
        assert!(p.end_rect.is_some(), "clear-end button drawn");
        let (ex, ey) = p.end_button_virtual().expect("end button virtual coords");
        assert!(p.end_button_at(ex, ey));

        c.clear(853.3);
        p.draw_panel(
            &mut c,
            &library,
            500.0,
            40.0,
            340.0,
            400.0,
            1.0,
            None,
            Some(("Start the match from", "Enter")),
            None,
            None,
        );
        assert!(p.play_rect.is_some(), "lobby play button drawn");
        assert!(p.end_rect.is_none(), "no end button in lobby preview");

        // Clearing works explicitly, and end-only (no start marker) works for t > 0.
        p.clear_end_marker();
        assert_eq!(p.end_marker(&library[0]), None);
        p.marker = None;
        assert_eq!(p.set_end_marker(&library[0], 0.0), None);
        assert_eq!(p.set_end_marker(&library[0], 4000.0), Some(4000.0));
        assert_eq!(p.end_marker(&library[0]), Some(4000.0));

        // Switching maps clears both start and end markers, and going back stays cleared.
        p.marker = Some((audio_path(&library[0]), 1000.0));
        let now = Instant::now();
        p.update(now, &library, Some(1), None, true, true, 0.0, (1.0, false));
        assert_eq!(p.marker(&library[0]), None);
        assert_eq!(p.end_marker(&library[0]), None);
        p.update(now, &library, Some(0), None, true, true, 0.0, (1.0, false));
        assert_eq!(p.marker(&library[0]), None);
        assert_eq!(p.end_marker(&library[0]), None);
    }
}
