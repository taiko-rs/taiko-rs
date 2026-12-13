use super::*;

struct FrameTiming {
    visual_offset: f64,
    hidden: hud::Parts,
    dt: f64,
}

struct ScreenFrameMeta {
    capture: Option<String>,
    preview_target: Option<usize>,
    lobby_download: Option<(String, Option<f32>)>,
    lobby_host: bool,
    size_label: String,
    on_menu: bool,
}

struct ScreenOutputs {
    next: Option<Scene>,
    editor_reload: Option<(usize, f64)>,
    editor_test: Option<(usize, Option<f64>)>,
    test_over: bool,
    fail_restart: bool,
    editor_folder: Option<PathBuf>,
    editor_renamed: Option<(PathBuf, PathBuf)>,
    folder_news: Option<folder_watch::Changes>,
    editor_new_diff: Option<(PathBuf, usize, bool)>,
    editor_open: Option<(PathBuf, usize, Option<String>)>,
    home_out: Option<editor::home::Out>,
}

impl State {
    fn idle_allowed(&self) -> bool {
        (self.scene.is_select() || self.scene.idle_allowed())
            && !self.quit_asked
            && self.confirm.is_none()
            && self.crash.is_none()
            && !self.startup_blocking()
            && self.settings_ui.binding.is_none()
    }

    fn idle_entry(&self) -> Option<&Entry> {
        let entry = match &self.player {
            Some(p) => p.list.entry(),
            None => self.offset_entry(),
        }?;
        self.library.get(entry)
    }

    pub(super) fn idle_song(&self) -> Option<(String, String)> {
        let e = self.idle_entry()?;
        Some((e.meta.title.clone(), e.meta.artist.clone()))
    }

    pub(crate) fn frame_cap(&self) -> u32 {
        if !self.focused && (self.cfg.fps_cap == 0 || self.cfg.fps_cap > UNFOCUSED_FPS) {
            return UNFOCUSED_FPS;
        }
        let menu = self
            .game()
            .is_some_and(|game| game.paused().is_some() && game.resuming().is_none());
        let screen = (self.refresh_hz.round() as u32).max(30);
        if menu && (self.cfg.fps_cap == 0 || self.cfg.fps_cap > screen) {
            screen
        } else {
            self.cfg.fps_cap
        }
    }

    pub(crate) fn wanted_present(&self) -> PresentChoice {
        if self.watching() || self.calibration_run() == Some(true) {
            return PresentChoice::Fifo;
        }
        if self.cfg.menu_vsync && !self.player_plays() {
            PresentChoice::Fifo
        } else {
            self.cfg.present
        }
    }

    pub(super) fn player_plays(&self) -> bool {
        if self.scene.song_play().is_some() {
            self.game().is_some_and(|game| {
                game.replay().is_none() && !self.auto && !game.mods().has(mods::Mod::Autoplay)
            })
        } else {
            self.scene.holds_game()
        }
    }

    pub(crate) fn vsync_lead(&self) -> f64 {
        if !self.cfg.vsync_compensation || self.present != PresentChoice::Fifo {
            return 0.0;
        }
        VSYNC_FRAMES * self.refresh_ms() + self.cfg.vsync_tune_ms
    }

    pub(crate) fn visual_offset(&self) -> f64 {
        let player_offset = if self.calibration_run() == Some(true) {
            0.0
        } else {
            self.cfg.visual_offset_ms
        };
        let pace = if self.cfg.vsync_compensation && self.present == PresentChoice::Fifo {
            self.pace_shift_ms
        } else {
            0.0
        };
        player_offset + self.vsync_lead() + pace
    }

    pub(super) fn refresh_ms(&self) -> f64 {
        self.seen_refresh_ms
            .unwrap_or(1000.0 / self.refresh_hz.clamp(24.0, 1000.0))
    }

    pub(crate) fn export_frame(&mut self, c: &mut Canvas) -> Option<ExportView> {
        let scroll = self.cfg.scroll_speed;
        let kiai = self.cfg.kiai_effects;
        let brightness = if self.preview.has_background {
            1.0 - self.cfg.bg_dim
        } else {
            0.0
        };
        let ex = self.export.as_mut()?;
        if ex.frame >= ex.frames {
            // Closing ffmpeg's input lets it finish the file.
            ex.encoder.tx = None;
            return None;
        }
        let tx = ex.encoder.tx.clone()?;
        let (w, h) = ex.size;
        system_font::set_pixel_scale(h as f32 / render::VIRTUAL_HEIGHT);
        system_font::select(&self.cfg.ui_font);
        system_font::begin_frame();
        ex.game.view.kiai_effects = kiai;
        let t = ex.game.speed().map(ex.view_time());
        ex.game.set_time(t);
        ex.game.view.hud = self.cfg.hud;
        ex.game.view.hidden = self.cfg.hud.off;
        c.clear(render::VIRTUAL_HEIGHT * w as f32 / h as f32);
        ex.game.draw_playfield(c, scroll);
        if ex.settings.hud {
            ex.game.draw_hud(c);
        }
        let blended = ex.views() > 1;
        let last = ex.advance();
        Some(ExportView {
            size: (w, h),
            tx,
            brightness,
            clear: self.backdrop(true),
            blended,
            last,
        })
    }

    fn menu_screen(&self) -> Option<u8> {
        if self.scene.select_screen() {
            Some(if self.on_menu() { 0 } else { 1 })
        } else {
            self.scene.menu_screen()
        }
    }

    pub(crate) fn glitch_between_menus(&mut self, canvas: &mut Canvas, now: Instant) {
        let screen = self.menu_screen();
        let was = std::mem::replace(&mut self.menu_screen_seen, screen);
        if was.is_some() && screen.is_some() && was != screen {
            self.menu_changed_at = Some(now);
        }
        if !self.cfg.menu_glitch || !self.cfg.animations {
            return;
        }
        let ms = self
            .menu_changed_at
            .map(|at| now.saturating_duration_since(at).as_secs_f32() * 1000.0);
        canvas.glitch = ms.and_then(menu::screen_glitch);
    }

    fn draw_left_session(&mut self, c: &mut Canvas) {
        let Some(left) = &self.left_mapping else {
            return;
        };
        let menus = self.scene.is_select() || self.in_settings();
        if !menus
            || !self.mapping_ok()
            || self.startup_blocking()
            || self.changelog.is_some()
            || self.player.is_some()
        {
            return;
        }
        let joining = self.mapping_join.is_some();
        let title = &left.title;
        let text = if joining {
            tr!("going back to the mapping session {title}...", "マッピングセッション {title} に戻っています...", "возвращаюсь в совместный маппинг {title}..."; [] [title])
        } else {
            tr!("You're in the mapping session {title}  ·  click to go back", "マッピングセッション {title} に参加中  ·  クリックで戻る", "Ты в совместном маппинге {title}  ·  нажми, чтобы вернуться"; [] [title])
        };
        let text = Canvas::fit(7.0, (c.width - 120.0).max(100.0), &text);
        let (y, h) = if mobile::active() {
            (38.0, 30.0)
        } else {
            (20.0, 16.0)
        };
        let w = Canvas::text_width(7.0, &text) + 34.0;
        let x = (c.width - w) / 2.0;
        let hover = c.hovered(x, y, w - 14.0, h);
        c.round_rect(
            [x, y],
            [w, h],
            5.0,
            rgba(if hover { 0x3b3478 } else { 0x26224a }, 0.97),
            rgba(0x8b7cff, 1.0),
            1.0,
        );
        c.circle(
            x + 8.0,
            y + h / 2.0,
            2.5,
            rgba(0x8b7cff, 1.0),
            rgba(0, 0.0),
            0.0,
        );
        c.text(
            x + 14.0,
            y + (h - 7.0) / 2.0 + 1.0,
            7.0,
            rgba(0xffffff, 1.0),
            &text,
        );
        c.hit(x, y, w - 14.0, h, hit::Hit::BackToSession);
        let close_hover = c.hovered(x + w - 14.0, y, 14.0, h);
        c.text(
            x + w - 11.0,
            y + (h - 7.0) / 2.0 + 0.5,
            7.0,
            rgba(if close_hover { 0xffffff } else { 0xa8a0d8 }, 1.0),
            "x",
        );
        c.hit(x + w - 14.0, y, 14.0, h, hit::Hit::ForgetSession);
    }

