use super::*;

impl State {
    pub(crate) fn play_input_blocked(&self) -> bool {
        self.any_layer_blocks_keys()
            || !self.ime_preedit.is_empty()
            || self.idle.amount() > 0.0
            || self.mp.as_ref().is_some_and(|s| s.chat_input.is_some())
            || self.input_focus.is_some()
            || self.settings_ui.dropdown.is_some()
            || self.settings_ui.binding.is_some()
            || self.settings_ui.editing.is_some()
            || self.settings_ui.choices.is_some()
            || self.board_scope_open
            || self.player.as_ref().is_some_and(|p| p.list_open)
    }

    pub(super) fn button_key(&mut self, code: KeyCode, window: Option<&Window>) {
        self.clicked_key = true;
        self.key_inner(code, false, None, Instant::now(), window);
        self.clicked_key = false;
    }

    #[cfg(test)]
    pub(crate) fn key_released(&mut self, code: KeyCode) {
        self.key_released_at(code, Instant::now());
    }

    pub(crate) fn key_released_at(&mut self, code: KeyCode, now: Instant) {
        if self.scene.is_play()
            && let Some(k) = self.drum_slot(code)
            && let Some(game) = self.play.as_deref_mut()
        {
            game.release(k, now, self.play_offset);
        }
        if self.pending_restart.as_ref().is_some_and(|r| {
            r.held
                .is_some_and(|c| c.key == code || c.uses_modifier(code))
        }) {
            self.cancel_restart_at(now);
        }
        if self.retry_hold.is_some_and(|(key, _)| {
            key == code
                || self
                    .cfg
                    .hotkeys
                    .get(keys::Hotkey::QuickRetry)
                    .is_some_and(|chord| chord.uses_modifier(code))
        }) {
            self.retry_hold = None;
        }
    }

    pub(super) fn handle_global_key(&mut self, key: KeyCode, window: Option<&Window>) -> bool {
        let step = if self.modifiers_shift { 5.0 } else { 1.0 };
        match key {
            KeyCode::Minus | KeyCode::Equal | KeyCode::NumpadSubtract | KeyCode::NumpadAdd
                if self.player.as_ref().is_some_and(|p| p.searching)
                    || (self.scene.is_select()
                        && self.select.searching
                        && !self.modifiers_ctrl)
                    || self.settings_search_takes_text() =>
            {
                return false;
            }
            KeyCode::Minus | KeyCode::NumpadSubtract | KeyCode::Equal | KeyCode::NumpadAdd
                if self.modifiers_ctrl =>
            {
                let d = if matches!(key, KeyCode::Minus | KeyCode::NumpadSubtract) {
                    -step
                } else {
                    step
                };
                self.cfg.visual_offset_ms += d;
                self.cfg.save();
                self.toast(tr!("visual offset {:+.0} ms (notes drawn earlier)", "表示オフセット {:+.0} ms (ノーツを早めに描画)", "смещение картинки {:+.0} мс (ноты раньше)"; [self.cfg.visual_offset_ms] []));
                return true;
            }
            KeyCode::Minus | KeyCode::NumpadSubtract | KeyCode::Equal | KeyCode::NumpadAdd => {
                let d = if matches!(key, KeyCode::Minus | KeyCode::NumpadSubtract) {
                    -step
                } else {
                    step
                };
                match self.song_entry() {
                    Some(entry) => {
                        let ms = self.map_offset(Some(entry)) + d;
                        self.set_map_offset(entry, ms);
                        let text = tr!("this map: offset {ms:+.0} ms (total {:+.0})", "この譜面: オフセット {ms:+.0} ms (合計 {:+.0})", "эта карта: смещение {ms:+.0} мс (всего {:+.0})"; [self.cfg.shown_of_play(self.play_offset)] [ms]);
                        self.toast(text);
                    }
                    None => {
                        self.cfg.set_shown_offset(self.cfg.shown_offset() + d);
                        self.cfg.save();
                        self.refresh_play_offset();
                        self.toast(tr!("offset {:+.0} ms (all maps)", "オフセット {:+.0} ms (全譜面)", "смещение {:+.0} мс (все карты)"; [self.cfg.shown_offset()] []));
                    }
                }
                return true;
            }
            KeyCode::F3 | KeyCode::F4 if self.mid_song() => {
                self.toast(scroll_in_select().into());
                return true;
            }
            KeyCode::F3 => {
                self.cfg.scroll_speed = config::step_scroll_speed(self.cfg.scroll_speed, -1.0)
            }
            KeyCode::F4 => {
                self.cfg.scroll_speed = config::step_scroll_speed(self.cfg.scroll_speed, 1.0)
            }
            KeyCode::F7 => {
                self.cfg.present = self.step_present(1);
                self.cfg.save();
                let note = if self.cfg.menu_vsync && !self.player_plays() {
                    tr!(
                        " (menus stay on vsync)",
                        " (メニューは垂直同期のまま)",
                        " (меню остаются с vsync)"
                    )
                } else {
                    ""
                };
                let text = tr!("gameplay present mode: {}{note}", "プレイ中の表示モード: {}{note}", "режим вывода в игре: {}{note}"; [self.cfg.present.name()] [note]);
                self.toast(text);
                return true;
            }
            KeyCode::F8 => {
                let i = FPS_CAPS
                    .iter()
                    .position(|&c| c == self.cfg.fps_cap)
                    .unwrap_or(0);
                self.cfg.fps_cap = FPS_CAPS[(i + 1) % FPS_CAPS.len()];
                let mut text = if self.cfg.fps_cap == 0 {
                    tr!(
                        "fps cap: unlimited",
                        "FPSの上限: 無制限",
                        "ограничение FPS: нет"
                    )
                    .to_string()
                } else {
                    tr!("fps cap: {}", "FPSの上限: {}", "ограничение FPS: {}"; [self.cfg.fps_cap] [])
                };
                if self.present == PresentChoice::Fifo {
                    text.push_str(tr!(
                        " (mailbox/immediate only)",
                        " (mailbox/immediateのみ)",
                        " (только mailbox/immediate)"
                    ));
                }
                self.toast(text);
                self.cfg.save();
                return true;
            }
            KeyCode::F10 => {
                self.cfg.show_fps = self.cfg.show_fps.step(1);
                self.cfg.save();
                return true;
            }
            KeyCode::F11 => {
                self.toggle_fullscreen(window);
                return true;
            }
            KeyCode::F12 => {
                self.screenshot_due = true;
                return true;
            }
            KeyCode::KeyQ if self.modifiers_ctrl => {
                self.ask_quit();
                return true;
            }
            KeyCode::KeyU if self.modifiers_ctrl && !self.modifiers_shift && !self.in_song() => {
                self.update_now();
                return true;
            }
            _ => return false,
        }
        self.toast(tr!("scroll speed {:.2}x", "スクロール速度 {:.2}x", "скорость прокрутки {:.2}x"; [self.cfg.scroll_speed] []));
        self.cfg.save();
        true
    }

    fn replay_seek_to_pointer(&mut self, grabbed: bool) -> bool {
        let Some([x, y, w, h]) = self.replay_bar else {
            return false;
        };
        let (vx, vy) = self.mouse_virtual();
        if !grabbed && !(vx >= x - 6.0 && vx <= x + w + 6.0 && vy >= y && vy <= y + h) {
            return false;
        }
        let (true, Some(game)) = (self.scene.is_play(), self.play.as_deref()) else {
            return false;
        };
        let (start, end) = game.span();
        let t = start + ((vx - x) / w.max(1.0)).clamp(0.0, 1.0) as f64 * (end - start);
        self.seek_play(t);
        true
    }

    pub(super) fn cursor_hidden(&self, now: Instant) -> bool {
        let playing = if self.scene.holds_game() {
            self.game().is_some_and(|game| game.paused().is_none())
        } else if self.scene.watching() {
            !self.social.open
        } else {
            false
        };
        if self.idle.amount() >= 1.0 {
            return true;
        }
        playing
            && self.grip.is_none()
            && self.replay_scrub.is_none()
            && self.settings_ui.dropdown.is_none()
            && now.saturating_duration_since(self.mouse_moved_at) >= Duration::from_secs(1)
    }

    pub(super) fn mouse_virtual(&self) -> (f32, f32) {
        let k = render::VIRTUAL_HEIGHT / self.window_h.max(1.0);
        (self.mouse.0 as f32 * k, self.mouse.1 as f32 * k)
    }

    pub(super) fn mouse_select(&self) -> (f32, f32) {
        let (x, y) = self.mouse_virtual();
        let k = self.select_scale.max(1e-3);
        (x / k - self.select_left, y / k)
    }

    pub(super) fn turn_volume(&mut self, notches: i32) {
        let changed = self.volume.turn(&mut self.cfg, notches, Instant::now());
        if changed {
            self.apply_volume();
            self.volume_save_at = Some(Instant::now() + Duration::from_millis(250));
        }
        if changed && self.volume.selected == volume::HITSOUNDS && !self.in_song() {
            self.sfx(audio::Sfx::Kat);
        }
    }

