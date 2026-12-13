use super::screen::{Frame, Key, Screen};
use crate::*;

pub(crate) struct Preview {
    back: Scene,
}

impl Preview {
    fn close(&mut self, state: &mut State) {
        state.scene = std::mem::replace(&mut self.back, SongSelect::scene());
    }
}

impl State {
    pub(crate) fn open_preview(&mut self) {
        if self.preview_target().is_none() {
            return;
        }
        let back = std::mem::replace(&mut self.scene, SongSelect::scene());
        self.scene = Scene::new(Preview { back });
    }

    pub(crate) fn open_preview_over(&mut self, back: Scene) {
        if self.preview_target().is_none() {
            return;
        }
        self.scene = Scene::new(Preview { back });
    }

    #[cfg(test)]
    pub(crate) fn close_preview(&mut self) {
        let back = self
            .scene
            .screen_mut::<Preview>()
            .map(|p| std::mem::replace(&mut p.back, SongSelect::scene()));
        self.scene = back.unwrap_or_else(SongSelect::scene);
    }

    pub(crate) fn set_match_start(&mut self) {
        let Some(s) = &mut self.mp else { return };
        if !s.is_host() || s.in_match {
            return;
        }
        let (Some(i), Some(mut m)) = (s.playing_entry(), s.map.clone()) else {
            return;
        };
        m.from = self.preview.marker(&self.library[i]);
        let text = match m.from {
            Some(t) => format!("the match starts at {}", fmt_time(t)),
            None => "the match starts at the beginning".to_string(),
        };
        s.client.send(net::ClientMsg::SelectMap(m));
        self.toast(text);
    }

    pub(crate) fn preview_button(&mut self, over_lobby: bool) {
        if over_lobby {
            self.set_match_start();
        } else if self.picking_lobby_map {
            if let Some(i) = self.select.selected() {
                self.pick_lobby_map(i);
            }
        } else {
            self.play_from_marker();
        }
    }

    pub(crate) fn play_from_marker(&mut self) {
        let Some(i) = self.select.selected().filter(|&i| i < self.library.len()) else {
            return;
        };
        let e = &self.library[i];
        let from = self.preview.marker(e);
        let to = self.preview.end_marker(e);
        if from.is_some() || to.is_some() {
            self.start_loading_slice(i, from, to);
        }
    }
}

impl Screen for Preview {
    #[cfg(test)]
    fn name(&self) -> &'static str {
        "Preview"
    }

    fn activity(&self) -> &'static str {
        "map preview"
    }

    fn presence(&self, _state: &State) -> Option<(String, String)> {
        None
    }

    fn top_bar(&self) -> bool {
        true
    }

    fn dims_background(&self) -> bool {
        true
    }

    fn closes_main_menu(&self) -> bool {
        true
    }

    fn drags(&self) -> bool {
        true
    }

    fn area_editable(&self) -> bool {
        true
    }

    fn covers_social_tab(&self) -> bool {
        true
    }

    fn over_lobby(&self) -> bool {
        self.back.room_lobby()
    }

    fn song_select(&self) -> bool {
        true
    }

    fn map_from_song_select(&self) -> bool {
        true
    }

    fn allows_settings(&self) -> bool {
        true
    }

    fn key(&mut self, state: &mut State, key: Key) {
        let Key {
            code,
            repeat,
            window,
            ..
        } = key;
        if matches!(code, KeyCode::ArrowLeft | KeyCode::ArrowRight) {
            let step = if code == KeyCode::ArrowRight {
                5000.0
            } else {
                -5000.0
            };
            state.preview.seek_by(step, state.audio.as_ref());
            return;
        }
        if repeat || state.handle_global_key(code, window) {
            return;
        }
        match code {
            KeyCode::Space => state.toggle_preview_held(),
            KeyCode::BracketLeft | KeyCode::BracketRight => {
                state.step_rate(code == KeyCode::BracketRight);
            }
            KeyCode::Escape | KeyCode::Backspace => self.close(state),
            KeyCode::Enter | KeyCode::NumpadEnter if state.modifiers_ctrl => self.close(state),
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let marked = state
                    .preview_target()
                    .and_then(|i| state.library.get(i))
                    .is_some_and(|e| {
                        state.preview.marker(e).is_some() || state.preview.end_marker(e).is_some()
                    });
                let lobby = self.over_lobby();
                if marked || lobby || state.picking_lobby_map {
                    state.preview_button(lobby);
                } else if let Some(i) = state.select.selected() {
                    state.start_loading(i);
                }
            }
            _ => {}
        }
    }

    fn draw(&mut self, state: &mut State, canvas: &mut Canvas, frame: &Frame) -> Option<Scene> {
        let lobby = self.over_lobby();
        match frame.preview_target {
            Some(i) => {
                let scroll = state.cfg.scroll_speed;
                let area_backdrop = state.area_backdrop(state.bg_brightness > 0.0);
                let kiai = state.cfg.kiai_effects;
                if let Some(game) = state.preview.game_for(&state.library, i) {
                    game.view.kiai_effects = kiai;
                    draw_game_area(
                        canvas,
                        &state.cfg,
                        &mut state.frame_clip,
                        &state.grip,
                        &state.hover,
                        area_backdrop,
                        |c| game.draw_playfield(c, scroll),
                    );
                }
                let e = &state.library[i];
                let stars = state.stars.get(i, state.play_speed().0);
                draw_preview_chrome(canvas, &state.cfg, e, stars, lobby, frame.size_label);
                let (x, y, w) = (24.0, 394.0, canvas.width - 48.0);
                canvas.round_rect(
                    [x, y],
                    [w, 78.0],
                    8.0,
                    rgba(0x15151d, 0.9),
                    rgba(0x2a2a38, 1.0),
                    1.0,
                );
                let button = match (lobby, frame.lobby_host) {
                    (false, _) => Some(("Play from", "Enter")),
                    (true, true) => Some(("Start the match from", "Enter")),
                    (true, false) => None,
                };
                state.preview.hide_end = lobby || state.picking_lobby_map;
                state.preview.draw_timeline(
                    canvas,
                    e,
                    [x + 12.0, y + 10.0, w - 24.0, 34.0],
                    button,
                );
                state.preview.hide_end = false;
                let [bx, by, bw, bh] = if mobile::active() {
                    [x + w - 130.0, y - 50.0, 130.0, 44.0]
                } else {
                    [x + 12.0, y + 54.0, pause_width(), 16.0]
                };
                canvas.button(
                    bx,
                    by,
                    bw,
                    bh,
                    pause_label(state.preview.held),
                    mobile::pick(7.0, 12.0),
                    hit::Hit::Key(KeyCode::Space),
                    false,
                );
                if !mobile::active() && state.cfg.mods.rate_override().is_none() {
                    crate::screens::select::song_select::rate_stepper(
                        canvas,
                        bx + bw + 8.0,
                        by,
                        bh,
                        state.cfg.rate,
                        7.0,
                    );
                }
            }
            None => {
                return Some(std::mem::replace(&mut self.back, SongSelect::scene()));
            }
        }
        None
    }
}