    fn draw_update(&mut self, c: &mut Canvas) {
        let menus = (self.scene.is_select() || self.in_settings()) || self.scene.update_corner();
        let account_only = !menus && self.scene.account_corner();
        if (menus || account_only)
            && !self.mobile_bar()
            && !self.startup_blocking()
            && self.changelog.is_none()
            && self.player.is_none()
            && self.guide.page.is_none()
        {
            let badge = match self.updater.status() {
                update::Status::Available { name, .. } => {
                    Canvas::text_width(7.0, &update_badge(&name)) + 20.0
                }
                update::Status::Downloading => Canvas::text_width(7.0, &updating_badge(1.0)) + 20.0,
                update::Status::Installed => {
                    Canvas::text_width(7.0, &restart_update_badge()) + 20.0
                }
                _ => 0.0,
            };
            let (chip_y, chip_h, chip_pad) = if mobile::active() {
                (0.0, 34.0, 28.0)
            } else {
                (2.0, 14.0, 14.0)
            };
            let chip_text = chip_y + (chip_h - 7.0) / 2.0 + 1.0;
            let right = c.width - 8.0 - badge;
            let x = if account_only {
                right + 6.0
            } else {
                let label = tr!("what's new", "更新内容", "что нового");
                let w = Canvas::text_width(7.0, label) + chip_pad;
                let x = right - w;
                let hover = c.hovered(x, chip_y, w, chip_h);
                c.round_rect(
                    [x, chip_y],
                    [w, chip_h],
                    4.0,
                    rgba(if hover { 0x2a2a38 } else { 0x1d1d27 }, 0.95),
                    rgba(0x3a3a4e, 1.0),
                    1.0,
                );
                c.text(
                    x + chip_pad / 2.0,
                    chip_text,
                    7.0,
                    rgba(if hover { 0xffffff } else { 0xc8c8d8 }, 1.0),
                    label,
                );
                c.hit(x, chip_y, w, chip_h, hit::Hit::Changelog);
                x
            };
            let relax = self.cfg.mods.relax();
            let me = if relax { self.me_relax } else { self.me };
            let (name, rest) = match (&self.mp_menu.account, me) {
                (Some(name), Some((pp, rank))) => (
                    name.clone(),
                    format!(
                        "  {}{pp:.0} pp{}",
                        if relax { "RX " } else { "" },
                        rank.map(|r| format!("  #{r}")).unwrap_or_default()
                    ),
                ),
                (Some(name), None) => (name.clone(), String::new()),
                (None, _) => (
                    tr!("log in", "ログイン", "войти").to_string(),
                    String::new(),
                ),
            };
            let pic = if self.mp_menu.account.is_some() {
                12.0
            } else {
                0.0
            };
            let name_w = social::styled_name_width(&name, 7.0);
            let aw = name_w + Canvas::text_width(7.0, &rest) + 14.0 + pic;
            let ax = x - 6.0 - aw;
            let hover = c.hovered(ax, chip_y, aw, chip_h);
            c.round_rect(
                [ax, chip_y],
                [aw, chip_h],
                4.0,
                rgba(if hover { 0x2a2a38 } else { 0x1d1d27 }, 0.95),
                rgba(
                    if self.mp_menu.account.is_some() {
                        accent()
                    } else {
                        0x3a3a4e
                    },
                    1.0,
                ),
                1.0,
            );
            if pic > 0.0 {
                c.avatar(&name, ax + 9.0, chip_y + chip_h / 2.0, 4.5, accent(), 1.0);
            }
            let white = rgba(0xffffff, 1.0);
            let nw = social::styled_name(c, ax + 7.0 + pic, chip_text, 7.0, &name, white, name_w);
            c.text(
                ax + 7.0 + pic + nw,
                chip_text,
                7.0,
                rgba(0xff8ad8, 1.0),
                &rest,
            );
            c.hit(ax, chip_y, aw, chip_h, hit::Hit::Account);
        }
        let text = match self.updater.status() {
            update::Status::Available { name, .. } => update_badge(&name),
            update::Status::Downloading => updating_badge(self.updater.progress()),
            update::Status::Installed => restart_update_badge(),
            _ => return,
        };
        if self.in_song() || self.startup_blocking() {
            return;
        }
        let w = Canvas::text_width(7.0, &text) + 14.0;
        let x = c.width - 8.0 - w;
        let hover = c.hovered(x, 2.0, w, 14.0);
        c.round_rect(
            [x, 2.0],
            [w, 14.0],
            4.0,
            rgba(if hover { 0x2f8f4a } else { 0x1f6b36 }, 0.95),
            rgba(0x86E05A, 1.0),
            1.0,
        );
        c.text(x + 7.0, 5.5, 7.0, rgba(0xffffff, 1.0), &text);
        c.hit(x, 2.0, w, 14.0, hit::Hit::Update);
    }

    fn draw_drag_hover(&self, canvas: &mut Canvas, now: Instant) {
        let Some(since) = self.drag_hover else { return };
        let a = (now.saturating_duration_since(since).as_secs_f32() / 0.12).min(1.0);
        let (w, h) = (canvas.width, render::VIRTUAL_HEIGHT);
        canvas.rect(0.0, 0.0, w, h, rgba(0x000000, 0.6 * a));
        canvas.round_rect(
            [24.0, 24.0],
            [w - 48.0, h - 48.0],
            16.0,
            rgba(0x000000, 0.0),
            rgba(accent(), 0.9 * a),
            2.5,
        );
        let drop = tr!(
            "Drop .osz, .olz or .rsz maps to add them",
            ".osz、.olz、.rszの譜面をドロップで追加",
            "Бросьте карты .osz, .olz или .rsz, чтобы добавить"
        );
        canvas.text_centered(
            w / 2.0,
            h / 2.0 - 22.0,
            18.0,
            rgba(0xffffff, a),
            &Canvas::fit(18.0, w - 64.0, drop),
        );
        let dir = self.songs_dir.display();
        let to = Canvas::fit(
            9.0,
            w - 96.0,
            &tr!("into {dir}", "追加先: {dir}", "в {dir}"; [] [dir]),
        );
        canvas.text_centered(w / 2.0, h / 2.0 + 14.0, 9.0, rgba(0x9a9ab0, a), &to);
    }

    fn draw_touch_zones(&self, c: &mut Canvas, now: Instant) {
        mobile::draw_pause_button(c, self.calibration_run().is_some());
        let col_w = c.width / 4.0;
        let h = render::VIRTUAL_HEIGHT;
        for (col, key) in self.cfg.touch_layout.keys().into_iter().enumerate() {
            let colours = crate::game::note_colours();
            let color = if key == 0 || key == 3 {
                colours.kat()
            } else {
                colours.don()
            };
            let x = col as f32 * col_w;
            let flash = self.touch_flash[col]
                .map(|t| 1.0 - (now.saturating_duration_since(t).as_secs_f32() / 0.15).min(1.0))
                .unwrap_or(0.0);
            if flash > 0.0 {
                c.rect(x, 0.0, col_w, h, rgba(color, 0.10 * flash));
            }
            c.rect(
                x + 2.0,
                h - 6.0,
                col_w - 4.0,
                6.0,
                rgba(color, 0.35 + 0.5 * flash),
            );
        }
    }