    pub(super) fn wheel(&mut self, notches: i32) {
        if self.idle.input(Instant::now()) {
            return;
        }
        if notches == 0 {
            return;
        }
        if self.layers_wheel(notches) {
            return;
        }
        if self.scene.screen_is::<MapEditor>() && !self.social.open {
            let keys = self.editor_keys();
            let mine = !self.volume.hovering(Instant::now())
                && match self.scene.screen_mut::<MapEditor>() {
                    Some(MapEditor { view, .. }) => view.wheel(notches, keys),
                    None => true,
                };
            if !mine {
                self.turn_volume(notches);
            }
            return;
        }
        if self.scene.screen_mut::<EditorHome>().is_some() && !self.social.open {
            let x = self.mouse_virtual().0;
            let keys = self.editor_keys();
            if let Some(h) = self.scene.screen_mut::<EditorHome>() {
                h.home.wheel(notches, x, keys.ctrl || keys.alt);
            }
            return;
        }
        if let Some(dd) = &mut self.settings_ui.dropdown {
            dd.wheel(notches);
            return;
        }
        if self.scene.screen_is::<Lobby>()
            && self
                .mp
                .as_ref()
                .is_some_and(|s| s.difficulty_menu.is_some())
        {
            self.scroll_lobby_difficulty_menu(-notches * 2);
            return;
        }
        if self.scene.is_select() && self.select.clears_open {
            return;
        }
        if self.scene.is_select() && self.select.lens_ui.is_some() {
            let (vx, vy) = self.mouse_virtual();
            if matches!(self.hit_at(vx, vy), Some(hit::Hit::Lens(_))) {
                return;
            }
        }
        if self.scene.screen_is::<Preview>()
            || self.scene.screen_is::<screens::journey::JourneyScreen>()
        {
            let (vx, vy) = self.mouse_virtual();
            if self.preview_on_top(vx, vy) && self.preview.time_at(vx, vy).is_some() {
                self.preview
                    .seek_by(notches as f64 * 5000.0, self.audio.as_ref());
                return;
            }
        }
        let (vx, vy) = self.mouse_virtual();
        if let Some(h) = self.scene.screen_mut::<HudEdit>()
            && h.ed.wheel(vx, vy, notches, &mut self.cfg)
        {
            return;
        }
        if self.area_editable()
            && (self.cfg.wheel_resizes_playfield || self.scene.wheel_scales_area())
        {
            self.cfg.playfield_area = self.cfg.playfield_area.scaled(1.05f32.powi(notches));
            self.cfg.save();
            let text = tr!("playfield: {}", "プレイフィールド: {}", "поле: {}"; [self.cfg.playfield_area.describe()] []);
            self.toast(text);
            return;
        }
        if let Some(dd) = &mut self.settings_ui.dropdown {
            dd.wheel(notches);
            return;
        }
        let (vx, vy) = self.mouse_virtual();
        if self.scene.screen_is::<ResultsScreen>() {
            return;
        }
        if self.on_menu() {
            if let Some(p) = self.player.as_mut().filter(|p| p.over_list(vx)) {
                p.wheel(notches);
            } else if self.player.is_some() {
                self.music_seek_by(notches as f64 * MUSIC_SEEK_MS);
            } else if !self.main_menu.as_ref().is_some_and(menu::Menu::is_leaving) {
                self.menu_step(-notches.signum());
            }
            return;
        }
        if self.scene.is_select()
            && let Some(hit::Hit::PpSimField(field) | hit::Hit::PpSimStep(field, _)) =
                self.hit_at(vx, vy)
        {
            if let Some(sim) = &mut self.preview.sim {
                for _ in 0..notches.unsigned_abs() {
                    sim.step(field, notches.signum());
                }
            }
            return;
        }
        let on_board = self
            .board_rect
            .is_some_and(|[bx, by, bw, bh]| vx >= bx && vx <= bx + bw && vy >= by && vy <= by + bh);
        if self.scene.is_select() && on_board && self.select.picker.is_none() {
            self.board_scroll = (self.board_scroll as i64 - notches as i64)
                .clamp(0, self.board_max as i64) as usize;
            return;
        }
        if self.scene.select_screen() {
            if self.preview_on_top(vx, vy) && self.preview.time_at(vx, vy).is_some() {
                self.preview
                    .seek_by(notches as f64 * 5000.0, self.audio.as_ref());
            } else if self.select.picker.is_some() {
                let n = self.select.picker_len() as i32;
                self.select.picker = self
                    .select
                    .picker
                    .map(|c| (c as i32 - notches).clamp(0, n - 1) as usize);
            } else {
                self.select.scroll_by(-notches, &self.library);
            }
        } else if self.scene.previews_remote() {
            if self.preview_on_top(vx, vy) && self.preview.time_at(vx, vy).is_some() {
                self.preview
                    .seek_by(notches as f64 * 5000.0, self.audio.as_ref());
            } else {
                self.browse.scroll_by(notches);
            }
        } else if self.scene.settings() {
            if let Some(dd) = &mut self.settings_ui.dropdown {
                dd.wheel(notches);
            } else if let Some(p) = &mut self.settings_ui.choices {
                p.move_cursor(-notches);
            } else {
                self.settings_ui.scroll_by(-notches);
            }
        }
    }

    pub(super) fn touch_drums(&self) -> bool {
        if self.scene.song_play().is_some() {
            self.game()
                .is_some_and(|game| game.paused().is_none() && !self.watching_play(game))
        } else if self.scene.holds_game() {
            self.game().is_some_and(|game| game.paused().is_none())
        } else {
            false
        }
    }

    pub(super) fn touch(
        &mut self,
        id: u64,
        phase: TouchPhase,
        x: f64,
        y: f64,
        at: Instant,
        window: Option<&Window>,
    ) {
        self.idle.input(at);
        self.touch_used = true;
        if self.mobile_touch(id, phase, x, y, at, window) {
            return;
        }
        if phase == TouchPhase::Started
            && self.touch_drums()
            && mobile::on_pause_button(self.mouse_at(x, y), self.window_width())
        {
            let code = if self.calibration_run().is_some() {
                KeyCode::Enter
            } else {
                KeyCode::Escape
            };
            self.key(code, false, None, at, window);
            return;
        }
        if phase == TouchPhase::Started && self.touch_drums() {
            let (vx, vy) = self.mouse_at(x, y);
            if let Some(hit) = self.hit_at(vx, vy)
                && (hit == hit::Hit::SkipIntro
                    || (self.calibration_run() == Some(false) && matches!(hit, hit::Hit::Key(_))))
            {
                self.click(hit, window);
                return;
            }
            let col = (x / self.window_w.max(1.0) as f64 * 4.0)
                .floor()
                .clamp(0.0, 3.0) as usize;
            self.touch_flash[col] = Some(at);
            let code = self.cfg.keys[self.cfg.touch_layout.keys()[col]];
            self.touch_drum_key = true;
            self.key(code, false, None, at, window);
            self.touch_drum_key = false;
            return;
        }
        match phase {
            TouchPhase::Started if self.touch_mouse.is_none() => {
                self.touch_mouse = Some(id);
                self.mouse_moved(x, y);
                #[cfg(target_os = "android")]
                self.keyboard_tap();
                self.mouse_button(true, window);
            }
            TouchPhase::Moved if self.touch_mouse == Some(id) => {
                self.mouse_moved(x, y);
            }
            TouchPhase::Ended | TouchPhase::Cancelled if self.touch_mouse == Some(id) => {
                self.mouse_moved(x, y);
                self.mouse_button(false, window);
                self.touch_mouse = None;
            }
            _ => {}
        }
    }

    pub(super) fn mouse_at(&self, x: f64, y: f64) -> (f32, f32) {
        let k = render::VIRTUAL_HEIGHT / self.window_h.max(1.0);
        (x as f32 * k, y as f32 * k)
    }