    #[cfg(target_os = "android")]
    fn typing_line(&self) -> Option<(String, String)> {
        if let Some((_, text)) = self
            .settings_ui
            .dropdown
            .as_ref()
            .and_then(|d| d.editing.as_ref())
        {
            return Some(("Size".into(), text.clone()));
        }
        if let Some(e) = self
            .settings_ui
            .editing
            .as_ref()
            .filter(|_| self.in_settings())
        {
            return Some((e.item.label().into(), e.text.clone()));
        }
        if let Some(seed) = &self.random_setup {
            return Some(("Random seed".into(), seed.clone()));
        }
        if let Some(t) = self.universe_setup.as_ref().and_then(|u| u.typing.as_ref()) {
            return Some(match t {
                multiverse::Typing::Colours(s) => ("Colours".into(), s.clone()),
                multiverse::Typing::Name(s) => ("Preset name".into(), s.clone()),
            });
        }
        if self.social_keys() {
            let label = match self.social.row(self.mp.is_some()) {
                social::Row::AddFriend => "Add friend",
                social::Row::Search => "Search players",
                _ => "Message",
            };
            return Some((label.into(), self.social.input.clone()));
        }
        if self.scene.screen_is::<MpMenu>() {
            use multiplayer::Row;
            return match self.mp_menu.row() {
                r @ Row::User => Some((
                    self.mp_menu.field_label(r).unwrap_or_default().into(),
                    self.mp_menu.user.clone(),
                )),
                r @ Row::Password => Some((
                    self.mp_menu.field_label(r).unwrap_or_default().into(),
                    "*".repeat(self.mp_menu.password.chars().count()),
                )),
                r @ Row::Email => Some((
                    self.mp_menu.field_label(r).unwrap_or_default().into(),
                    self.mp_menu.email.clone(),
                )),
                r @ Row::Code => Some((
                    self.mp_menu.field_label(r).unwrap_or_default().into(),
                    self.mp_menu.code.clone(),
                )),
                Row::NewPassword => Some((
                    "Lobby password".into(),
                    "*".repeat(self.mp_menu.new_password.chars().count()),
                )),
                Row::JoinPassword => Some((
                    "Lobby password".into(),
                    "*".repeat(self.mp_menu.join_password.chars().count()),
                )),
                _ => None,
            };
        }
        if let Some(typed) = self
            .mp
            .as_ref()
            .and_then(|s| s.chat_input.as_ref())
            .filter(|_| self.in_lobby() || self.event_chat_open())
        {
            return Some(("Chat".into(), typed.clone()));
        }
        if let Some(typed) = self
            .mp
            .as_ref()
            .and_then(|s| s.edit_password.as_ref())
            .filter(|_| self.in_lobby())
        {
            return Some(("New lobby password".into(), typed.clone()));
        }
        None
    }

    #[cfg(target_os = "android")]
    fn draw_typing(&self, c: &mut Canvas) {
        let Some((label, text)) = self.typing_line() else {
            return;
        };
        c.rect(0.0, 0.0, c.width, 30.0, rgba(0x15151d, 1.0));
        c.rect(0.0, 30.0, c.width, 1.0, rgba(render::accent(), 1.0));
        let lw = c.text(16.0, 10.5, 9.0, rgba(render::accent(), 1.0), &label);
        let x = 16.0 + lw + 12.0;
        c.text(
            x,
            10.0,
            10.0,
            rgba(0xffffff, 1.0),
            &Canvas::fit_end(10.0, c.width - x - 16.0, &format!("{text}_")),
        );
        c.hit(0.0, 0.0, c.width, 31.0, hit::Hit::TextField);
    }

    pub(crate) fn dims_background(&self) -> bool {
        self.scene.is_play() || self.scene.dims_background()
    }

    pub(crate) fn backdrop(&self, in_song: bool) -> [f64; 3] {
        if in_song && self.cfg.bg_dim_black {
            [0.0; 3]
        } else {
            render::clear_colour()
        }
    }

    pub(crate) fn area_backdrop(&self, see_through: bool) -> layout::AreaBackdrop {
        if see_through {
            layout::AreaBackdrop::SeeThrough
        } else if self.dims_background() && self.bg_brightness <= 0.0 {
            layout::AreaBackdrop::Cleared
        } else {
            layout::AreaBackdrop::CoverBg
        }
    }

    pub(crate) fn background_blur(&self) -> f32 {
        if self.shot_view.is_some() {
            return 0.0;
        }
        let look = !self.select.legacy
            && !self.select.classic
            && !mobile::active()
            && self.scene.is_select();
        let select = match &self.menu_shift {
            Some(shift) if look => menu_shift::phases(shift.t()).cam,
            _ if look && !self.on_menu() => 1.0,
            _ => 0.0,
        };
        self.idle.amount().max(select)
    }

    pub(crate) fn build_frame(
        &mut self,
        canvas: &mut Canvas,
        now: Instant,
        width: f32,
    ) -> Option<String> {
        let timing = self.begin_frame(now);
        self.sync_canvas(canvas, now, width, timing.dt);
        self.advance_polls(canvas, now);
        self.update_preview_and_select(now);
        self.poll_background(now);
        let mut meta = self.prepare_screen_frame(now);
        let outputs = self.draw_screen_pass(canvas, now, &timing, &mut meta);
        if let Some(s) = self.apply_screen_outputs(outputs) {
            self.apply_scene_transition(s);
        }
        self.draw_frame_overlays(canvas, now);
        meta.capture
    }

    fn begin_frame(&mut self, now: Instant) -> FrameTiming {
        if let Some(a) = &mut self.audio {
            a.poll_recovery(now);
        }
        self.drop_finished_play();
        lang::set(self.cfg.language);
        self.poll_skin_names();
        library::set_original_names(self.cfg.original_names);
        system_font::select(&self.cfg.ui_font);
        system_font::begin_frame();
        let last = render::theme();
        render::set_frame_theme(Some(render::Theme {
            accent: self.cfg.accent,
            animations: self.cfg.animations,
            legacy_menu: !self.cfg.main_menu,
            pulse: last.pulse,
            kiai: last.kiai,
            season: season::resolve(self.cfg.seasonal_theme, self.season_date),
            new_year_greeting: season::greeting_for(self.cfg.seasonal_theme, self.season_date),
        }));
        game::set_frame_look(Some(game::Look {
            hide_great: self.cfg.hide_great,
            hit_flash: self.cfg.hit_flash,
            hit_fly_style: self.cfg.hit_fly_style,
            black_lane: self.cfg.black_lane,
            true_notes: self.cfg.true_notes,
            note_colours: self.cfg.note_colours,
            lane_colour: None,
        }));
        self.select.legacy = !self.cfg.main_menu;
        self.select.classic = self.cfg.legacy_menu && !self.select.legacy;
        self.select.to_menu = self.mp.is_none() && !self.picking_lobby_map;
        self.select.covered = self.customization_tab().is_some();
        let in_song = self.in_song();
        if let Some(info) = &self.mapinfo {
            info.hold(in_song);
        }
        let browsing = self.scene.is_select() && !self.on_menu() && self.select.flying();
        self.hasher.hold(in_song);
        self.hasher.take_in(&self.library);
        self.pictures.hold(in_song || browsing);
        self.card_pictures.hold(in_song || browsing);
        self.refresh_play_offset();
        self.follow_map_skin();
        if self.volume_save_at.is_some_and(|at| now >= at) {
            self.volume_save_at = None;
            self.cfg.save();
        }
        if self
            .window_resized_at
            .is_some_and(|t| now.saturating_duration_since(t) > Duration::from_secs(1))
        {
            self.window_resized_at = None;
            self.cfg.save();
        }
        let visual_offset = self.visual_offset();
        let hidden = if self.cfg.interface_hidden {
            self.cfg.interface_hides
        } else {
            hud::Parts::NONE
        }
        .with(self.cfg.hud.off);
        let dt = now.duration_since(self.stats.last).as_secs_f64() * 1000.0;
        self.stats.last = now;
        self.stats.frames += 1;
        self.stats.worst_acc = self.stats.worst_acc.max(dt);
        let span = now.duration_since(self.stats.window_start).as_secs_f64();
        if span >= 0.5 {
            self.stats.fps = self.stats.frames as f64 / span;
            self.stats.worst_ms = self.stats.worst_acc;
            self.stats.frames = 0;
            self.stats.worst_acc = 0.0;
            self.stats.window_start = now;
        }
        FrameTiming {
            visual_offset,
            hidden,
            dt,
        }
    }

    fn sync_canvas(&mut self, canvas: &mut Canvas, now: Instant, width: f32, dt: f64) {
        // Drop the canvas handles first so `Arc::make_mut` updates slot and colour maps in place.
        canvas.avatar_slots = Arc::clone(&self.empty_slots.ids);
        canvas.picture_slots = Arc::clone(&self.empty_slots.pictures);
        canvas.card_slots = Arc::clone(&self.empty_slots.ids);
        canvas.card_colours = Arc::clone(&self.empty_slots.colours);
        self.avatars.update(&canvas.avatars_wanted);
        let picture_dir = self.picture_dir();
        let mut budget = UPLOAD_BUDGET;
        self.pictures.update_within(
            picture_dir.as_deref(),
            &canvas.pictures_wanted,
            &canvas.pictures_preload,
            &canvas.picture_times,
            &canvas.picture_paths,
            &mut budget,
        );
        self.card_pictures
            .update_within(&canvas.cards_wanted, &mut budget);
        canvas.clear(width);
        canvas.input_editor = self
            .sync_text_input()
            .map(|field| (field, self.text_input.view()));
        canvas.avatar_slots = self.avatars.slots();
        canvas.picture_slots = self.pictures.slots();
        canvas.card_slots = self.card_pictures.slots();
        canvas.card_colours = self.card_pictures.colours();
        canvas.mouse = self.mouse_virtual();
        canvas.dt_ms = (dt as f32).clamp(0.0, 100.0);
        self.mob.begin_frame();
        self.mobile_long_press(now);
        self.glitch_between_menus(canvas, now);
    }

    fn advance_polls(&mut self, canvas: &Canvas, now: Instant) {
        let idle_allowed = self.idle_allowed();
        self.idle
            .update(now, canvas.dt_ms, idle_allowed, self.cfg.idle_minutes);
        tko::set_calm(self.cfg.calm_maps);
        let kind = self.scene.kind();
        if self.scene_kind != Some(kind) {
            self.scene_kind = Some(kind);
            self.scene_since = now;
            self.note_scene_for_crashes();
        }
        self.frame_clip = None;
        #[cfg(target_os = "android")]
        self.poll_android_media(now);
        self.poll_scan();
        self.poll_folder_pick();
        self.poll_data_move();
        if self.journey.active && self.scene.is_select() {
            self.journey.stop();
        }
    }

    #[cfg(target_os = "android")]
    fn poll_android_media(&mut self, now: Instant) {
        self.update_keyboard();
        let wanted = self.music_goes_on() && (!self.music_paused || self.backgrounded);
        if wanted != self.music_service {
            self.music_service = wanted;
            android::keep_music(wanted);
        }
        for (what, ms) in android::take_media() {
            match what {
                0 => self.set_music_paused(!self.music_paused),
                1 => self.music_step(1),
                2 => self.music_step(-1),
                _ => {
                    self.preview.seek_music(ms as f64, self.audio.as_ref());
                    if let Some(sent) = &mut self.media_sent {
                        (sent.1, sent.2) = (ms as f64, now);
                    }
                }
            }
        }
        self.tell_media_controls(now);
        let upright = self.player.is_some();
        if upright != self.may_turn {
            self.may_turn = upright;
            android::allow_portrait(upright);
        }
    }

    fn update_preview_and_select(&mut self, now: Instant) {
        let browsing = self.scene.previews_remote();
        let in_journey = self.scene.screen_is::<screens::journey::JourneyScreen>();
        let journey_index = if in_journey {
            self.journey.current_library_index(&self.library)
        } else {
            None
        };
        let cached_path = if in_journey {
            self.journey.current().and_then(|q| match &q.source {
                crate::journey::MapSource::Cached { entry, .. } => Some(entry.path.clone()),
                _ => None,
            })
        } else {
            None
        };
        if cached_path != self.journey.preview_cached {
            if cached_path.is_some() {
                self.preview.forget();
            }
            self.journey.preview_cached = cached_path;
        }
        let journey_cached_entry = if in_journey {
            self.journey.current().and_then(|q| match &q.source {
                crate::journey::MapSource::Cached { entry, .. } => Some(entry.as_ref()),
                _ => None,
            })
        } else {
            None
        };
        let use_alt_source = browsing || journey_cached_entry.is_some();
        if use_alt_source != self.preview_remote {
            self.preview_remote = use_alt_source;
            self.preview.forget();
        }
        let lobby_preview = !mobile::active()
            && self.scene.room_lobby()
            && self
                .mp
                .as_ref()
                .is_some_and(|s| !s.mapguessr && s.map_entry.is_some());
        let event_preview = (self.scene.screen_is::<Lobby>() || self.scene.screen_is::<MpWait>())
            && self
                .last_man_preview_map()
                .is_some_and(|(_, entry)| entry.is_some());
        let in_select = self.in_song_select() || in_journey || lobby_preview || event_preview;
        let in_menu = in_select
            || self
                .scene
                .screen_as::<ResultsScreen>()
                .is_some_and(|r| r.results.opened.is_some() && r.results.music.is_none())
            || self.behind_settings().is_some_and(|prev| {
                prev.is_select()
                    || prev.room_lobby()
                    || prev.screen_is::<Preview>()
                    || prev.screen_is::<screens::journey::JourneyScreen>()
            })
            || self.scene.tab().is_some();
        let (entries, selected): (&[library::Entry], Option<usize>) = if browsing {
            (&self.browse.remote, self.browse.shown)
        } else if let Some(entry) = journey_cached_entry {
            (std::slice::from_ref(entry), Some(0))
        } else if in_journey {
            (&self.library, journey_index)
        } else {
            (&self.library, self.preview_target())
        };
        let rate = self.preview_rate();
        self.preview.kiai_effects = self.cfg.kiai_effects;
        self.preview.hide_drum = !self.cfg.preview_drum;
        self.preview.own_background = self
            .behind_settings()
            .unwrap_or(&self.scene)
            .shows_own_background();
        self.preview.autoplay = self.cfg.autoplay;
        self.preview.player = self.player.is_some();
        self.preview.menu = self.on_menu();
        self.preview.from_top &= self.preview.menu;
        let in_menu = in_menu && !self.startup_blocking();
        self.preview.mods = if event_preview {
            self.last_man_preview_map()
                .map_or(Mods::NONE, |(map, _)| Mods::from_list(&map.mods))
        } else {
            self.shown_mods()
        };
        self.preview.autoplay_hidden = self.scene.is_select()
            && !self.on_menu()
            && !self.select.legacy
            && !self.select.classic
            && !mobile::active()
            && !self.column_preview;
        self.preview.update(
            now,
            entries,
            selected,
            self.audio.as_ref(),
            in_menu,
            in_select,
            self.play_offset,
            rate,
        );
        self.stars.poll();
        self.stars.set_mods(self.cfg.mods, self.cfg.scroll_speed);
        let play_rate = self.play_speed().0;
        let behind = if self.cfg.legacy_menu {
            self.on_menu()
        } else {
            self.scene.is_select()
        };
        if self.cfg.menu_notes && behind {
            self.ensure_library_indices();
            let playing = self.preview_target();
            let folder_entries = playing
                .and_then(|i| self.library.get(i))
                .and_then(|e| e.path.parent())
                .and_then(|p| self.library_indices.folder_entries(p));
            self.menu_notes.update_in(
                playing,
                &self.library,
                folder_entries,
                &mut self.stars,
                play_rate,
            );
        }
        if let (true, Some(i)) = (self.scene.screen_is::<Preview>(), selected) {
            self.stars.request(i, &self.library[i].path, play_rate);
        }
        if self.scene.is_select() {
            self.poll_set_status(now);
            for i in self.select.selected_set() {
                self.stars.request(i, &self.library[i].path, play_rate);
            }
            let (stars, rate) = (&self.stars, play_rate);
            self.select
                .sort_selected_set(&self.library, &|i| stars.get(i, rate));
            self.select.remember_selection(&self.library);
        } else if in_journey {
            self.poll_set_status(now);
        }
        let has_bg = self.preview.has_background;
        self.bg_brightness = if !has_bg {
            0.0
        } else if self.dims_background() {
            1.0 - self.cfg.bg_dim
        } else if self.on_menu() {
            if self.player.is_some() { 0.25 } else { 0.5 }
        } else if self.scene.is_select() && !self.select.legacy && !self.select.classic {
            SELECT_BG_BRIGHTNESS
        } else {
            self.scene.background_dim().unwrap_or(0.35)
        };
        self.bg_brightness *= 1.0 - idle::DARKEN * self.idle.amount();
    }