    pub(super) fn mouse_moved(&mut self, x: f64, y: f64) -> CursorIcon {
        let now = Instant::now();
        let mut moved = (x, y) != self.mouse;
        if moved && self.cursor_hidden(now) && self.idle.amount() < 1.0 {
            let (fx, fy) = self.mouse_moved_from;
            moved = (x - fx).hypot(y - fy) >= pointer_wake_px(self.window_px().1);
        }
        if moved {
            self.mouse_moved_at = now;
            self.mouse_moved_from = (x, y);
            self.idle.input(now);
        }
        self.mouse = (x, y);
        if self.text_input_drag() {
            return CursorIcon::Text;
        }
        let (vx, vy) = self.mouse_virtual();
        if self.hit_at(vx, vy).is_none()
            && self
                .input_regions
                .iter()
                .any(|r| Some(r.field) == self.input_focus && r.contains(vx, vy))
        {
            self.hover = None;
            return CursorIcon::Text;
        }
        let width = render::VIRTUAL_HEIGHT * self.window_w / self.window_h.max(1.0);
        self.volume.point(vx, vy, width, Instant::now());
        if moved
            && self.on_menu()
            && self.player.is_none()
            && let Some(hit::Hit::MenuItem(i)) = self.hit_at(vx, vy)
            && let Some(m) = self
                .main_menu
                .as_mut()
                .filter(|m| !m.is_leaving() && !m.is_selected(i))
        {
            m.pick(i);
        }
        if let Some(last) = self.replay_scrub {
            if last.elapsed() >= Duration::from_millis(33) && self.replay_seek_to_pointer(true) {
                self.replay_scrub = Some(Instant::now());
            }
            return CursorIcon::Pointer;
        }
        if let Some([bx, by, bw, bh]) = self.replay_bar {
            let (vx, vy) = self.mouse_virtual();
            if vx >= bx - 6.0 && vx <= bx + bw + 6.0 && vy >= by && vy <= by + bh {
                self.hover = None;
                return CursorIcon::Pointer;
            }
        }
        if let Some((px, py, _)) = self.right_press {
            let (vx, vy) = self.mouse_virtual();
            if !self.right_scroll && ((vx - px).abs() > DRAG_START || (vy - py).abs() > DRAG_START)
            {
                self.right_scroll = true;
            }
        }
        let (_, drag_y) = self.mouse_select();
        if let Some(d) = &mut self.list_drag {
            let dy = drag_y - d.from_y;
            d.moved |= dy.abs() > DRAG_START;
            if d.moved && self.scene.is_select() {
                self.select.drag_to(dy, Instant::now());
                return CursorIcon::NsResize;
            }
        }
        if let Some(i) = self.settings_level {
            self.set_level(i);
            return CursorIcon::EwResize;
        }
        if self.scrollbar_drag {
            if self.scene.is_select() {
                let (_, vy) = self.mouse_select();
                self.select.scroll_to(vy, &self.library);
                return CursorIcon::NsResize;
            }
            self.scrollbar_drag = false;
        }
        if self.right_scroll {
            if self.scene.is_select() {
                let (_, vy) = self.mouse_select();
                self.select.scroll_to(vy, &self.library);
                return CursorIcon::NsResize;
            }
            self.right_scroll = false;
        }
        if let Some((_, from, start)) = self.split_drag {
            if !self.scene.is_select() {
                self.split_drag = None;
            } else {
                let (vx, _) = self.mouse_virtual();
                let width = render::VIRTUAL_HEIGHT * self.window_w / self.window_h.max(1.0);
                if (vx - from).abs() > 3.0 {
                    self.split_click = None;
                }
                let own = width / self.select_scale.max(1e-3) - 2.0 * self.select_left;
                if let Some((min, max)) = self.select.share_range_here(own) {
                    let moved = (vx - from) / self.select_scale.max(1e-3) / own.max(1.0);
                    self.cfg.song_list_share = (start + moved).clamp(min, max);
                }
                return CursorIcon::EwResize;
            }
        }
        let (sw, sh) = (self.window_w.max(1.0) as f64, self.window_h.max(1.0) as f64);
        let (vx, vy) = self.mouse_virtual();
        if self.scene.screen_is::<MapEditor>() && !self.social.open {
            let keys = self.editor_keys();
            if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
                view.mouse_move(vx, vy, keys);
                return view.cursor();
            }
            return CursorIcon::Default;
        }
        if let Some(h) = self.scene.screen_mut::<EditorHome>()
            && h.home.dragging()
        {
            h.home.mouse_move(vx);
            return CursorIcon::Grabbing;
        }
        if let Some(cursor) = self
            .with_screen(|s, state| s.pointer_moved(state, x, y))
            .flatten()
        {
            return cursor;
        }
        if let Some(dd) = &mut self.settings_ui.dropdown {
            if dd.drag_bar(vy) {
                return CursorIcon::Default;
            }
            if dd.button_at(vx, vy).is_some() {
                return CursorIcon::Pointer;
            }
            if let Some(i) = dd.row_at(vx, vy).filter(|_| dd.editing.is_none()) {
                dd.cursor = i;
                return CursorIcon::Pointer;
            }
            return CursorIcon::Default;
        }
        if self.grip.is_none()
            && self
                .readout_rect
                .is_some_and(|r| vx >= r[0] && vx <= r[0] + r[2] && vy >= r[1] && vy <= r[1] + r[3])
        {
            self.hover = None;
            return CursorIcon::Pointer;
        }
        if let Some(ed) = self
            .scene
            .screen_mut::<HudEdit>()
            .map(|h| &mut h.ed)
            .filter(|ed| ed.dragging())
        {
            ed.drag_to(vx, vy, self.modifiers_shift, &mut self.cfg);
            return CursorIcon::Move;
        }
        if let Some((grip, (px, py), from)) = self.grip {
            let raw = layout::drag(from, grip, ((x - px) / sw) as f32, ((y - py) / sh) as f32);
            let (area, guides) = if self.modifiers_shift {
                (raw, Vec::new())
            } else {
                layout::snap(raw, grip, (12.0 / sw) as f32, (12.0 / sh) as f32)
            };
            self.cfg.playfield_area = area;
            self.guides = guides;
            return grip.cursor();
        }
        if self.scrubbing.is_none()
            && let Some(hit) = self
                .hit_at(vx, vy)
                .filter(|h| !matches!(h, hit::Hit::Preview))
        {
            if let (hit::Hit::PauseItem(i), true, Some(game)) =
                (hit, self.scene.is_play(), self.play.as_deref_mut())
            {
                game.set_pause_cursor(i);
            }
            self.hover = None;
            return match hit {
                hit::Hit::SplitList => CursorIcon::EwResize,
                _ if self.is_text_field(hit) => CursorIcon::Text,
                _ => CursorIcon::Pointer,
            };
        }
        if let Some(drag) = self.player.as_ref().and_then(|p| p.drag) {
            match drag {
                player::Drag::Volume => self.music_volume_to_pointer(),
                player::Drag::Timeline
                    if self
                        .music_seeked
                        .is_none_or(|t| t.elapsed() >= Duration::from_millis(33)) =>
                {
                    self.music_seeked = Some(Instant::now());
                    self.music_seek_to_pointer();
                }
                player::Drag::Timeline => {}
            }
            return CursorIcon::Pointer;
        }
        if !self.on_menu()
            && (self.in_song_select() || self.scene.screen_is::<screens::journey::JourneyScreen>())
        {
            if let Some((last, at)) = self.scrubbing {
                if last.elapsed() >= Duration::from_millis(33) {
                    let t = self.preview.time_at(vx, vy).filter(|&t| t != at);
                    if let Some(t) = t {
                        self.preview.seek(t, self.audio.as_ref());
                    }
                    self.scrubbing = Some((Instant::now(), t.unwrap_or(at)));
                }
                return CursorIcon::Pointer;
            }
            let on_box = self.scene.is_select() && self.preview.box_at(vx, vy);
            if self.preview_on_top(vx, vy)
                && (self.preview.time_at(vx, vy).is_some()
                    || self.preview.play_button_at(vx, vy)
                    || self.preview.end_button_at(vx, vy)
                    || on_box)
            {
                self.hover = None;
                return CursorIcon::Pointer;
            }
        }
        if !self.area_editable() {
            self.hover = None;
            let (vx, vy) = self.mouse_virtual();
            if let Some(dd) = &mut self.settings_ui.dropdown {
                if dd.drag_bar(vy) {
                    return CursorIcon::Default;
                }
                if let Some(i) = dd.row_at(vx, vy) {
                    dd.cursor = i;
                    return CursorIcon::Pointer;
                }
            }
            return CursorIcon::Default;
        }
        self.hover = if self.cursor_hidden(now) {
            None
        } else {
            layout::hit(self.cfg.playfield_area, x, y, sw, sh)
        };
        self.hover
            .map(|g| g.cursor())
            .unwrap_or(CursorIcon::Default)
    }

    pub(super) fn mouse_left(&mut self) {
        self.hover = None;
    }

    pub(super) fn middle_button(&mut self, pressed: bool) {
        if self.pointer_dialog_open() {
            return;
        }
        if self.scene.screen_is::<MapEditor>() && !self.social.open {
            let (vx, vy) = self.mouse_virtual();
            if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
                view.middle(pressed, vx, vy);
            }
        }
    }

    pub(super) fn right_button(&mut self, pressed: bool) {
        if self.pointer_dialog_open() {
            self.right_press = None;
            return;
        }
        if self.scene.is_select() && self.select.clears_open {
            return;
        }
        if pressed {
            if self.idle.input(Instant::now()) {
                self.idle.swallow_right = true;
                return;
            }
        } else if std::mem::take(&mut self.idle.swallow_right) {
            return;
        }
        if self.scene.screen_is::<MapEditor>() && !self.social.open {
            if pressed {
                let (vx, vy) = self.mouse_virtual();
                if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
                    view.right_click(vx, vy);
                }
            }
            return;
        }
        if self.mod_select.is_some() {
            if pressed && self.customization_tab().is_none() {
                let (vx, vy) = self.mouse_virtual();
                match self.hit_at(vx, vy) {
                    Some(hit::Hit::ModToggle(i)) => {
                        self.mod_select = Some(i);
                        self.toggle_favourite(mods::ALL[i]);
                    }
                    Some(hit::Hit::ModPreset(k))
                        if self.preset_naming.is_none() && self.preset_deleting.is_none() =>
                    {
                        self.preset_deleting = Some(k);
                    }
                    _ => {}
                }
            }
            return;
        }
        if self.on_menu() {
            return;
        }
        if pressed
            && self.mp.as_ref().is_some_and(|s| s.mapguessr)
            && self.scene.screen_is::<Lobby>()
            && !self.social.open
            && let (vx, vy) = self.mouse_virtual()
            && self.hit_at(vx, vy) == Some(hit::Hit::Key(KeyCode::BracketRight))
        {
            self.guessr_key(KeyCode::BracketLeft);
            return;
        }
        let free = !self.startup_blocking()
            && self.select.picker.is_none()
            && self.settings_ui.dropdown.is_none();
        let (vx, vy) = self.mouse_virtual();
        if pressed {
            self.select.menu = None;
            self.right_scroll = false;
            let over_lobby = self
                .scene
                .screen_as::<Preview>()
                .is_some_and(screens::screen::Screen::over_lobby);
            if free
                && !self.social.open
                && !self.on_menu()
                && self.in_song_select()
                && !self.picking_lobby_map
                && !over_lobby
                && self.preview_on_top(vx, vy)
                && let Some(t) = self.preview.time_at(vx, vy)
                && let Some(e) = self.preview_target().and_then(|i| self.library.get(i))
            {
                self.preview.set_end_marker(e, t);
                return;
            }
            self.right_press =
                (free && self.scene.is_select()).then(|| (vx, vy, self.hit_at(vx, vy)));
            return;
        }
        let press = self.right_press.take();
        if std::mem::take(&mut self.right_scroll) || !self.scene.is_select() {
            return;
        }
        match press {
            Some((x, y, Some(hit::Hit::SongRow(row)))) => {
                let skin = self.menu_has_skin(row);
                let previous = self.menu_previous(row);
                self.select.menu = Some(ui::SongMenu {
                    cursor: None,
                    previous,
                    row,
                    header: false,
                    skin,
                    x,
                    y,
                })
            }
            Some((x, y, Some(hit::Hit::SongHeader(row)))) => {
                let skin = self.menu_has_skin(row);
                let previous = self.menu_previous(row);
                self.select.menu = Some(ui::SongMenu {
                    cursor: None,
                    previous,
                    row,
                    header: true,
                    skin,
                    x,
                    y,
                })
            }
            Some((_, y, Some(hit::Hit::SongScrollbar))) => {
                let y = y / self.select_scale.max(1e-3);
                self.select.scroll_to(y, &self.library);
            }
            Some((_, _, Some(hit::Hit::TextField))) if !self.social.open => {
                self.select.filter.clear();
                self.select.refilter(&self.library);
            }
            _ => {}
        }
    }

    pub(super) fn mouse_button(&mut self, pressed: bool, window: Option<&Window>) {
        if self.text_input_mouse(pressed) {
            return;
        }
        if pressed {
            if self.idle.input(Instant::now()) {
                self.idle.swallow_left = true;
                return;
            }
        } else if std::mem::take(&mut self.idle.swallow_left) {
            return;
        }
        if !pressed
            && self
                .settings_ui
                .dropdown
                .as_mut()
                .is_some_and(Dropdown::release_bar)
        {
            return;
        }
        if !pressed
            && let Some(h) = self.scene.screen_mut::<EditorHome>()
            && h.home.dragging()
        {
            let vx = self.mouse_virtual().0;
            if let Some(h) = self.scene.screen_mut::<EditorHome>() {
                h.home.release(vx, self.audio.as_ref());
            }
            return;
        }
        if self.layers_button(pressed, window) {
            return;
        }
        if self.scene.screen_is::<MapEditor>() && !self.social.open && !self.startup_blocking() {
            let (vx, vy) = self.mouse_virtual();
            if let Some(hit @ (hit::Hit::SocialToggle | hit::Hit::SocialNote(_))) =
                self.hit_at(vx, vy)
            {
                if pressed {
                    self.click(hit, window);
                }
                return;
            }
            let keys = self.editor_keys();
            if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
                if pressed {
                    view.mouse_down(vx, vy, keys, self.audio.as_ref());
                } else {
                    view.mouse_up(vx, vy, keys);
                }
            }
            return;
        }
        if pressed
            && self.replay_bar.is_some()
            && let (vx, vy) = self.mouse_virtual()
            && let Some(hit @ hit::Hit::Key(_)) = self.hit_at(vx, vy)
        {
            self.click(hit, window);
            return;
        }
        if pressed && self.settings_ui.dropdown.is_none() && self.replay_seek_to_pointer(false) {
            self.replay_scrub = Some(Instant::now());
            return;
        }
        if !pressed && self.replay_scrub.take().is_some() {
            self.replay_seek_to_pointer(true);
            return;
        }
        if self.with_screen(|s, state| s.mouse_button(state, pressed)) == Some(true) {
            return;
        }
        if self.on_menu() {
            let (vx, vy) = self.mouse_virtual();
            if let Some(hit) = self.hit_at(vx, vy).filter(|_| pressed) {
                self.click(hit, window);
            }
            if let Some(p) = self.player.as_mut().filter(|_| !pressed)
                && p.drag.take() == Some(player::Drag::Volume)
            {
                self.cfg.save();
            }
            return;
        }
        if self.in_song_select() || self.scene.screen_is::<screens::journey::JourneyScreen>() {
            let (vx, vy) = self.mouse_virtual();
            if pressed {
                if !self.preview_on_top(vx, vy) {
                } else if self.preview.play_button_at(vx, vy) {
                    let lobby = self
                        .scene
                        .screen_as::<Preview>()
                        .is_some_and(screens::screen::Screen::over_lobby);
                    self.preview_button(lobby);
                    return;
                } else if self.preview.end_button_at(vx, vy) {
                    let over_lobby = self
                        .scene
                        .screen_as::<Preview>()
                        .is_some_and(screens::screen::Screen::over_lobby);
                    if !over_lobby
                        && !self.picking_lobby_map
                        && let Some(e) = self.preview_target().and_then(|i| self.library.get(i))
                    {
                        if self.preview.end_marker(e).is_some() {
                            self.preview.clear_end_marker();
                        } else {
                            self.preview.set_end_marker_at_playhead(e);
                        }
                    }
                    return;
                } else if self.scene.is_select() && self.preview.box_at(vx, vy) {
                    self.open_preview();
                    return;
                } else if let Some(t) = self.preview.time_at(vx, vy) {
                    self.preview.seek(t, self.audio.as_ref());
                    self.scrubbing = Some((Instant::now(), t));
                    return;
                }
            } else if let Some((_, at)) = self.scrubbing.take() {
                if let Some(t) = self.preview.time_at(vx, vy).filter(|&t| t != at) {
                    self.preview.seek(t, self.audio.as_ref());
                }
                return;
            }
        }
        if pressed && self.settings_ui.dropdown.is_none() {
            let (vx, vy) = self.mouse_virtual();
            if self
                .readout_rect
                .is_some_and(|r| vx >= r[0] && vx <= r[0] + r[2] && vy >= r[1] && vy <= r[1] + r[3])
            {
                if (self.scene.is_play() || self.calibration_run() == Some(true))
                    && let Some(game) = self.play.as_deref_mut()
                {
                    game.pause(sound(&self.audio));
                }
                self.open_dropdown();
                return;
            }
        }
        if pressed && self.settings_ui.dropdown.is_some() {
            let (vx, vy) = self.mouse_virtual();
            if let Some(dd) = self
                .settings_ui
                .dropdown
                .as_mut()
                .filter(|d| d.editing.is_none() && d.on_bar(vx, vy))
            {
                dd.grab_bar(vy);
                return;
            }
            let dd = self.settings_ui.dropdown.as_ref().unwrap();
            if let Some(action) = dd.button_at(vx, vy) {
                self.preset_action(action);
                return;
            }
            if dd.editing.is_some() {
                let outside = !dd.contains(vx, vy);
                if let Some(dd) = &mut self.settings_ui.dropdown {
                    dd.editing = None;
                }
                if outside {
                    self.settings_ui.dropdown = None;
                }
                return;
            }
            let hit = dd.row_at(vx, vy);
            let inside = dd.contains(vx, vy);
            let pick = hit.and_then(|i| self.preset_list().get(i).copied());
            if hit.is_some() || !inside {
                self.settings_ui.dropdown = None;
            }
            if let Some(p) = pick {
                self.apply_preset(p);
            }
            return;
        }
        if !pressed {
            self.scrollbar_drag = false;
            if self.settings_level.take().is_some() {
                self.cfg.save();
                return;
            }
            if self.split_drag.take().is_some() {
                self.cfg.save();
                return;
            }
            if let Some(d) = self.list_drag.take() {
                if d.moved {
                    self.select.drag_end(&self.library, Instant::now());
                } else {
                    self.click(d.hit, window);
                }
                return;
            }
        }
        if pressed {
            let (vx, vy) = self.mouse_virtual();
            let hit = self.hit_at(vx, vy);
            if self.scene.is_select() {
                self.select.searching = hit == Some(hit::Hit::TextField);
            }
            if self.select.picker.is_some()
                && self.scene.is_select()
                && !matches!(hit, Some(hit::Hit::PickRow(_) | hit::Hit::PickRowMore(_)))
            {
                self.select.picker = None;
                return;
            }
            if self.select.menu.is_some()
                && self.scene.is_select()
                && !matches!(hit, Some(hit::Hit::SongMenu(_)))
            {
                self.select.menu = None;
                return;
            }
            if self.select.lens_ui.is_some()
                && self.scene.is_select()
                && !matches!(
                    hit,
                    Some(
                        hit::Hit::Lens(_)
                            | hit::Hit::SortList
                            | hit::Hit::SongSource(_)
                            | hit::Hit::LensToken(_)
                    )
                )
            {
                self.select.lens_ui = None;
                return;
            }
            if let (true, Some(h @ hit::Hit::SplitList)) = (self.scene.is_select(), hit) {
                let now = Instant::now();
                if self.split_click.take().is_some_and(|(last, at)| {
                    last == h && now.duration_since(at) < Duration::from_millis(400)
                }) {
                    self.reset_song_layout();
                    return;
                }
                self.split_click = Some((h, now));
                self.split_drag = Some((h, vx, self.cfg.song_list_share));
                return;
            }
            if let (true, Some(hit::Hit::SongScrollbar)) = (self.scene.is_select(), hit) {
                self.scrollbar_drag = true;
                self.select.scroll_to(self.mouse_select().1, &self.library);
                return;
            }
            if let (true, Some(h @ (hit::Hit::SongRow(_) | hit::Hit::SongHeader(_)))) =
                (self.scene.is_select(), hit)
            {
                self.list_drag = Some(ListDrag {
                    from_y: self.mouse_select().1,
                    hit: h,
                    moved: false,
                });
                return;
            }
            if self.settings_ui.choices.is_some()
                && !matches!(hit, Some(hit::Hit::ChoiceRow(_) | hit::Hit::ChoiceSearch))
            {
                self.settings_ui.choices = None;
                return;
            }
            if self.settings_ui.editing.take().is_some() {
                return;
            }
            if let Some(ed) = self
                .scene
                .screen_mut::<HudEdit>()
                .map(|h| &mut h.ed)
                .filter(|ed| ed.naming())
            {
                ed.finish_naming(&mut self.cfg);
            }
            if let Some(hit) = hit {
                self.click(hit, window);
                return;
            }
            let (vx, vy) = self.mouse_virtual();
            if let Some(h) = self.scene.screen_mut::<HudEdit>()
                && h.ed.press(vx, vy, &self.cfg)
            {
                return;
            }
            if self.area_editable() {
                let (sw, sh) = (self.window_w as f64, self.window_h as f64);
                if let Some(g) =
                    layout::hit(self.cfg.playfield_area, self.mouse.0, self.mouse.1, sw, sh)
                {
                    self.grip = Some((g, self.mouse, self.cfg.playfield_area));
                }
            }
        } else if self
            .scene
            .screen_mut::<HudEdit>()
            .is_some_and(|h| h.ed.release(&self.cfg))
        {
        } else if self.grip.take().is_some() {
            self.guides.clear();
            self.cfg.save();
        }
    }

    pub(super) fn simulate_drag(&mut self, corner: bool, dx: f64, dy: f64, hold: bool) {
        let a = self.cfg.playfield_area;
        let (sw, sh) = (self.window_w as f64, self.window_h as f64);
        let (fx, fy) = if corner {
            (a.x + a.w, a.y + a.h)
        } else {
            (a.x + a.w / 2.0, a.y + a.h / 2.0)
        };
        let start = (
            fx as f64 * sw - if corner { 2.0 } else { 0.0 },
            fy as f64 * sh - if corner { 2.0 } else { 0.0 },
        );
        self.mouse_moved(start.0, start.1);
        self.mouse_button(true, None);
        self.mouse_moved(start.0 + dx, start.1 + dy);
        if !hold {
            self.mouse_button(false, None);
        }
    }

    pub(crate) fn press_from_window(
        &mut self,
        code: KeyCode,
        logical: &winit::keyboard::Key,
        repeat: bool,
        text: Option<&str>,
        at: Instant,
        window: Option<&Window>,
    ) {
        // Only the window with the keyboard focus gets real presses. On Windows winit reports
        // the focus lost when an overlay or a notification only greys the title bar
        // (WM_NCACTIVATE) and never reports it back: dropping presses while "unfocused" lost
        // every key until the next Alt+Tab.
        if !self.focused {
            self.focus_gained(at);
        }
        if self.modifiers_alt && code == KeyCode::Tab {
            return;
        }
        if ime_has_key(logical, &self.ime_preedit) {
            return;
        }
        self.key(code, repeat, text, at, window);
    }

    pub(super) fn key(
        &mut self,
        code: KeyCode,
        repeat: bool,
        text: Option<&str>,
        at: Instant,
        window: Option<&Window>,
    ) {
        if code == KeyCode::Escape
            && let Some(p) = self.player.as_mut().filter(|p| p.list_open)
        {
            p.list_open = false;
            return;
        }
        if self.idle.input(at) {
            return;
        }
        if code == KeyCode::Escape && self.board_scope_open {
            self.board_scope_open = false;
            return;
        }
        if self.top_layer_key(code, repeat, text, at, window) {
            return;
        }
        if self
            .pending_restart
            .as_ref()
            .is_some_and(|r| r.released.is_none())
            && code == KeyCode::Escape
            && !repeat
        {
            self.cancel_restart_at(at);
            return;
        }
        self.last_key = (code, at);
        let pressed = self.chord(code);
        if self.settings_ui.binding.is_none()
            && !(self.in_song() && self.cfg.keys.contains(&code) && !pressed.modified())
            && (pressed.modified() || !keys::types_text(code))
        {
            let full = keys::Hotkey::Fullscreen.default();
            let action = self.cfg.hotkeys.resolve(pressed, keys::Place::Other);
            if matches!(action, keys::Resolved::As(c) if c == full)
                || (action == keys::Resolved::Same
                    && pressed == full
                    && self.cfg.hotkeys.get(keys::Hotkey::Fullscreen) == Some(full))
            {
                if !repeat {
                    self.toggle_fullscreen(window);
                }
                return;
            }
        }
        if self.text_input_key(code, text, repeat) {
            return;
        }
        if self.hotkey_place(code).is_some()
            && ((self.in_song() && pressed == self.cfg.interface_key)
                || (!self.in_settings()
                    && !(self.scene.editor() || self.scene.keeps_preset_keys())
                    && self.cfg.preset_keys.contains(&pressed)))
        {
            self.key_inner(code, repeat, text, at, window);
            return;
        }
        if self.select_zone_key(pressed, repeat, window) {
            return;
        }
        if let Some(mapped) = self.drum_menu_key(code) {
            if !repeat {
                self.key(mapped, false, None, at, window);
            }
            return;
        }
        if code == KeyCode::Tab
            && !(self.modifiers_shift || self.modifiers_ctrl || self.modifiers_alt)
            && self.scene.is_play()
            && self
                .game()
                .is_some_and(|game| game.view.test_play && game.paused().is_none())
        {
            if !repeat {
                self.toggle_test_auto();
            }
            return;
        }
        let pressed = keys::Chord {
            key: code,
            ctrl: self.modifiers_ctrl,
            shift: self.modifiers_shift,
            alt: self.modifiers_alt,
            super_key: self.modifiers_super,
        };
        match self
            .hotkey_place(code)
            .map(|place| self.cfg.hotkeys.resolve(pressed, place))
        {
            None | Some(keys::Resolved::Same) => self.key_inner(code, repeat, text, at, window),
            Some(keys::Resolved::Nothing) => {}
            Some(keys::Resolved::As(c)) => {
                let held = (
                    self.modifiers_ctrl,
                    self.modifiers_shift,
                    self.modifiers_alt,
                    self.modifiers_super,
                );
                (
                    self.modifiers_ctrl,
                    self.modifiers_shift,
                    self.modifiers_alt,
                    self.modifiers_super,
                ) = (c.ctrl, c.shift, c.alt, c.super_key);
                self.key_inner(c.key, repeat, None, at, window);
                (
                    self.modifiers_ctrl,
                    self.modifiers_shift,
                    self.modifiers_alt,
                    self.modifiers_super,
                ) = held;
            }
        }
        if let Some(r) = self
            .pending_restart
            .as_mut()
            .filter(|r| r.released.is_none() && r.held.is_none())
        {
            r.held = Some(pressed);
            r.at.get_or_insert(at);
        }
    }

    fn select_open(&self) -> bool {
        self.scene.is_select()
            && !self.on_menu()
            && self.mod_select.is_none()
            && self.select.picker.is_none()
            && self.select.lens_ui.is_none()
            && self.customization_tab().is_none()
            && !self.social.open
            && self.profile.is_none()
            && self.medals.is_none()
    }

    pub(super) fn drum_menu_key(&self, code: KeyCode) -> Option<KeyCode> {
        if !self.cfg.drum_menus || self.chord(code).modified() {
            return None;
        }
        let drum = self.drum_slot(code)?;
        let paused = self.scene.is_play()
            && self
                .game()
                .is_some_and(|game| game.paused().is_some() && game.resuming().is_none());
        let place = if self.select_open() && !self.select.searching {
            drum_nav::Place::Select(self.select_zone)
        } else if self.mod_select.is_some() || (paused && !self.social.open) {
            drum_nav::Place::Menu
        } else {
            return None;
        };
        Some(drum_nav::key_of(drum, place))
    }

    fn select_zone_key(
        &mut self,
        chord: keys::Chord,
        repeat: bool,
        window: Option<&Window>,
    ) -> bool {
        if !self.cfg.drum_menus || !self.select_open() || self.picking_lobby_map {
            return false;
        }
        let code = chord.key;
        if code == KeyCode::Tab && !(chord.ctrl || chord.alt || chord.super_key) {
            if !repeat {
                self.select.searching = false;
                self.select_zone = self.select_zone.tabbed(&self.select_rows, chord.shift);
            }
            return true;
        }
        if chord.modified() {
            return false;
        }
        if self.select.searching {
            if matches!(code, KeyCode::Enter | KeyCode::NumpadEnter) {
                self.select_zone = drum_nav::Zone::List;
            }
            return false;
        }
        let drum_nav::Zone::Row { bottom, at } = self.select_zone else {
            return false;
        };
        match code {
            KeyCode::ArrowLeft => self.select_zone = self.select_zone.moved(&self.select_rows, -1),
            KeyCode::ArrowRight => self.select_zone = self.select_zone.moved(&self.select_rows, 1),
            KeyCode::Escape => self.select_zone = drum_nav::Zone::List,
            KeyCode::Enter | KeyCode::NumpadEnter => match self.select_rows.get(bottom, at) {
                Some(hit::Hit::TextField) => self.select.searching = true,
                Some(hit) => {
                    self.select_zone = drum_nav::Zone::List;
                    self.click(hit, window);
                }
                None => self.select_zone = drum_nav::Zone::List,
            },
            KeyCode::ArrowUp | KeyCode::ArrowDown => {
                self.select_zone = drum_nav::Zone::List;
                return false;
            }
            _ => return false,
        }
        true
    }

    pub(super) fn hotkey_place(&self, code: KeyCode) -> Option<keys::Place> {
        let busy = self.startup_blocking()
            || self.scene.takes_every_key()
            || self.profile.is_some()
            || self.medals.is_some()
            || self.unlock.showing()
            || self.settings_ui.binding.is_some()
            || self.settings_ui.editing.is_some()
            || self.settings_ui.dropdown.is_some()
            || self.settings_ui.choices.is_some()
            || self.mod_select.is_some()
            || self.customization_tab().is_some();
        let pressed = self.chord(code);
        if busy
            && self.settings_ui.binding.is_none()
            && (pressed.modified() || !keys::types_text(code))
            && matches!(
                self.cfg.hotkeys.resolve(pressed, keys::Place::Other),
                keys::Resolved::As(_)
            )
        {
            return Some(keys::Place::Other);
        }
        let plain = !self.modifiers_ctrl && !self.modifiers_alt && !self.modifiers_super;
        let settings_idle = self.in_settings()
            && self.settings_ui.search.is_empty()
            && !keys::starts_text(code)
            && !keys::is_sign(code);
        if busy
            || (!self.chord(code).modified() && self.in_song() && self.cfg.keys.contains(&code))
            || (plain && self.in_settings() && keys::is_sign(code))
            || (plain && self.takes_text() && keys::types_text(code) && !settings_idle)
        {
            return None;
        }
        Some(if self.scene.select_screen() {
            if !self.on_menu() && self.select.picker.is_none() && self.select.menu.is_none() {
                keys::Place::Select
            } else {
                keys::Place::Other
            }
        } else if self.scene.song_play().is_some() {
            if self.game().is_some_and(|g| g.paused().is_some()) {
                keys::Place::Paused
            } else {
                keys::Place::Play
            }
        } else {
            self.scene.key_place().unwrap_or(keys::Place::Other)
        })
    }

    pub(super) fn key_inner(
        &mut self,
        code: KeyCode,
        repeat: bool,
        text: Option<&str>,
        at: Instant,
        window: Option<&Window>,
    ) {
        if self.top_layer_key(code, repeat, text, at, window) {
            return;
        }
        self.refresh_play_offset();
        if self.layers_key(code, repeat, text, at, window) {
            return;
        }
        if self.select.naming.is_some() && self.scene.is_select() {
            self.collection_naming_key(code, text);
            return;
        }
        if self.select.deleting.is_some() && self.scene.is_select() {
            self.delete_ask_key(code, repeat);
            return;
        }
        if self.select.moving.is_some() && self.scene.is_select() {
            self.move_ask_key(code, repeat);
            return;
        }
        if self.settings_ui.dropdown.is_some() && !repeat {
            let nav = matches!(
                code,
                KeyCode::ArrowUp
                    | KeyCode::ArrowDown
                    | KeyCode::PageUp
                    | KeyCode::PageDown
                    | KeyCode::Home
                    | KeyCode::End
                    | KeyCode::Enter
                    | KeyCode::NumpadEnter
                    | KeyCode::Space
                    | KeyCode::Escape
                    | KeyCode::Backspace
                    | KeyCode::Tab
                    | KeyCode::KeyS
                    | KeyCode::KeyA
                    | KeyCode::KeyE
                    | KeyCode::F2
                    | KeyCode::Insert
                    | KeyCode::Delete
            );
            let typing = self
                .settings_ui
                .dropdown
                .as_ref()
                .is_some_and(|d| d.editing.is_some());
            if nav || typing {
                self.dropdown_key(code);
                return;
            }
        }
        if self.settings_ui.editing.is_some() && self.in_settings() {
            if !repeat
                || !matches!(
                    code,
                    KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape
                )
            {
                self.edit_key(code, text);
            }
            return;
        }
        if !repeat
            && !self.clicked_key
            && self.in_song()
            && self.settings_ui.binding.is_none()
            && self.chord(code) == self.cfg.interface_key
            && !(self.cfg.keys.contains(&code) && !self.chord(code).modified())
        {
            self.cfg.interface_hidden = !self.cfg.interface_hidden;
            self.cfg.save();
            return;
        }
        if self.settings_ui.binding.is_some() && self.in_settings() {
            if !repeat {
                self.settings_key(code, window);
            }
            return;
        }
        if !repeat
            && !self.clicked_key
            && !self.in_settings()
            && !(self.scene.editor() || self.scene.keeps_preset_keys())
            && self.settings_ui.dropdown.is_none()
            && let Some(i) = self
                .cfg
                .preset_keys
                .iter()
                .position(|&k| k.key != config::NO_KEY && k == self.chord(code))
        {
            self.cycle_preset(if i == 0 { -1 } else { 1 });
            return;
        }
        if self.scene.is_play()
            && let Some(k) = self.drum_slot(code)
            && let Some(game) = self.play.as_deref_mut()
            && game.paused().is_none()
        {
            if !repeat && game.replay().is_none() {
                game.note_device(if self.touch_drum_key {
                    scores::DEVICE_TOUCH
                } else {
                    scores::DEVICE_KEYBOARD
                });
                if audio::hitsound_played() {
                    let suppressed = audio::sound_without_hits(&self.audio);
                    game.press(
                        k,
                        at,
                        suppressed.as_ref().map(|a| a as &dyn game::Audio),
                        self.play_offset,
                    );
                } else {
                    game.press(k, at, sound(&self.audio), self.play_offset);
                }
            }
            return;
        }
        self.screen_key(screens::screen::Key {
            code,
            repeat,
            text,
            at,
            window,
        });
    }

    pub(super) fn preview_on_top(&self, x: f32, y: f32) -> bool {
        // The mod select and both drop-downs take every click while open; the download one is
        // drawn before the preview, so its click-away area is under it.
        self.mod_select.is_none()
            && self.settings_ui.dropdown.is_none()
            && !self.mobile_over_preview()
            && !(self.scene.previews_remote() && self.browse.menu.is_some())
            && matches!(self.hit_at(x, y), Some(hit::Hit::Preview))
    }

    pub(super) fn hit_at(&self, x: f32, y: f32) -> Option<hit::Hit> {
        if mobile::active() {
            return mobile::hit_near(&self.hits, x, y);
        }
        self.hits
            .iter()
            .rev()
            .find(|h| h.contains(x, y))
            .map(|h| h.hit)
    }

    pub(super) fn click(&mut self, hit: hit::Hit, window: Option<&Window>) {
        if let Some(h) = self.scene.screen_mut::<HudEdit>() {
            let ed = &mut h.ed;
            match hit {
                hit::Hit::HudPanel => return,
                hit::Hit::HudRow(i) => return ed.select(i),
                hit::Hit::HudToggle(i) => return ed.toggle_part(i, &mut self.cfg),
                hit::Hit::HudPreset(i) => return ed.load_preset(i, &mut self.cfg),
                hit::Hit::HudColour(colour) => return ed.set_colour(colour, &mut self.cfg),
                hit::Hit::HudButton(b) => {
                    let outcome = ed.press_button(b, &mut self.cfg);
                    return self.hud_outcome(outcome);
                }
                _ => {}
            }
        }
        use hit::Hit;
        if self.quit_asked && !matches!(hit, Hit::Key(KeyCode::KeyY | KeyCode::KeyN)) {
            return;
        }
        if self.crash_shown() && !matches!(hit, Hit::Key(KeyCode::KeyC | KeyCode::Escape)) {
            return;
        }
        if self.support_shown() && !matches!(hit, Hit::Key(KeyCode::Enter | KeyCode::Escape)) {
            return;
        }
        if self.board_scope_open && !matches!(hit, Hit::BoardScopeMenu | Hit::BoardScope(_)) {
            self.board_scope_open = false;
        }
        if !matches!(hit, Hit::LobbyChat | Hit::EventChatPanel)
            && let Some(s) = self.mp.as_mut()
        {
            s.chat_input = None;
        }
        match hit {
            hit::Hit::HudPanel
            | hit::Hit::HudRow(_)
            | hit::Hit::HudToggle(_)
            | hit::Hit::HudPreset(_)
            | hit::Hit::HudColour(_)
            | hit::Hit::HudButton(_) => {}
            Hit::LobbyChat => self.focus_lobby_chat(),
            Hit::EventChatPanel => {}
            Hit::EventChatToggle => {
                let chat = if self.scene.screen_is::<Spectate>() {
                    self.scene
                        .screen_mut::<Spectate>()
                        .map(|watch| &mut watch.chat)
                } else {
                    self.scene
                        .screen_mut::<MpWait>()
                        .filter(|wait| wait.is_event())
                        .map(|wait| &mut wait.chat)
                };
                if let (Some(chat), Some(room)) = (chat, &mut self.mp) {
                    chat.toggle(room);
                }
            }
            Hit::SkipIntro => {
                self.refresh_play_offset();
                if let Some(game) = self.play.as_deref_mut().filter(|g| g.show_intro_skip()) {
                    if self.scene.screen_is::<PlayScreen>() {
                        game.skip(sound(&self.audio), self.play_offset);
                    } else if self.scene.screen_is::<screens::mp_play::MpPlay>()
                        && let Some(s) = &mut self.mp
                    {
                        s.ask_to_skip();
                    }
                }
            }
            Hit::Key(code) => self.button_key(code, window),
            Hit::RandomClear(failed) => self.random_clear(failed),
            Hit::ClearProgress => {
                self.select.clears_open = !self.select.clears_open;
                if self.select.clears_open {
                    self.select.searching = false;
                }
                self.select.menu = None;
                self.select.lens_ui = None;
                self.select.picker = None;
            }
            Hit::ClearPanel => {}
            Hit::Tab(i) => self.goto_tab(i),
            Hit::MenuItem(i) => self.menu_click(i),
            Hit::MedalTab(tab) => {
                if let Some(view) = &mut self.medals {
                    view.set_tab(tab);
                }
            }
            Hit::MedalMystery(i) => {
                if self.medals.as_mut().is_some_and(|view| view.poke(i)) {
                    ura::report(&self.cfg, ura::Event::Curious);
                }
            }
            Hit::MenuLogo => {
                if self.menu_eggs.tap_logo() {
                    ura::report(&self.cfg, ura::Event::Logo);
                }
            }
            Hit::StrayNote => {
                if self.menu_eggs.catch_stray() {
                    ura::report(&self.cfg, ura::Event::StrayNote);
                }
            }
            Hit::Guide(action) => self.guide_action(action),
            Hit::EditorHome(act) => {
                let x = self.mouse_virtual().0;
                let out = match self.scene.screen_mut::<EditorHome>() {
                    Some(h) => h.home.click(act, x, self.audio.as_ref()),
                    _ => editor::home::Out::None,
                };
                self.home_out(out);
            }
            Hit::DiscordServer => {
                if !open_url(menu::DISCORD_INVITE) {
                    self.toast(menu::DISCORD_INVITE.into());
                }
            }
            Hit::Support => self.support = Some(support::Note::open(Instant::now())),
            Hit::Music(control) => self.music_control(control),
            Hit::MusicBar => {
                if let Some(p) = &mut self.player {
                    p.drag = Some(player::Drag::Timeline);
                }
                self.music_seek_to_pointer();
            }
            Hit::PlayerVolume => {
                if let Some(p) = &mut self.player {
                    p.drag = Some(player::Drag::Volume);
                }
                self.music_volume_to_pointer();
            }
            Hit::PlayerSearch => {
                if let Some(p) = &mut self.player {
                    p.searching = true;
                }
            }
            Hit::PlayerRow(track) => self.music_play(track),
            Hit::PlayerFavourite(track) => self.music_favourite(track),
            Hit::SelectLike => {
                if let Some(e) = self.preview_target().and_then(|i| self.library.get(i)) {
                    self.select.toggle_like(e);
                }
            }
            Hit::PpSim => self.preview.toggle_sim(),
            Hit::PpSimStep(field, dir) => {
                if let Some(sim) = &mut self.preview.sim {
                    sim.step(field, dir);
                }
            }
            Hit::PpSimField(_) => {}
            Hit::PlayerFolders => {
                if let Some(p) = &mut self.player {
                    p.folders_open = !p.folders_open;
                }
            }
            Hit::PlayerFolder(i) => {
                if let Some(p) = &mut self.player {
                    p.open_folder(i, fresh_seed());
                }
            }
            Hit::PlayerQueue(track) => {
                if let Some(p) = &mut self.player {
                    p.list.queue.push_back(track);
                    let n = p.list.queue.len();
                    self.toast(tr!("queued: {n}", "キュー: {n}", "в очереди: {n}"; [] [n]));
                }
            }
            Hit::PlayerUnqueue(row) => {
                if let Some(p) = &mut self.player {
                    p.list.queue.remove(row);
                }
            }
            Hit::PlayerDaycore => {
                if let Some(p) = &mut self.player {
                    p.toggle_daycore();
                }
            }
            Hit::PlayerRate => {
                if let Some(p) = &mut self.player {
                    p.reset_rate();
                }
            }
            Hit::PlayerKeepPitch => {
                if let Some(p) = &mut self.player {
                    p.toggle_keep_pitch();
                }
            }
            Hit::Presets => self.open_dropdown(),
            Hit::Update => self.update_now(),
            Hit::ScoreRow(k) => {
                if let Some(file) = self.leaderboard.get(k).cloned() {
                    self.open_local_score(&file);
                }
            }
            Hit::OnlineScoreRow(k) => {
                if let Some(score) = self.online_leaderboard.get(k).cloned() {
                    self.open_online_score(score);
                }
            }
            Hit::SocialToggle => self.toggle_social(),
            Hit::ChatMap(set) => self.open_chat_map(set),
            Hit::MappingInvite(session, accept) => self.answer_mapping_invite(session, accept),
            Hit::BackToSession => self.rejoin_mapping(),
            Hit::ForgetSession => self.left_mapping = None,
            Hit::ChatShot(id) => self.open_shot(id),
            Hit::ChatMedals(key) => self.social.toggle_medal_run(key),
            Hit::SendShot => {
                let row = self.social.row(self.mp.is_some());
                self.send_shot(row);
            }
            Hit::SocialPanel => {}
            Hit::TextField => self.social.typing = self.social.open,
            Hit::SocialTab(tab) => {
                self.social.set_tab(tab);
                self.social.mark_read(self.mp.is_some());
            }
            Hit::SocialRow(i) => {
                let in_lobby = self.mp.is_some();
                self.social.cursor = i;
                self.social.typing = matches!(
                    self.social.row(in_lobby),
                    social::Row::AddFriend | social::Row::Search
                );
                if matches!(
                    self.social.row(in_lobby),
                    social::Row::Friend(_) | social::Row::Lobby
                ) {
                    self.social.open_conversation();
                }
                self.social.mark_read(in_lobby);
                if self.social.row(in_lobby) == social::Row::Lobby
                    && let Some(s) = &mut self.mp
                {
                    s.chat_unread = 0;
                }
            }
            Hit::SocialBack => self.social.close_conversation(),
            Hit::SocialDeleteChat { at, from } => {
                let line = self
                    .social
                    .global
                    .iter()
                    .find(|l| l.at == at && social::name_id(&l.from) == from)
                    .cloned();
                if let Some(l) = line {
                    self.admin_op(online::AdminOp::DeleteGlobal {
                        from: l.from,
                        at: l.at,
                    });
                }
            }
            Hit::SocialAction(target, action) => {
                match self.social.find(target, self.mp.is_some()) {
                    Some(i) => {
                        self.social.cursor = i;
                        self.social_action(action);
                    }
                    None => self.toast(
                        tr!(
                            "they're not on the list any more",
                            "もうリストにいません",
                            "этого больше нет в списке"
                        )
                        .into(),
                    ),
                }
            }
            Hit::SocialNote(i) => {
                if i < self.social.notes.len() {
                    let note = self.social.notes.remove(i);
                    match note.action {
                        social::NoteAction::Chat(name) => {
                            self.open_social();
                            self.social.select_friend(&name, self.mp.is_some());
                            self.social.mark_read(self.mp.is_some());
                        }
                        social::NoteAction::Requests => {
                            self.open_social();
                            self.social.set_tab(social::Tab::Friends);
                            self.social.close_conversation();
                            let in_lobby = self.mp.is_some();
                            if let Some(r) = self
                                .social
                                .rows(in_lobby)
                                .iter()
                                .position(|r| matches!(r, social::Row::Request(_)))
                            {
                                self.social.cursor = r;
                            }
                        }
                        social::NoteAction::Global => {
                            self.open_social();
                            self.social.set_tab(social::Tab::Chat);
                            self.social.mark_read(self.mp.is_some());
                        }
                        social::NoteAction::Watch(name) => self.watch(name),
                        social::NoteAction::JoinLastMan(room) => self.join_last_man(room),
                        social::NoteAction::None => {}
                    }
                }
            }
            Hit::Kick(id) => {
                if let Some(s) = &self.mp {
                    s.client.send(net::ClientMsg::Kick(id));
                    let name = s
                        .players
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| p.name.clone())
                        .unwrap_or_default();
                    self.toast(tr!("{name} is out of the lobby", "{name} をロビーから外しました", "{name} убран из лобби"; [] [name]));
                }
            }
            Hit::LastManStrike(target) => self.last_man_strike(target),
            Hit::LastManVote(choice) => self.last_man_vote(choice),
            Hit::LastManCheer(target) => self.last_man_cheer(target, render::frame_now()),
            Hit::LastManWatch(target) => {
                if let Some(watch) = self.scene.screen_mut::<Spectate>() {
                    watch.view.focus = Some(target);
                }
            }
            Hit::LastManBanner => {
                let clock = self.event_clock.unwrap_or_else(discord::unix_now);
                match self.open_last_man_lobby(clock) {
                    Some(room) => self.join_last_man(room),
                    None => self.open_multiplayer(),
                }
            }
            Hit::LobbyDifficulty(i) => self.pick_lobby_difficulty(i),
            Hit::LobbyDifficultyMenu => self.toggle_lobby_difficulty_menu(),
            Hit::LobbyDifficultyMenuClose => {
                if let Some(s) = &mut self.mp {
                    s.difficulty_menu = None;
                }
            }
            Hit::LobbyDifficultyScroll(delta) => self.scroll_lobby_difficulty_menu(delta),
            Hit::GiveHost(id) => {
                if let Some(s) = &self.mp {
                    s.client.send(net::ClientMsg::GiveHost(id));
                    let name = s
                        .players
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| p.name.clone())
                        .unwrap_or_default();
                    self.toast(format!("{name} is the host now"));
                }
            }
            Hit::BoardTab(online) => {
                self.board_online = online;
                self.column_preview = false;
            }
            Hit::BoardScopeMenu => self.board_scope_open = !self.board_scope_open,
            Hit::BoardScope(k) => {
                let offered = BoardScope::offered(self.board_online);
                if let Some(&scope) = offered.get(usize::from(k)) {
                    self.board_scope = scope;
                    self.board_scroll = 0;
                }
                self.board_scope_open = false;
            }
            Hit::BoardScopeClose => self.board_scope_open = false,
            Hit::PreviewTab => self.column_preview = true,
            Hit::BoardPage => self.mob.flip_board(),
            Hit::RateOpen
            | Hit::RateClose
            | Hit::RateStep(_)
            | Hit::RateSet(_)
            | Hit::RateKeepPitch => self.mobile_rate(hit),
            Hit::PlayerList => {
                if let Some(p) = &mut self.player {
                    p.list_open = !p.list_open;
                }
            }
            Hit::BoardWebsite => self.open_map_website(),
            Hit::Changelog => self.changelog = Some(changelog::View::recent(false)),
            Hit::Account => match self.mp_menu.account.clone() {
                Some(name) => self.open_profile(name),
                None => self.goto_tab(2),
            },
            Hit::Overlay | Hit::Preview => {}
            Hit::Confirm(yes) => self.confirm_answer(yes),
            Hit::SplitList => {}
            Hit::ScoreVideo(k) => {
                if let Some(file) = self.leaderboard.get(k).cloned() {
                    self.open_video_editor(&file);
                }
            }
            Hit::DlSource(i) => self.browse.set_source(browse::Source::ALL[i]),
            Hit::DlMenu(0) => self.browse.toggle_menu(browse::Menu::Status),
            Hit::DlMenu(1) => self.browse.toggle_menu(browse::Menu::Sort),
            Hit::DlMenu(2) => self.browse.toggle_menu(browse::Menu::Genre),
            Hit::DlMenu(_) => self.browse.toggle_menu(browse::Menu::Language),
            Hit::DlMenuClose => self.browse.menu = None,
            Hit::DlSortDir => self.browse.flip_sort(),
            Hit::DlHideInstalled => {
                self.cfg.download_hide_installed = !self.cfg.download_hide_installed;
                self.cfg.save();
                self.browse
                    .set_hide_installed(self.cfg.download_hide_installed);
            }
            Hit::DlPlay(i) => {
                self.browse.cursor = i;
                if let Some(set) = self.browse.selected().cloned() {
                    self.play_downloaded(&set);
                }
            }
            Hit::DlCancel(i) => {
                if let Some(job) = self.downloads.get(i) {
                    job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Hit::DlRetry(i) => {
                if i < self.browse.failed_jobs.len() {
                    let (set, _) = self.browse.failed_jobs.remove(i);
                    self.start_download(set);
                }
            }
            Hit::DlDismiss(i) => {
                if i < self.browse.failed_jobs.len() {
                    self.browse.failed_jobs.remove(i);
                }
            }
            Hit::DlCategory(i) => {
                if let Some(&c) = self.browse.categories().get(i) {
                    self.browse.set_category(c);
                }
            }
            Hit::DlSort(i) => {
                if let Some(&s) = self.browse.sorts().get(i) {
                    self.browse.set_sort(s);
                }
            }
            Hit::DlGenre(i) => {
                if let Some(&g) = download::OsuGenre::ALL.get(i) {
                    self.browse.set_genre(g);
                }
            }
            Hit::DlLanguage(i) => {
                if let Some(&l) = download::OsuLanguage::ALL.get(i) {
                    self.browse.set_language(l);
                }
            }
            Hit::SettingsSection(i) => {
                self.settings_ui.binding = None;
                self.settings_ui.clear_search();
                self.settings_ui.cursor = settings::section_start(i);
            }
            Hit::SortList => self.toggle_lens(),
            Hit::Lens(item) => {
                self.select.lens_pick(item, &self.library);
                if item != ui::LensItem::Panel {
                    self.lens_changed();
                }
            }
            Hit::SongSource(i) => {
                if let Some(&source) = ui::Source::ALL.get(i) {
                    self.select.set_source(source, &self.library);
                    self.lens_changed();
                }
            }
            Hit::LensToken(token) => {
                self.select.tabs.filters.clear(token);
                self.select.refilter(&self.library);
            }
            Hit::CollectionPick => self.open_collections(),
            Hit::PickRow(i) => self.pick_collection_row(i),
            Hit::PickRowMore(i) => self.open_collection_menu(i.saturating_sub(1)),
            Hit::ChoiceRow(i) => self.pick_choice(i),
            Hit::ChoiceSearch => {}
            Hit::SongsFolder => self.browse_songs_folder(),
            Hit::SongScrollbar => {}
            Hit::DlRow(i) if self.browse.menu.is_some() => {
                let _ = i;
                self.browse.menu = None;
            }
            Hit::DlRow(i) if i == self.browse.cursor => {
                self.browse.note_interaction();
                self.download_key(KeyCode::Enter, None, window)
            }
            Hit::DlRow(i) => {
                self.browse.cursor = i;
                self.browse.note_interaction();
            }
            Hit::DlGet(i) => {
                self.browse.cursor = i;
                self.browse.note_interaction();
                self.download_key(KeyCode::Enter, None, window);
            }
            Hit::SongHeader(row) => self.click(Hit::SongRow(row), window),
            Hit::SectionHeader(s) => self.select.click_section(s, &self.library),
            Hit::ListBack => self.select.follow_selection(),
            Hit::ToMenu if self.select.to_menu => {
                self.select.searching = false;
                self.back_to_menu();
            }
            Hit::ToMenu => self.key_inner(KeyCode::Escape, false, None, Instant::now(), window),
            Hit::ModsButton => self.open_mod_select(),
            Hit::JourneyButton => self.open_journey(),
            Hit::JourneyLevel(i) => self.journey_pick_level(i),
            Hit::JourneyLevelAuto => self.journey_pick_auto(),
            Hit::JourneyLevelStep(d) => self.journey_step_level(d),
            Hit::JourneyLevelOpen => self.journey_open_level_picker(),
            Hit::JourneySave => self.journey_save_current(),
            Hit::ResultsTab(tab) => {
                if let Some(r) = self.scene.screen_mut::<ResultsScreen>() {
                    r.results.tab = Some(ui::Tab::from_index(tab));
                }
            }
            Hit::JourneyNext => {
                let failed = self
                    .scene
                    .screen_as::<ResultsScreen>()
                    .is_some_and(|r| r.results.failed);
                self.journey_next_from_results(failed);
                self.journey.autostart =
                    self.cfg.journey_flow == crate::config::JourneyFlow::Nonstop;
            }
            Hit::JourneyLogin(register) => self.journey_login(register),
            Hit::JourneyOffline => self.journey_go_offline(),
            Hit::JourneyRetry => self.journey_retry(),
            Hit::JourneySettings => self.journey_toggle_settings(),
            Hit::JourneySettingsBody => {}
            Hit::JourneySetting(row, dir) => self.journey_change_setting(row, dir),
            Hit::JourneyFocus(focus) => self.journey_set_focus(focus),
            Hit::JourneyLength(length) => self.journey_set_length(length),
            Hit::JourneyRates(rates) => self.journey_set_rates(rates),
            Hit::JourneyFlow(flow) => self.journey_set_flow(flow),
            Hit::MarathonGap(gap) => self.journey_set_gap(gap),
            Hit::MarathonRestart => self.marathon_start(),
            Hit::ModToggle(i) => {
                self.mod_select = Some(i);
                self.toggle_mod(mods::ALL[i]);
            }
            Hit::ModPreset(k) => self.apply_mod_preset(k),
            Hit::ModPresetSave => self.start_preset_naming(),
            Hit::UniverseCell(row, col) => {
                self.universe_setup = Some(mod_setup::multiverse::Setup::new(row, col));
                let dir = if self.modifiers_shift { -1 } else { 1 };
                mod_setup::multiverse::Setup::change(&mut self.cfg.universes, row, col, dir);
                self.universe_action(multiverse::Action::Changed);
            }
            Hit::UniverseCount(dir) => {
                let next = (self.cfg.multiverse_count as i32 + dir)
                    .clamp(multiverse::MIN_COUNT as i32, multiverse::COUNT as i32)
                    as usize;
                if next != self.cfg.multiverse_count {
                    self.cfg.multiverse_count = next;
                    if let Some(setup) = &mut self.universe_setup {
                        setup.row = setup.row.min(next - 1);
                    }
                    self.universe_action(multiverse::Action::Changed);
                }
            }
            Hit::ShapeshiftCell(row, col) => {
                self.shapeshift_setup = Some(mod_setup::shapeshift::Setup { row, col });
                mod_setup::shapeshift::Setup::pick(&mut self.cfg.shapeshift, row, col);
                self.shapeshift_changed();
            }
            Hit::ShapeshiftMove(dir) => {
                if let Some(setup) = &mut self.shapeshift_setup
                    && setup.move_shape(&mut self.cfg.shapeshift, dir)
                {
                    self.shapeshift_changed();
                }
            }
            Hit::TactCell(col) => {
                self.tact_setup = Some(mod_setup::tact::Setup::new(col));
                self.tact_changed(col);
            }
            Hit::CustomTab(i) => {
                if let Some(&m) = mods::customizable(self.cfg.mods).get(i) {
                    self.open_customization(m);
                }
            }
            Hit::UniversePreset(i) => {
                let action = mod_setup::multiverse::Setup::load(
                    &mut self.cfg.universes,
                    &self.cfg.universe_presets,
                    i,
                );
                self.universe_action(action);
            }
            Hit::UniversePresetDelete(i) => {
                let action =
                    mod_setup::multiverse::Setup::delete(&mut self.cfg.universe_presets, i);
                self.universe_action(action);
            }
            Hit::UpdateSet(i) => self.update_set(i),
            Hit::DeleteMaps => self.confirm_delete(),
            Hit::MoveCustomMaps => self.confirm_custom_move(),
            Hit::SongMenu(k) => {
                let action = self
                    .select
                    .menu_items(&self.library)
                    .get(k)
                    .map(|it| it.action);
                if let Some(ui::MenuAction::Love(set, loved, one)) = action {
                    let map = self.select.menu_map();
                    let version = map
                        .filter(|_| one)
                        .map(|i| self.library[i].meta.version.clone());
                    let named = self.menu_map_named(one);
                    self.select.menu = None;
                    self.ask_loved(LovedAsk::Change(set, loved, version), named);
                } else if let Some(ui::MenuAction::Epic(on, one)) = action {
                    let target = self.select.epic_target(&self.library, one);
                    let named = self.menu_map_named(one);
                    self.select.menu = None;
                    if let Some(map) = target {
                        self.ask_epic(EpicAsk::Change(map, on), named);
                    }
                } else if let Some(ui::MenuAction::Collect(whole)) = action {
                    self.start_collecting(whole);
                } else if action == Some(ui::MenuAction::UpdateSong) {
                    if let Some(i) = self.select.menu_map() {
                        self.update_set(i);
                    }
                    self.select.menu = None;
                } else if action == Some(ui::MenuAction::PreviousVersion) {
                    if let Some(i) = self.select.menu_map() {
                        self.previous_version(i);
                    }
                    self.select.menu = None;
                } else if action == Some(ui::MenuAction::Edit) {
                    let entry = self.select.menu_map();
                    self.select.menu = None;
                    if let Some(i) = entry {
                        self.open_editor(i);
                    }
                } else if action == Some(ui::MenuAction::NewDifficulty) {
                    let entry = self.select.menu_map();
                    self.select.menu = None;
                    if let Some(i) = entry {
                        self.new_difficulty(i);
                    }
                } else if action == Some(ui::MenuAction::Like) {
                    if let Some(e) = self.select.menu_map().and_then(|i| self.library.get(i)) {
                        let title = e.meta.title.clone();
                        let liked = self.select.toggle_like(e);
                        self.toast(if liked {
                            tr!("liked {title}", "{title}をお気に入りに追加", "в любимых: {title}"; [] [title])
                        } else {
                            tr!("unliked {title}", "{title}をお気に入りから削除", "убрано из любимых: {title}"; [] [title])
                        });
                    }
                    self.select.menu = None;
                } else if action == Some(ui::MenuAction::MapSkin) {
                    if let Some(e) = self.select.menu_map().and_then(|i| self.library.get(i)) {
                        let title = e.meta.title.clone();
                        let off = self.select.toggle_map_skin(e);
                        self.toast(if off {
                            tr!("{title}: your skin", "{title}: 自分のスキン", "{title}: ваш скин"; [] [title])
                        } else {
                            tr!("{title}: its own skin", "{title}: 譜面のスキン", "{title}: скин карты"; [] [title])
                        });
                    }
                    self.select.menu = None;
                } else if let Some(
                    a @ (ui::MenuAction::DeleteDifficulty | ui::MenuAction::DeleteSet),
                ) = action
                {
                    let entry = self.select.menu_map();
                    self.select.menu = None;
                    if let Some(i) = entry {
                        self.ask_delete(i, a == ui::MenuAction::DeleteSet);
                    }
                }
            }
            Hit::SongRow(row) if row == self.select.cursor() => {
                self.button_key(KeyCode::Enter, window)
            }
            Hit::SongRow(row)
                if self.select.is_song_start(row) && !self.select.in_open_song(row) =>
            {
                self.select.enter_song(row, &self.library)
            }
            Hit::SongRow(row) => self.select.set_cursor(row),
            Hit::SettingRow(i) => {
                self.settings_ui.cursor = i;
                self.settings_key(KeyCode::Enter, window);
            }
            Hit::SettingLevel(i) => {
                self.settings_ui.cursor = i;
                self.settings_level = Some(i);
                self.set_level(i);
            }
            Hit::SettingsSearch => {}
            Hit::SettingStep(i, dir) => {
                self.settings_ui.cursor = i;
                self.adjust_setting(settings::ITEMS[i].1, dir, window);
            }
            Hit::PauseItem(i) => {
                if let (true, Some(game)) = (self.scene.is_play(), self.play.as_deref_mut()) {
                    game.set_pause_cursor(i);
                }
                self.pause_key(KeyCode::Enter);
            }
            Hit::MpRow(i) => {
                self.mp_menu.cursor = i;
                if self.mp_menu.row().is_action() {
                    self.mp_menu_key(KeyCode::Enter, None);
                }
            }
        }
    }
}