    fn poll_background(&mut self, now: Instant) {
        self.poll_multiplayer(now);
        self.track_play();
        self.poll_retry(now);
        self.poll_restart_delay(now);
        self.poll_replay_speed();
        if self.preview.held && !self.scene.screen_is::<Preview>() {
            self.toggle_preview_held();
        }
        if self.cfg.check_updates {
            self.updater.check_every(UPDATE_CHECK_EVERY);
        }
        self.poll_startup_update(now);
        self.poll_restarting(now);
        if matches!(self.updater.status(), update::Status::Installed) {
            if !self.update_ready_notified
                && self.startup_update.is_none()
                && self.restarting.is_none()
            {
                self.update_ready_notified = true;
                self.toast(
                    tr!(
                        "update ready; press Ctrl+U or click the badge to restart",
                        "アップデート準備完了; Ctrl+Uまたはバッジをクリックして再起動",
                        "обновление готово; нажми Ctrl+U или значок для перезапуска"
                    )
                    .into(),
                );
            }
        } else {
            self.update_ready_notified = false;
        }
        self.poll_downloads();
        self.poll_tja_imports();
        self.journey_poll_saves();
        self.poll_score_link();
        self.poll_set_link();
        self.poll_set_check(now);
        self.poll_sorting();
        self.update_presence();
        if let Some(ex) = &self.export {
            match ex.encoder.done.try_recv() {
                Ok(Ok(path)) => {
                    self.export = None;
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if let Some(v) = self.scene.screen_mut::<VideoEdit>() {
                        v.status = format!("saved \"{name}\" in the videos folder");
                        v.last_video = Some(path);
                    }
                    self.toast("video saved".into());
                }
                Ok(Err(e)) => {
                    self.export = None;
                    if let Some(v) = self.scene.screen_mut::<VideoEdit>() {
                        v.status = format!("export failed: {e}");
                    }
                }
                Err(_) => {}
            }
        }
        self.browse.poll(now);
    }

    fn prepare_screen_frame(&mut self, now: Instant) -> ScreenFrameMeta {
        let mut capture: Option<String> = None;
        if std::mem::take(&mut self.screenshot_due) {
            capture = Some(SCREENSHOT.to_string());
        }
        let preview_target = self.preview_target();
        let lobby_download = self.lobby_download_status();
        let lobby_host = self.mp.as_ref().is_some_and(|s| s.is_host() && !s.in_match);
        let size_label = if self.scene.screen_is::<Preview>() {
            format!("Playfield {}", self.playfield_label())
        } else {
            String::new()
        };
        if self.editor_back.is_some() && self.scene.is_select() {
            let why = std::mem::take(&mut self.status);
            self.back_to_editor();
            if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>()
                && !why.is_empty()
            {
                view.status = why;
            }
        }
        let elapsed = now.duration_since(self.started).as_secs_f64() * 1000.0;
        self.apply_debug_env_scenes();
        self.run_input_script(now, elapsed);
        if self.wall_shots.last().is_some_and(|&t| elapsed >= t) {
            capture = Some(format!("wall-{:.0}.png", self.wall_shots.pop().unwrap()));
        }
        if self.shots.is_some() && self.stats.frames > 5 {
            let screen = if self.scene.select_screen() {
                Some("select")
            } else if self.scene.screen_is::<ResultsScreen>() {
                Some("results")
            } else {
                None
            };
            if let Some(name) = screen
                && let Some(pos) = self.pending_screen_shots.iter().position(|&s| s == name)
            {
                self.pending_screen_shots.remove(pos);
                capture = Some(format!("{name}.png"));
                if name == "results" && self.exit_when_done {
                    self.quit = true;
                }
            }
        }
        if !(self.scene.is_select()
            || self.in_lobby()
            || self.scene.screen_is::<screens::journey::JourneyScreen>())
        {
            self.mod_select = None;
        }
        if self.pick_to_edit && (self.main_menu.is_some() || !self.scene.is_select()) {
            self.pick_to_edit = false;
        }
        if self.scene.is_play() || self.scene.closes_main_menu() {
            self.main_menu = None;
        }
        if self.guide.after.is_some()
            && self.calibration_run().is_none()
            && !self.scene.calibrating()
        {
            self.guide.page = self.guide.after.take();
        }
        if !self.on_menu() {
            if let Some(m) = &mut self.main_menu {
                m.cancel_leaving();
            }
            self.close_player();
            if self.music_paused
                && self.scene.is_select()
                && self.main_menu.is_none()
                && self.mp.is_none()
                && !self.picking_lobby_map
            {
                self.set_music_paused(false);
            }
        }
        if self.preview.take_finished() {
            match self.player.as_ref().map(|p| p.list.repeat) {
                Some(playlist::Repeat::One) => {
                    self.preview.seek_music(0.0, self.audio.as_ref());
                }
                Some(_) => self.music_step(1),
                None if self.on_menu() => {
                    self.music_step(1);
                    self.preview.from_top = true;
                }
                None => {}
            }
        }
        if let Some(p) = self
            .player
            .as_mut()
            .filter(|p| p.library_len != self.library.len())
        {
            let entry = p.list.entry();
            p.rebuild(&self.library, entry, fresh_seed());
        }
        self.poll_media();
        if let Some(item) = self.main_menu.as_mut().and_then(menu::Menu::ready) {
            self.menu_open(item);
        }
        let on_menu = self.on_menu();
        if !self.scene.is_select() {
            self.menu_shift = None;
            self.select.menu = None;
            self.list_drag = None;
            self.select.cancel_drag();
        }
        // Drawn again below if still watching a replay (after scripted input, which must see the
        // last frame's bar like real input does).
        self.replay_bar = None;
        let scene = self.scene.kind();
        if self.shown_scene.is_some_and(|s| s != scene)
            && !self.in_song()
            && !self.scene.is_play()
            && !self.loading_song()
        {
            self.screen_fade = Some(0.0);
        }
        self.shown_scene = Some(scene);
        let playing = !self.music_paused && !self.in_song();
        let phase = self
            .preview
            .beat()
            .filter(|b| b.1 > 1.0 && playing)
            .map(|(into, len)| (into / len).rem_euclid(1.0) as f32);
        style::set_beat(
            phase,
            playing && self.cfg.kiai_effects && self.preview.kiai(),
        );
        ScreenFrameMeta {
            capture,
            preview_target,
            lobby_download,
            lobby_host,
            size_label,
            on_menu,
        }
    }

    fn apply_debug_env_scenes(&mut self) {
        if let Some(path) = std::env::var_os("TAIKO_EDIT")
            && self.scene.is_select()
            && !self.library.is_empty()
        {
            static ONCE: AtomicBool = AtomicBool::new(false);
            if !ONCE.swap(true, Ordering::Relaxed) {
                let path = PathBuf::from(path);
                let entry = self
                    .library
                    .iter()
                    .position(|e| e.path == path)
                    .unwrap_or(0);
                self.open_editor_at(path, entry);
            }
        }
        if let Some(spec) = std::env::var_os("TAIKO_HOME")
            && self.scene.is_select()
            && !self.startup_blocking()
        {
            static ONCE: AtomicBool = AtomicBool::new(false);
            if !ONCE.swap(true, Ordering::Relaxed) {
                let spec = spec.to_string_lossy().into_owned();
                let (song, page) = spec.split_once('|').unwrap_or((&spec, ""));
                self.open_editor_home();
                let rate = self.audio.as_ref().map(|a| a.rate);
                if let Some(h) = self.scene.screen_mut::<EditorHome>() {
                    if !song.is_empty() {
                        h.home.dropped(PathBuf::from(song), rate);
                    }
                    h.home.debug_page(page);
                }
            }
        }
    }

    fn run_input_script(&mut self, now: Instant, elapsed: f64) {
        let Some(mut script) = self.input_script.take() else {
            return;
        };
        for action in script.due(elapsed) {
            match action {
                debug::Action::Key(code) => self.key(code, false, None, now, None),
                debug::Action::Shot => self.screenshot_due = true,
                debug::Action::Wheel(n) => self.wheel(n),
                debug::Action::Drag {
                    corner,
                    dx,
                    dy,
                    hold,
                } => self.simulate_drag(corner, dx, dy, hold),
                debug::Action::Release => self.mouse_button(false, None),
                debug::Action::ClickGraph(f) => {
                    if let Some([gx, gy, gw, gh]) = self.preview.graph_rect() {
                        let k = self.window_h as f64 / render::VIRTUAL_HEIGHT as f64;
                        self.mouse = (((gx + gw * f) as f64) * k, ((gy + gh / 2.0) as f64) * k);
                        self.mouse_button(true, None);
                        self.mouse_button(false, None);
                    }
                }
                debug::Action::SeekBy(ms) => self.preview.seek_by(ms, self.audio.as_ref()),
                debug::Action::Click(x, y) => {
                    let k = self.window_h as f64 / render::VIRTUAL_HEIGHT as f64;
                    self.mouse_moved(x as f64 * k, y as f64 * k);
                    self.mouse_button(true, None);
                    self.mouse_button(false, None);
                }
                debug::Action::RightDown(x, y) | debug::Action::RightMove(x, y) => {
                    let k = self.window_h as f64 / render::VIRTUAL_HEIGHT as f64;
                    if matches!(action, debug::Action::RightDown(..)) {
                        self.mouse = (x as f64 * k, y as f64 * k);
                        self.right_button(true);
                    } else {
                        self.mouse_moved(x as f64 * k, y as f64 * k);
                    }
                }
                debug::Action::RightUp => self.right_button(false),
                debug::Action::LeftDown(x, y) => {
                    let k = self.window_h as f64 / render::VIRTUAL_HEIGHT as f64;
                    self.mouse_moved(x as f64 * k, y as f64 * k);
                    self.mouse_button(true, None);
                }
                debug::Action::LeftMove(x, y) => {
                    let k = self.window_h as f64 / render::VIRTUAL_HEIGHT as f64;
                    self.mouse_moved(x as f64 * k, y as f64 * k);
                }
                debug::Action::LeftUp => self.mouse_button(false, None),
                debug::Action::CtrlKey(code) => {
                    self.modifiers_ctrl = true;
                    self.key(code, false, None, now, None);
                    self.modifiers_ctrl = false;
                }
                debug::Action::Type(text) => {
                    for ch in text.chars() {
                        self.key(KeyCode::KeyA, false, Some(&ch.to_string()), now, None);
                    }
                }
                debug::Action::ShiftKey(code) => {
                    self.modifiers_shift = true;
                    self.key(code, false, None, now, None);
                    self.modifiers_shift = false;
                }
                debug::Action::AltWheel(n) => {
                    self.modifiers_alt = true;
                    self.wheel(n);
                    self.modifiers_alt = false;
                }
            }
        }
        self.input_script = Some(script);
    }

    fn draw_screen_pass(
        &mut self,
        canvas: &mut Canvas,
        now: Instant,
        timing: &FrameTiming,
        meta: &mut ScreenFrameMeta,
    ) -> ScreenOutputs {
        let mut next: Option<Scene> = None;
        let mut editor_reload: Option<(usize, f64)> = None;
        let mut editor_test: Option<(usize, Option<f64>)> = None;
        let mut test_over = false;
        let mut fail_restart = false;
        let mut editor_folder: Option<PathBuf> = None;
        let mut editor_renamed: Option<(PathBuf, PathBuf)> = None;
        let mut folder_news: Option<folder_watch::Changes> = None;
        let mut editor_new_diff: Option<(PathBuf, usize, bool)> = None;
        let mut editor_open: Option<(PathBuf, usize, Option<String>)> = None;
        let mut home_out: Option<editor::home::Out> = None;
        let frame = screens::screen::Frame {
            now,
            preview_target: meta.preview_target,
            lobby_host: meta.lobby_host,
            size_label: &meta.size_label,
            lobby_download: meta.lobby_download.clone(),
            visual_offset: timing.visual_offset,
            hidden: timing.hidden,
            on_menu: meta.on_menu,
            dt: timing.dt,
        };
        if let Some(s) = self.draw_screen(canvas, &frame) {
            next = Some(s);
        }
        if let Some(h) = self.scene.screen_mut::<EditorHome>() {
            home_out = h.out.take();
        }
        if let Some(p) = self.scene.screen_mut::<PlayScreen>() {
            let out = std::mem::take(&mut p.out);
            if out.capture.is_some() {
                meta.capture = out.capture;
            }
            test_over = out.test_over;
            fail_restart = out.fail_restart;
        }
        if let Some(e) = self.scene.screen_mut::<MapEditor>() {
            let out = std::mem::take(&mut e.out);
            editor_reload = out.reload;
            editor_test = out.test;
            editor_folder = out.folder;
            editor_renamed = out.renamed;
            folder_news = out.folder_news;
            editor_new_diff = out.new_diff;
            editor_open = out.open;
        }
        if let Some(ms) = &mut self.screen_fade {
            *ms += canvas.dt_ms;
            let k = (*ms / menu::FADE_MS).min(1.0);
            if k >= 1.0 || !self.cfg.animations {
                self.screen_fade = None;
            } else {
                let w = canvas.width;
                canvas.rect(
                    0.0,
                    0.0,
                    w,
                    render::VIRTUAL_HEIGHT,
                    rgba(0x000000, 1.0 - k * k * (3.0 - 2.0 * k)),
                );
            }
        }
        if self.grip.is_some() {
            layout::draw_guides(canvas, &self.guides);
        }
        if self.touch_used && self.touch_drums() {
            self.draw_touch_zones(canvas, now);
        }
        if self.cfg.show_playfield_size
            && !mobile::active()
            && (self.scene.plays_song() || self.calibration_run().is_some())
        {
            let text = self.playfield_label();
            let tw = Canvas::text_width(7.0, &text);
            canvas.text_right(canvas.width - 8.0, 468.0, 7.0, rgba(0x8a8aa0, 0.85), &text);
            self.readout_rect = Some([canvas.width - 8.0 - tw - 4.0, 464.0, tw + 8.0, 15.0]);
        } else {
            self.readout_rect = None;
        }
        self.draw_mobile_rate(canvas);
        self.draw_layers(app::overlays::DrawPass::Mods, canvas, now);
        if self.settings_ui.dropdown.is_some() {
            let (groups, current, screen) = (
                self.preset_groups(),
                self.current_preset(),
                self.screen_size(),
            );
            let (saved, playfield) = (self.cfg.saved_presets.len(), self.playfield_size());
            if let Some(dd) = &mut self.settings_ui.dropdown {
                dd.draw(canvas, &groups, saved, current, screen, playfield);
            }
        }
        ScreenOutputs {
            next,
            editor_reload,
            editor_test,
            test_over,
            fail_restart,
            editor_folder,
            editor_renamed,
            folder_news,
            editor_new_diff,
            editor_open,
            home_out,
        }
    }

    fn apply_screen_outputs(&mut self, outputs: ScreenOutputs) -> Option<Scene> {
        if let Some(file) = outputs.editor_folder {
            self.show_in_folder(&file);
        }
        if let Some((from, to)) = outputs.editor_renamed {
            self.map_renamed(&from, to);
        }
        if let Some(news) = outputs.folder_news {
            self.folder_changed(news);
        }
        if let Some((entry, from)) = outputs.editor_test {
            self.start_test_play(entry, from);
        }
        if let Some((path, entry, keep)) = outputs.editor_new_diff {
            self.new_difficulty_from(&path, entry, keep);
        }
        if let Some((path, entry, note)) = outputs.editor_open {
            self.open_editor_at(path, entry);
            if let (Some(note), Some(MapEditor { view, .. })) =
                (note, self.scene.screen_mut::<MapEditor>())
            {
                view.show_upload_after_keep(note);
            }
        }
        if outputs.test_over {
            self.back_to_editor();
        }
        if outputs.fail_restart {
            self.stop_audio();
            if let Some((entry, from)) = self.scene.song_play() {
                let to = self.scene.song_play_end();
                self.retry_now_slice(entry, from, to);
            }
        }
        if let Some((entry, speed)) = outputs.editor_reload {
            let (rx, rate) = self.spawn_track_loader(entry, speed);
            if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
                view.set_track_loader(rx, rate);
            }
        }
        if let Some(out) = outputs.home_out {
            self.home_out(out);
        }
        if std::mem::take(&mut self.calibration_over) {
            self.finish_calibration();
        }
        outputs.next
    }

    fn apply_scene_transition(&mut self, next: Scene) {
        let results = next.screen_as::<ResultsScreen>();
        let music_on = results.is_some_and(|r| r.results.music.is_some());
        if music_on {
            self.preview.invalidate_audio();
        } else if results.is_some() || next.is_select() {
            self.stop_audio();
        }
        if (results.is_some() || next.is_select())
            && let (Some(sm), true) = (&mut self.smooth, self.scene.is_play())
        {
            eprintln!(
                "--- smoothness ({}) ---\n{}",
                self.present.name(),
                sm.report()
            );
            *sm = debug::Smoothness::default();
        }
        if let (Some(r), true) = (results, self.scene.is_play()) {
            let st = &r.results.stats;
            eprintln!(
                "result: {:.2}%  great {} ok {} miss {}  max combo {}  UR {:.1}  mean {:+.2} ms  rolls {}  swells {}  big {}",
                st.accuracy() * 100.0,
                st.great,
                st.ok,
                st.miss,
                st.max_combo,
                st.unstable_rate(),
                st.mean_error(),
                st.roll_ticks,
                st.swells,
                st.strong
            );
        }
        self.scene = next;
        self.drop_finished_play();
    }

    fn draw_frame_overlays(&mut self, canvas: &mut Canvas, now: Instant) {
        let fade = render::progress(self.scene_since, 160.0);
        if fade < 1.0 {
            canvas.rect(
                0.0,
                0.0,
                canvas.width,
                render::VIRTUAL_HEIGHT,
                rgba(0x121219, 0.85 * (1.0 - fade)),
            );
        }
        if self.cfg.show_fps != config::FpsOverlay::Off && !self.mobile_bar() {
            self.draw_fps_overlay(canvas);
        }
        if let Some((done, total)) = self
            .mapinfo
            .as_ref()
            .and_then(|i| i.progress(now))
            .filter(|_| !self.in_song() && !self.startup_blocking())
        {
            draw_analysis(canvas, done, total);
        }
        if let Some(t) = self.restart_delay_progress(now).or_else(|| {
            self.cfg
                .instant_restart
                .then(|| self.retry_progress(now))
                .flatten()
        }) {
            canvas.rect(0.0, 0.0, canvas.width, 480.0, rgba(0x000000, t * 0.95));
        }
        self.draw_layers(app::overlays::DrawPass::Overlays, canvas, now);
        #[cfg(target_os = "android")]
        if self.keyboard.up {
            self.draw_typing(canvas);
        }
        if !self.ime_preedit.is_empty() {
            let room = canvas.width - 72.0;
            let text = Canvas::fit_end(10.0, room, &self.ime_preedit);
            let tw = Canvas::text_width(10.0, &text);
            let x = canvas.width / 2.0 - tw / 2.0;
            canvas.round_rect(
                [x - 10.0, 344.0],
                [tw + 20.0, 24.0],
                6.0,
                rgba(0x15151d, 0.95),
                rgba(0xFFD34D, 1.0),
                1.0,
            );
            canvas.text(x, 351.0, 10.0, rgba(0xFFD34D, 1.0), &text);
            canvas.rect(x, 363.0, tw, 1.0, rgba(0xFFD34D, 0.8));
        }
        if let Some(t) = &mut self.toast {
            let until = *t.until.get_or_insert(now + t.lasts);
            if now < until {
                let a = (until.duration_since(now).as_secs_f32() / 0.3).min(1.0);
                let rise = (1.0 - render::progress(until - t.lasts, 160.0)) * 14.0;
                let room = canvas.width - 72.0;
                let size = Canvas::fit_size(12.0, 8.0, room, &t.text);
                let text = Canvas::fit(size, room, &t.text);
                let tw = Canvas::text_width(size, &text);
                let x = canvas.width / 2.0 - tw / 2.0;
                canvas.round_rect(
                    [x - 12.0, 380.0 + rise],
                    [tw + 24.0, 28.0],
                    8.0,
                    rgba(0x000000, 0.7 * a),
                    rgba(0xffffff, 0.2 * a),
                    1.0,
                );
                canvas.text(x, 394.0 - size / 2.0 + rise, size, rgba(0xffffff, a), &text);
            } else {
                self.toast = None;
            }
        }
        self.draw_update(canvas);
        self.draw_left_session(canvas);
        if self.idle.amount() > 0.0 {
            let engine = self.audio.as_ref();
            let sounding = !self.music_paused
                && self
                    .preview
                    .sounding(engine, now, &mut self.idle.spectrum.samples);
            self.idle
                .spectrum
                .update(canvas.dt_ms, sounding, engine.map_or(48_000, |a| a.rate));
        }
        let song = self.idle_song();
        let epic = self.idle_entry().is_some_and(|e| self.select.is_epic(e));
        self.idle.draw(
            canvas,
            self.preview.has_background,
            song.as_ref().map(|(t, a)| (t.as_str(), a.as_str())),
            epic,
        );
        self.draw_drag_hover(canvas, now);
        self.draw_layers(app::overlays::DrawPass::Top, canvas, now);
        self.input_regions.clone_from(&canvas.input_regions);
        std::mem::swap(&mut self.hits, &mut canvas.hits);
    }

    fn draw_fps_overlay(&self, canvas: &mut Canvas) {
        let fps_text = format!("{:.0} fps", self.stats.fps);
        let fps_w = Canvas::text_width(style::text::BODY, &fps_text);
        let pad = 7.0;
        match self.cfg.show_fps {
            config::FpsOverlay::Off => {}
            config::FpsOverlay::Simple => {
                canvas.round_rect(
                    [6.0, 6.0],
                    [fps_w + pad * 2.0, 16.0],
                    style::radius::SMALL,
                    rgba(style::tone::PANEL, 0.84),
                    rgba(0, 0.0),
                    0.0,
                );
                canvas.text(
                    6.0 + pad,
                    10.0,
                    style::text::BODY,
                    rgba(style::ink::PRIMARY, 0.92),
                    &fps_text,
                );
            }
            config::FpsOverlay::Detailed => {
                let mode = match self.present {
                    PresentChoice::Fifo => "vsync".to_string(),
                    p if self.cfg.fps_cap > 0 => {
                        format!("{} cap {}", p.name(), self.cfg.fps_cap)
                    }
                    p => p.name().to_string(),
                };
                let extra = format!(
                    "{:.2} ms  worst {:.1} ms  {mode}",
                    1000.0 / self.stats.fps.max(1.0),
                    self.stats.worst_ms
                );
                let extra_w = Canvas::text_width(style::text::BODY, &extra);
                let sep_gap = 6.0;
                let total_w = pad + fps_w + sep_gap + 1.0 + sep_gap + extra_w + pad;
                canvas.round_rect(
                    [6.0, 6.0],
                    [total_w, 16.0],
                    style::radius::SMALL,
                    rgba(style::tone::PANEL, 0.86),
                    rgba(0, 0.0),
                    0.0,
                );
                let fps_x = 6.0 + pad;
                canvas.text(
                    fps_x,
                    10.0,
                    style::text::BODY,
                    rgba(style::ink::PRIMARY, 0.92),
                    &fps_text,
                );
                let sep_x = fps_x + fps_w + sep_gap;
                canvas.rect(
                    sep_x,
                    10.0,
                    style::tone::LINE,
                    8.0,
                    rgba(style::tone::EDGE, 0.9),
                );
                canvas.text(
                    sep_x + 1.0 + sep_gap,
                    10.0,
                    style::text::BODY,
                    rgba(style::ink::SECONDARY, 0.95),
                    &extra,
                );
            }
        }
    }

    pub(crate) fn boot_log(&self) -> Vec<String> {
        let songs = match self.scan.progress() {
            Some(found) => {
                format!("songs  scanning... {} files", found.read())
            }
            None => format!("songs  {} difficulties", self.library.len()),
        };
        let audio = self
            .audio
            .as_ref()
            .map(|a| a.description.clone())
            .unwrap_or_else(|| "none (silent)".into());
        let skin = if self.cfg.skin.is_empty() {
            "built-in"
        } else {
            &self.cfg.skin
        };
        vec![
            format!("taiko.rs {}", env!("CARGO_PKG_VERSION")),
            format!("gpu    {}", self.adapter),
            format!("audio  {audio}"),
            songs,
            format!("skin   {skin}"),
            "drums  ready".into(),
        ]
    }

    #[cfg(test)]
    pub(crate) fn is_due(&self) -> bool {
        let resuming = self.game().is_some_and(|game| game.resuming().is_some());
        self.preview.is_due() || resuming || self.pending_restart.is_some()
    }

    #[cfg(test)]
    pub(crate) fn busy(&self) -> Vec<&'static str> {
        let info_pending = self.select.info.as_ref().is_some_and(|i| {
            let i = i.lock().unwrap();
            i.len() < self.library.len() || i.iter().any(Option::is_none)
        });
        let map_loading = self.scene.loading();
        let live_pp =
            self.scene.plays_song() && self.game().is_some_and(|game| game.live_pp_busy());
        [
            ("the library scan", self.scan.is_running()),
            ("the maps' analysis", info_pending),
            ("the song preview", !self.preview.is_idle()),
            ("a map loading", map_loading),
            (
                "the editor home",
                self.scene
                    .screen_as::<EditorHome>()
                    .is_some_and(|s| s.home.is_busy()),
            ),
            ("a leaderboard", self.board_fetch.is_some()),
            ("a set's update check", self.set_check.is_some()),
            ("the loved list", self.loved_call.is_some()),
            ("the EPIC list", self.epic_call.is_busy()),
            ("the custom maps' call", self.custom_call.is_busy()),
            ("osu!.db", self.osudb_rx.is_busy()),
            ("the pp backfill", self.pp_backfill.is_busy()),
            ("the player's profile", self.me_fetch.is_busy()),
            (
                "the medals",
                self.medals
                    .as_ref()
                    .is_some_and(|v| matches!(v.state, medals::State::Loading(_))),
            ),
            ("a score's submit", !self.submits.is_empty()),
            ("the installed skins", self.skin_names_job.is_busy()),
            ("the lobby map's lookup", self.lobby_lookup.is_busy()),
            ("the folder dialog", self.folder_pick.is_busy()),
            ("the data move", self.data_move.is_some()),
            (
                "a screenshot",
                self.shot_upload.is_some()
                    || self.shot_view.as_ref().is_some_and(|v| v.rx.is_busy()),
            ),
            (
                "a map link",
                self.set_link.as_ref().is_some_and(SetLink::is_busy),
            ),
            (
                "a score link",
                self.score_link.as_ref().is_some_and(|l| l.fetch.is_busy()),
            ),
            ("the replay's music", self.replay_speed_rx.is_busy()),
            ("the live pp", live_pp),
            ("the map hashes", self.hasher.is_busy()),
            ("the selected map's pp", self.potentials.is_busy()),
            ("the pp simulator", self.sim_pp_job.is_busy()),
            ("the download browser", self.browse.is_busy()),
            (
                "the account server",
                self.mp_menu.account_request.is_some() || self.mp_menu.rooms_request.is_some(),
            ),
        ]
        .into_iter()
        .filter_map(|(name, busy)| busy.then_some(name))
        .collect()
    }
}
