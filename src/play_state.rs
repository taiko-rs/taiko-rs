use super::*;

const RETRY_HOLD_MS: f64 = 150.0;

impl State {
    pub(super) fn mid_song(&self) -> bool {
        self.in_song() || self.behind_settings().is_some_and(|prev| prev.plays_song())
    }

    pub(super) fn in_song(&self) -> bool {
        self.scene.in_song()
    }

    pub(super) fn stop_audio(&mut self) {
        if let Some(a) = &self.audio {
            a.stop();
        }
        self.preview.invalidate_audio();
    }

    pub(super) fn cached_track(
        &self,
        entry: usize,
        rate: f64,
        keep_pitch: bool,
    ) -> Option<Arc<Track>> {
        self.preview
            .cached_track(&self.library[entry], rate, keep_pitch)
    }

    pub(super) fn play_speed(&self) -> (f64, bool) {
        self.cfg.mods.speed(self.cfg.rate, self.cfg.rate_keep_pitch)
    }

    pub(super) fn load_with(&mut self, entry: usize, rate: f64, mods: Mods) -> Job<Loaded> {
        self.load(entry, (rate, self.cfg.rate_keep_pitch), mods, true, None)
    }

    pub(super) fn load_text(&mut self, entry: usize, text: String) -> Job<Loaded> {
        let mods = Self::test_mods(self.test_auto);
        self.load(
            entry,
            (1.0, self.cfg.rate_keep_pitch),
            mods,
            true,
            Some(text),
        )
    }

    pub(super) fn load_replay(
        &mut self,
        entry: usize,
        replay: &scores::Replay,
        may_stream: bool,
    ) -> Job<Loaded> {
        self.load(
            entry,
            (replay.rate, replay.keep_pitch),
            Mods::from_list(&replay.mods),
            may_stream,
            None,
        )
    }

    pub(super) fn load(
        &mut self,
        entry: usize,
        (rate, keep_pitch): (f64, bool),
        mods: Mods,
        may_stream: bool,
        text: Option<String>,
    ) -> Job<Loaded> {
        let (rate, keep_pitch) = mods.speed(rate, keep_pitch);
        let cached = self
            .cached_track(entry, rate, keep_pitch)
            .filter(|t| may_stream || t.stream.is_none());
        self.pending_mods = mods;
        if cached.is_none()
            && self.preview.release_long_music()
            && let Some(a) = &self.audio
        {
            a.stop();
        }
        self.spawn_loader(entry, (rate, keep_pitch), mods, cached, may_stream, text)
    }

    pub(super) fn preview_rate(&self) -> (f64, bool) {
        let lobby_rate = self.mp.as_ref().and_then(|s| {
            s.map
                .as_ref()
                .filter(|_| {
                    let playing = s.playing_entry();
                    playing.is_some() && playing == self.preview_target()
                })
                .map(|m| m.rate)
        });
        let lobby = self.behind_settings().is_some_and(|back| back.room_lobby())
            || self.scene.over_lobby()
            || self.scene.in_room()
            || self.scene.spectating();
        if let Some(p) = &self.player {
            return p.rate();
        }
        let in_journey = self.scene.screen_is::<screens::journey::JourneyScreen>()
            || self
                .behind_settings()
                .is_some_and(|back| back.screen_is::<screens::journey::JourneyScreen>());
        if in_journey && !lobby {
            return self.journey_play_speed(0);
        }
        let (rate, keep_pitch) = self.play_speed();
        if lobby && let Some((map, _)) = self.last_man_preview_map() {
            return (map.rate, keep_pitch);
        }
        (lobby_rate.filter(|_| lobby).unwrap_or(rate), keep_pitch)
    }

    pub(super) fn start_loading(&mut self, entry: usize) {
        self.start_loading_from(entry, None);
    }

    pub(super) fn drum_slot(&self, code: KeyCode) -> Option<usize> {
        if code == config::NO_KEY {
            self.pad_drum
        } else {
            self.cfg.keys.iter().position(|&key| key == code)
        }
    }

    pub(super) fn start_loading_from(&mut self, entry: usize, from: Option<f64>) {
        self.start_loading_slice(entry, from, None);
    }

    pub(crate) fn start_loading_slice(&mut self, entry: usize, from: Option<f64>, to: Option<f64>) {
        let (rx, mut label) = self.begin_load(entry, from, false);
        if let Some(t) = to {
            let at = fmt_time(t);
            label.push_str(&format!("  (to {at})"));
        }
        self.scene = Loading::scene_slice(rx, label, entry, from, to);
    }

    pub(crate) fn begin_load(
        &mut self,
        entry: usize,
        from: Option<f64>,
        keep_audio: bool,
    ) -> (Job<Loaded>, String) {
        let mut label = self.play_begins(entry, from, keep_audio);
        let test = self.editor_back.as_ref().map(|v| v.ed.chart.to_text());
        let rx = match test {
            Some(text) => {
                label = format!("TEST  {label}");
                match text {
                    Ok(text) => self.load_text(entry, text),
                    Err(e) => Job::spawn(move || Err(e)),
                }
            }
            None => {
                let rate = if self.journey.in_play {
                    self.journey_rate_for(0)
                } else {
                    self.cfg.rate
                };
                self.load_with(entry, rate, self.cfg.mods)
            }
        };
        (rx, label)
    }

    pub(crate) fn play_begins(
        &mut self,
        entry: usize,
        from: Option<f64>,
        keep_audio: bool,
    ) -> String {
        self.pending_replay = None;
        if self.editor_back.is_none() {
            self.record_play(entry);
            if self.again.start(&self.library[entry].path) {
                ura::report(&self.cfg, ura::Event::Again);
            }
        }
        if keep_audio {
            self.preview.invalidate_audio();
        } else {
            self.stop_audio();
        }
        self.preview.show_background_for(&self.library[entry]);
        let mut label = self.library[entry].label();
        audiolog::line(&format!(
            "play {label} audio={} global_offset={} map_offset={} visual_offset={} present={} fps_cap={}",
            self.library[entry].meta.audio_file,
            self.cfg.offset_ms,
            self.map_offset(Some(entry)),
            self.cfg.visual_offset_ms,
            self.cfg.present.name(),
            self.cfg.fps_cap
        ));
        if let Some(t) = from {
            let at = fmt_time(t);
            label.push_str(&tr!("  (from {at})", "  ({at}から)", "  (с {at})"; [] [at]));
        }
        label
    }

    #[cfg(test)]
    pub(super) fn retry_from(&mut self, entry: usize, from: Option<f64>) {
        self.retry_slice(entry, from, None);
    }

    pub(crate) fn retry_slice(&mut self, entry: usize, from: Option<f64>, to: Option<f64>) {
        if !self.cfg.instant_restart {
            if self
                .pending_restart
                .as_ref()
                .is_some_and(|r| r.released.is_some())
            {
                self.pending_restart = None;
            }
            if self.pending_restart.is_none() {
                self.retry_hold = None;
                self.pending_restart = Some(RestartDelay {
                    entry,
                    from,
                    to,
                    at: None,
                    held: None,
                    released: None,
                });
            }
            return;
        }
        self.retry_now_slice(entry, from, to);
    }

    pub(super) fn retry_now_slice(&mut self, entry: usize, from: Option<f64>, to: Option<f64>) {
        if self.journey.marathon.is_some() && self.journey.in_play {
            if self.cfg.journey_hardcore {
                return;
            }
            if let Some(m) = &mut self.journey.marathon {
                m.combo_broken();
            }
        }
        self.pending_restart = None;
        self.start_loading_slice(entry, from, to);
        if let Some(l) = self.scene.screen_mut::<Loading>() {
            l.retry = true;
        }
    }

    pub(super) fn restart_delay_progress(&self, now: Instant) -> Option<f32> {
        self.pending_restart.as_ref().map(|r| {
            if let Some((at, alpha)) = r.released {
                (alpha - now.saturating_duration_since(at).as_secs_f32() / 0.5).max(0.0)
            } else {
                r.at.map_or(0.0, |at| {
                    (now.saturating_duration_since(at).as_secs_f32() / 2.0).min(1.0)
                })
            }
        })
    }

    pub(super) fn cancel_restart(&mut self) {
        self.cancel_restart_at(Instant::now());
    }

    pub(super) fn cancel_restart_at(&mut self, now: Instant) {
        let alpha = self.restart_delay_progress(now).unwrap_or(0.0);
        if let Some(r) = self
            .pending_restart
            .as_mut()
            .filter(|r| r.released.is_none())
        {
            r.released = Some((now, alpha));
        }
    }

    pub(super) fn poll_restart_delay(&mut self, now: Instant) {
        let Some(r) = self.pending_restart.as_mut() else {
            return;
        };
        r.at.get_or_insert(now);
        let target = (r.entry, r.from, r.to);
        let still_here = self
            .scene
            .song_play()
            .is_some_and(|(e, f)| (e, f, self.scene.song_play_end()) == target)
            || self
                .scene
                .screen_as::<ResultsScreen>()
                .is_some_and(|s| (s.entry, s.from, s.to) == target);
        if !still_here {
            self.pending_restart = None;
            return;
        }
        if r.released.is_some() {
            if self.restart_delay_progress(now) == Some(0.0) {
                self.pending_restart = None;
            }
            return;
        }
        if self.restart_delay_progress(now).is_some_and(|p| p >= 1.0) {
            self.retry_now_slice(target.0, target.1, target.2);
        }
    }

    pub(super) fn start_test_play(&mut self, entry: usize, from: Option<f64>) {
        if entry >= self.library.len() {
            if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() {
                view.status = "this map isn't in your songs yet: save it first".into();
            }
            return;
        }
        let Some(editor) = self.scene.take_screen::<MapEditor>() else {
            return;
        };
        self.editor_back = Some(editor.view);
        self.test_auto = false;
        self.start_loading_from(entry, from);
    }

    pub(super) fn test_mods(auto: bool) -> Mods {
        let mut mods = Mods::default();
        mods.toggle(if auto {
            mods::Mod::Autoplay
        } else {
            mods::Mod::NoFail
        });
        mods
    }

    pub(super) fn test_banner(auto: bool) -> String {
        if auto {
            "TEST PLAY  -  AUTO".into()
        } else {
            "TEST PLAY".into()
        }
    }

    pub(super) fn toggle_test_auto(&mut self) {
        let (true, Some(game)) = (self.scene.is_play(), self.play.as_deref_mut()) else {
            return;
        };
        self.test_auto = !self.test_auto;
        game.set_mods(Self::test_mods(self.test_auto));
        game.view.banner = Some(Self::test_banner(self.test_auto));
        if !self.test_auto {
            if game.held() {
                game.toggle_held(sound(&self.audio));
            }
            self.replay_scrub = None;
            self.replay_bar = None;
            self.replay_speed_wanted = 1.0;
        }
    }

    pub(super) fn back_to_editor(&mut self) -> bool {
        let Some(view) = self.editor_back.take() else {
            return false;
        };
        self.test_auto = false;
        if let Some(a) = &self.audio {
            a.stop();
        }
        self.preview.invalidate_audio();
        self.scene = MapEditor::scene(view);
        true
    }

    pub(super) fn preview_target(&self) -> Option<usize> {
        if let Some(entry) = self
            .player
            .as_ref()
            .and_then(|p| p.list.entry())
            .filter(|_| self.on_menu())
        {
            return Some(entry);
        }
        let lobby = if self.scene.settings() {
            self.behind.as_ref().is_some_and(|back| back.room_lobby())
        } else {
            self.scene.over_lobby() || self.scene.in_room() || self.scene.spectating()
        };
        if lobby && self.mp.as_ref().is_some_and(|room| room.last_man.is_some()) {
            return self.last_man_preview_map().and_then(|(_, entry)| entry);
        }
        let lobby_map = self
            .mp
            .as_ref()
            .and_then(|s| s.playing_entry())
            .filter(|_| lobby);
        lobby_map.or_else(|| self.select.selected())
    }

    pub(super) fn apply_volume(&self) {
        if let Some(a) = &self.audio {
            let (music, fx) = self.cfg.volumes();
            a.set_volume(music, fx);
            a.set_focus(self.focus_level());
        }
    }

    pub(super) fn focus_level(&self) -> f32 {
        if self.focused || mobile::active() || self.player.is_some() {
            1.0
        } else {
            self.cfg.unfocused_volume
        }
    }

    #[cfg(test)]
    pub(super) fn heard_volumes(&self) -> (f32, f32) {
        let (music, fx) = self.cfg.volumes();
        let left = self.focus_level();
        (music * left, fx * left)
    }

    pub(super) fn music_goes_on(&self) -> bool {
        !self.in_song() && !self.loading_song()
    }

    pub(super) fn loading_song(&self) -> bool {
        self.scene.loads_song()
    }

    pub(super) fn set_background(&mut self, background: bool) {
        self.backgrounded = background;
        let music_goes_on = self.music_goes_on();
        let game_paused = self.scene.is_play() && self.game().is_some_and(|g| g.paused().is_some());
        let music_paused = self.music_paused;
        let Some(a) = &mut self.audio else { return };
        if background {
            if !music_goes_on {
                a.set_paused(true);
            }
        } else {
            a.on_resume();
            if !game_paused && !music_paused {
                a.set_paused(false);
            }
        }
    }

    pub(super) fn spawn_loader(
        &self,
        entry: usize,
        (speed, keep_pitch): (f64, bool),
        mods: Mods,
        cached: Option<Arc<Track>>,
        may_stream: bool,
        text: Option<String>,
    ) -> Job<Loaded> {
        let path = self.library[entry].path.clone();
        self.spawn_loader_at(path, (speed, keep_pitch), mods, cached, may_stream, text)
    }

    pub(super) fn spawn_loader_at(
        &self,
        path: PathBuf,
        (speed, keep_pitch): (f64, bool),
        mods: Mods,
        cached: Option<Arc<Track>>,
        may_stream: bool,
        text: Option<String>,
    ) -> Job<Loaded> {
        let rate = self.audio.as_ref().map(|a| a.rate);
        Job::spawn(move || {
            (|| {
                let map = match &text {
                    Some(text) => beatmap::from_text(text)?,
                    None => beatmap::load(&path)?,
                };
                let audio_path = path.parent().unwrap_or(&path).join(&map.meta.audio_file);
                let speed = game::speed_for(&map, mods, speed);
                let cached = cached.filter(|_| speed.is_constant());
                let track = match (cached, rate) {
                    (Some(track), _) => track,
                    (None, Some(rate)) => {
                        let streamed = if may_stream {
                            stream::open(&audio_path, rate, speed, keep_pitch)?
                        } else {
                            None
                        };
                        if let Some(track) = streamed {
                            return Ok((map, track));
                        }
                        let track = audio::decode_shared(&audio_path, rate)?;
                        if speed.is_constant() {
                            audio::with_rate(track, rate, speed.r0, keep_pitch)
                        } else {
                            Arc::new(audio::change_speed(
                                audio::owned(track),
                                rate,
                                &speed,
                                keep_pitch,
                            ))
                        }
                    }
                    (None, None) => Arc::new(Track {
                        samples: Vec::new(),
                        rate: speed.r0,
                        stream: None,
                    }),
                };
                Ok((map, track))
            })()
        })
    }

    pub(crate) fn playing_journey(&self) -> bool {
        self.journey.active && self.journey.in_play
    }

    pub(super) fn show_select(&mut self) {
        if self.back_to_editor() {
            return;
        }
        if self.journey.active && self.journey.marathon.is_some() {
            self.marathon_end();
            return;
        }
        if self.journey.active && self.journey.in_play {
            self.journey.in_play = false;
            self.journey.playing_cached = None;
            self.journey.skip_intro_next = false;
            self.journey.shown_at = Instant::now();
            self.stop_audio();
            self.report_smoothness();
            self.scene = screens::journey::JourneyScreen::scene();
            self.journey_preview_current();
            return;
        }
        // Any explicit return to Song Select ends an active Journey session so normal plays
        // never inherit from_journey or Journey results bindings.
        self.journey.stop();
        self.stop_audio();
        self.report_smoothness();
        self.column_preview = true;
        self.board_scope_open = false;
        self.scene = SongSelect::scene();
    }

    pub(super) fn report_smoothness(&mut self) {
        if let (Some(sm), true) = (&mut self.smooth, self.scene.is_play()) {
            eprintln!(
                "--- smoothness ({}) ---\n{}",
                self.present.name(),
                sm.report()
            );
            *sm = debug::Smoothness::default();
        }
    }

    pub(super) fn player_key(&mut self, code: KeyCode, text: Option<&str>) {
        let Some(p) = &mut self.player else { return };
        if p.searching {
            let mut filter = p.list.filter.clone();
            match code {
                KeyCode::Escape => {
                    p.searching = false;
                    filter.clear();
                }
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    p.searching = false;
                    let first = p.list.shown.first().copied();
                    if let Some(track) = first {
                        self.music_play(track);
                    }
                    return;
                }
                KeyCode::Backspace => {
                    filter.pop();
                }
                _ => filter.extend(
                    text.into_iter()
                        .flat_map(str::chars)
                        .filter(|c| !c.is_control()),
                ),
            }
            p.search(filter);
            return;
        }
        if self.modifiers_ctrl {
            if code == KeyCode::KeyF {
                p.searching = true;
            }
            return;
        }
        match (code, self.cfg.keys.iter().position(|&k| k == code)) {
            (KeyCode::Escape, _) if p.folders_open => p.folders_open = false,
            (KeyCode::Escape, _) => self.close_player(),
            (KeyCode::KeyL, _) => {
                let now = p.list.now();
                self.music_favourite(now);
            }
            (KeyCode::Tab, _) => p.folders_open = !p.folders_open,
            (KeyCode::BracketLeft, _) => p.step_rate(-1, self.modifiers_shift),
            (KeyCode::BracketRight, _) => p.step_rate(1, self.modifiers_shift),
            (KeyCode::ArrowUp, _) => p.scroll_by(-1),
            (KeyCode::ArrowDown, _) => p.scroll_by(1),
            (KeyCode::ArrowLeft, _) => self.music_seek_by(-MUSIC_SEEK_MS),
            (KeyCode::ArrowRight, _) => self.music_seek_by(MUSIC_SEEK_MS),
            (_, Some(0)) => self.music_control(player::Control::Prev),
            (_, Some(3)) => self.music_control(player::Control::Next),
            (KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space, _) | (_, Some(1 | 2)) => {
                self.music_control(player::Control::Toggle)
            }
            _ => {}
        }
    }

    pub(super) fn music_control(&mut self, control: player::Control) {
        match control {
            player::Control::Prev => self.music_step(-1),
            player::Control::Next => self.music_step(1),
            player::Control::Toggle => self.set_music_paused(!self.music_paused),
            player::Control::Open => {
                self.player = Some(Box::new(player::Player::new(
                    &self.library,
                    self.select.selected(),
                )));
                if self.media.is_none() && !cfg!(test) {
                    self.media = Some(media::Media::start(self.window_handle));
                }
                self.apply_volume();
            }
            player::Control::Shuffle => {
                if let Some(p) = &mut self.player {
                    p.list.toggle_shuffle(fresh_seed());
                }
            }
            player::Control::Repeat => {
                if let Some(p) = &mut self.player {
                    p.list.cycle_repeat();
                }
            }
            player::Control::Favourite => {
                if let Some(now) = self.player.as_ref().map(|p| p.list.now()) {
                    self.music_favourite(now);
                }
            }
            player::Control::PlayMap => {
                self.select.filter.clear();
                self.select.refilter(&self.library);
                self.close_player();
                self.main_menu = None;
            }
        }
    }

    pub(super) fn music_favourite(&mut self, track: usize) {
        if let Some(p) = &mut self.player {
            p.list.toggle_favourite(track, fresh_seed());
            playlist::save_favourites(&p.list.favourites);
            self.select.favourites = p.list.favourites.clone();
        }
    }

    pub(super) fn close_player(&mut self) {
        let Some(p) = self.player.take() else { return };
        if let Some(e) = p.list.entry().and_then(|i| self.library.get(i)) {
            self.select.select_path(&self.library, &e.path);
        }
        self.media_told = None;
        if let Some(m) = &self.media {
            m.stopped();
        }
        self.apply_volume();
    }

    pub(super) fn music_play(&mut self, track: usize) {
        self.set_music_paused(false);
        if let Some(p) = &mut self.player {
            p.list.play(track);
        }
    }

    pub(super) fn music_volume_to_pointer(&mut self) {
        let (vx, _) = self.mouse_virtual();
        if let Some((left, w)) = self.player.as_ref().map(|p| p.volume_bar) {
            self.cfg.music_volume = ((vx - left) / w).clamp(0.0, 1.0);
            self.apply_volume();
        }
    }

    pub(super) fn poll_media(&mut self) {
        let Some(media) = &self.media else { return };
        let keys: Vec<media::Key> = media.keys.try_iter().collect();
        if self.on_menu() {
            for key in keys {
                match key {
                    media::Key::Toggle => self.set_music_paused(!self.music_paused),
                    media::Key::Play => self.set_music_paused(false),
                    media::Key::Pause => self.set_music_paused(true),
                    media::Key::Next => self.music_step(1),
                    media::Key::Prev => self.music_step(-1),
                }
            }
        }
        let Some((p, media)) = self.player.as_ref().zip(self.media.as_ref()) else {
            return;
        };
        let state = (p.list.now(), !self.music_paused);
        if self.media_told != Some(state) {
            if self.media_told.is_none_or(|t| t.0 != state.0)
                && let Some(e) = p.list.entry().and_then(|i| self.library.get(i))
            {
                media.song(e.meta.title.clone(), e.meta.artist.clone());
            }
            media.playing(state.1);
            self.media_told = Some(state);
        }
    }

    pub(super) fn set_music_paused(&mut self, paused: bool) {
        self.music_paused = paused;
        if let Some(a) = &self.audio {
            a.set_paused(paused);
        }
    }

    pub(super) fn music_step(&mut self, by: i32) {
        self.set_music_paused(false);
        self.preview.from_top = false;
        if let Some(p) = &mut self.player {
            if by < 0 {
                p.list.prev();
            } else if !p.list.next() {
                self.set_music_paused(true);
            }
            return;
        }
        let was = self.select.selected();
        self.select.jump_songs(by, &self.library);
        if self.select.selected() == was {
            self.select
                .jump_songs(-by * self.library.len() as i32, &self.library);
        }
    }

    pub(super) fn music_seek_by(&mut self, ms: f64) {
        if let Some((at, _)) = self
            .preview
            .music_times(self.audio.as_ref(), Instant::now())
        {
            self.preview.seek_music(at + ms, self.audio.as_ref());
        }
    }

    pub(super) fn music_seek_to_pointer(&mut self) {
        let (vx, _) = self.mouse_virtual();
        if let Some((left, w, len)) = self.player.as_ref().map(|p| p.timeline) {
            let at = ((vx - left) / w).clamp(0.0, 1.0) as f64 * len;
            self.preview.seek_music(at, self.audio.as_ref());
        }
    }

    pub(crate) fn known_hash_of(&mut self, i: usize) -> Option<u64> {
        let hash = self.library.get(i)?.known_hash();
        if hash.is_none() {
            self.hasher.want(&self.library, i);
        }
        hash
    }

    pub(crate) fn row_grade<'a>(
        library: &'a [library::Entry],
        grades: &'a scores::Grades,
        unknown: &'a std::cell::RefCell<Vec<usize>>,
    ) -> impl Fn(&library::Entry) -> Option<&'static str> + 'a {
        move |e| match e.known_hash() {
            Some(hash) => grades.get(hash),
            None => {
                if let Some(i) = library::index_in(library, e) {
                    unknown.borrow_mut().push(i);
                }
                None
            }
        }
    }

    pub(crate) fn selected_potential(&mut self, rate: f64) -> Option<[f64; 3]> {
        let i = self.select.selected()?;
        let (mods, scroll) = (self.cfg.mods, self.cfg.scroll_speed);
        let path = &self.library.get(i)?.path;
        if self.preview.settling_on(i) {
            self.potentials.known(path, rate, mods, scroll)
        } else {
            self.potentials.get(path, rate, mods, scroll)
        }
    }

    pub(crate) fn simulated_pp(&mut self, i: usize, sim: preview::PpSim, rate: f64) -> Option<f64> {
        let notes = self.preview.notes()?;
        let e = self.library.get(i)?;
        let key: SimKey = (
            e.path.clone(),
            sim.accuracy.to_bits(),
            sim.misses,
            rate.to_bits(),
            self.cfg.mods,
            self.cfg.scroll_speed.to_bits(),
        );
        if let Some(done) = self.sim_pp_job.poll() {
            self.sim_pp = Some(done);
        }
        if let Some((k, pp)) = &self.sim_pp
            && *k == key
        {
            return *pp;
        }
        let meanwhile = self
            .sim_pp
            .as_ref()
            .filter(|(k, _)| k.0 == key.0)
            .and_then(|(_, pp)| *pp);
        if self.sim_pp_job.is_busy() {
            return meanwhile;
        }
        let (great, ok, miss) = sim.counts(notes);
        let play = pp::Play {
            great,
            ok,
            miss,
            max_combo: great + ok,
            rate,
            mods: self.cfg.mods,
            scroll_speed: self.cfg.scroll_speed,
            seed: 0,
            half: Default::default(),
        };
        let path = e.path.clone();
        self.sim_pp_job = Job::spawn(move || (key, pp::play_pp(&path, &play)));
        meanwhile
    }

    pub(super) fn game(&self) -> Option<&Play> {
        if self.scene.holds_game() {
            self.play.as_deref()
        } else {
            None
        }
    }

    pub(super) fn calibration_run(&self) -> Option<bool> {
        self.scene.calibration()
    }

    pub(super) fn drop_finished_play(&mut self) {
        let mut scene = &self.scene;
        for _ in 0..4 {
            if scene.holds_game() {
                return;
            } else if let Some(back) = scene.back_scene() {
                scene = back;
            } else if scene.settings()
                && let Some(behind) = &self.behind
            {
                scene = behind;
            } else {
                break;
            }
        }
        self.play = None;
        self.play_mark = None;
        self.pp_prepared = Job::idle();
    }

    pub(crate) fn clear_pending_play(&mut self) {
        self.play_mark = None;
        self.pp_prepared = Job::idle();
        self.pending_mods = Mods::NONE;
    }

    pub(super) fn playing(&self) -> bool {
        self.game().is_some_and(|game| game.paused().is_none())
    }

    #[cfg(test)]
    pub(super) fn leave_calibration(&mut self, apply: bool) {
        if let Some(run) = self.scene.screen_mut::<screens::calibration::Calibration>() {
            let back = run.take_back();
            self.stop_audio();
            self.scene = back;
            return;
        }
        if self.scene.calibrating() {
            let key = if apply {
                KeyCode::Enter
            } else {
                KeyCode::Escape
            };
            self.screen_key(screens::screen::Key {
                code: key,
                repeat: false,
                text: None,
                at: Instant::now(),
                window: None,
            });
        } else {
            self.stop_audio();
        }
    }

    pub(super) fn apply_live_offset(&mut self) {
        if self.cfg.hotkeys.get(keys::Hotkey::ApplyOffset).is_none() {
            return;
        }
        let Some(entry) = self.song_entry() else {
            return;
        };
        let (true, Some(game)) = (self.scene.plays_song(), self.play.as_deref()) else {
            return;
        };
        match game.offset_suggestion(self.play_offset) {
            Some(h) if !h.significant => {
                let text = tr!("offset already within +-{:.1} ms of your hits", "オフセットはもう叩きの±{:.1} ms以内です", "смещение уже в пределах +-{:.1} мс от ударов"; [h.estimate.margin_ms] []);
                self.toast(text);
            }
            Some(h) if self.modifiers_shift => {
                let was = self.cfg.shown_offset();
                let shown = game.suggested_shown_offset(h.estimate.suggested_offset);
                self.cfg.set_shown_offset(shown);
                self.cfg.save();
                self.refresh_play_offset();
                self.toast(tr!("offset {:+.0} ms for all maps (was {was:+.0})", "全譜面のオフセット {:+.0} ms (前は{was:+.0})", "смещение {:+.0} мс для всех карт (было {was:+.0})"; [self.cfg.shown_offset()] [was]));
            }
            Some(h) => {
                let was = self.map_offset(Some(entry));
                let map = (self.cfg.offset_ms - h.estimate.suggested_offset) * self.song_rate();
                self.set_map_offset(entry, map);
                self.toast(tr!("this map: offset {map:+.0} ms (was {was:+.0})", "この譜面: オフセット {map:+.0} ms (前は{was:+.0})", "эта карта: смещение {map:+.0} мс (было {was:+.0})"; [] [map, was]));
            }
            None => self.toast(
                tr!(
                    "need at least 10 hits for a suggestion",
                    "提案には10回以上叩く必要があります",
                    "для подсказки нужно хотя бы 10 ударов"
                )
                .into(),
            ),
        }
    }

    pub(super) fn song_entry(&self) -> Option<usize> {
        if let Some(entry) = self.scene.map_entry() {
            Some(entry)
        } else if self.scene.in_room() && !self.scene.room_lobby() {
            self.mp.as_ref().and_then(|s| s.playing_entry())
        } else {
            None
        }
    }

    pub(super) fn offset_entry(&self) -> Option<usize> {
        if self.scene.spectating() {
            self.mp.as_ref().and_then(|s| s.map_entry)
        } else if self.scene.room_lobby() {
            self.mp.as_ref().and_then(|s| s.playing_entry())
        } else if self.scene.watching() {
            self.scene.watched_map()
        } else if self.scene.select_screen() || self.scene.map_from_song_select() {
            self.select.selected()
        } else {
            self.song_entry()
        }
    }

    pub(super) fn map_offset(&self, entry: Option<usize>) -> f64 {
        if self.map_offsets.is_empty() {
            return 0.0;
        }
        entry
            .and_then(|i| self.library.get(i))
            .and_then(|e| self.map_offsets.get(&e.hash()))
            .copied()
            .unwrap_or(0.0)
    }

    pub(super) fn set_map_offset(&mut self, entry: usize, ms: f64) {
        let Some(e) = self.library.get(entry) else {
            return;
        };
        let ms = ms.round();
        if ms == 0.0 {
            self.map_offsets.remove(&e.hash());
        } else {
            self.map_offsets.insert(e.hash(), ms);
        }
        config::save_map_offsets(&self.map_offsets);
        self.refresh_play_offset();
    }

    pub(super) fn song_rate(&self) -> f64 {
        let rate = match &self.scene {
            _ if self.scene.plays_song() && self.play.is_some() => {
                self.play.as_ref().map_or(1.0, |game| game.speed().r0)
            }
            _ => self
                .cfg
                .mods
                .rate_override()
                .map_or(self.cfg.rate, |(rate, _)| rate),
        };
        rate.max(0.01)
    }

    pub(super) fn set_offset_scale(&mut self, scale: config::OffsetScale) {
        self.cfg.set_offset_scale(scale);
        self.cfg.save();
        self.refresh_play_offset();
    }

    pub(super) fn refresh_play_offset(&mut self) {
        self.follow_latency();
        let was = self.play_offset;
        let offset = self.map_offset(self.offset_entry());
        self.play_offset = self.cfg.offset_ms - offset / self.song_rate();
        if self.play_offset != was {
            audiolog::line(&format!(
                "offset total={} global={}",
                self.play_offset, self.cfg.offset_ms
            ));
        }
        self.preview.map_offset = offset;
        if self.scene.plays_song()
            && let Some(game) = self.play.as_deref_mut()
        {
            game.set_shown_offset(self.cfg.shown_offset());
            game.set_latency(self.cfg.offset_latency_ms);
        }
    }

    pub(super) fn follow_latency(&mut self) {
        let Some(audio) = &self.audio else { return };
        let (latency, _) = audio.latencies_ms();
        self.apply_latency(latency, audio.latency_settled());
    }

    pub(super) fn apply_latency(&mut self, latency: f64, settled: bool) {
        let moved = (latency - self.cfg.offset_latency_ms).abs() > 0.01;
        if (moved || (settled && self.cfg.offset_pending)) && self.cfg.set_latency(latency, settled)
        {
            self.cfg.save();
        }
    }

    pub(super) fn restart_map(&mut self) {
        if let Some((entry, from)) = self.scene.song_play() {
            let to = self.scene.song_play_end();
            self.retry_slice(entry, from, to);
        } else if let Some(r) = self.scene.screen_as::<ResultsScreen>().filter(|r| !r.gone) {
            let (entry, from, to) = (r.entry, r.from, r.to);
            self.retry_slice(entry, from, to);
        }
    }

    pub(super) fn toggle_preview_held(&mut self) {
        self.preview.held = !self.preview.held;
        if let Some(a) = &self.audio {
            a.set_paused(self.preview.held);
        }
    }

    pub(super) fn hold_retry(&mut self) {
        if !self.cfg.instant_restart {
            self.restart_map();
            return;
        }
        self.retry_hold.get_or_insert(self.last_key);
    }

    pub(super) fn retry_progress(&self, now: Instant) -> Option<f32> {
        let (_, at) = self.retry_hold?;
        let held = now.saturating_duration_since(at).as_secs_f64() * 1000.0;
        Some((held / RETRY_HOLD_MS).min(1.0) as f32)
    }

    pub(super) fn poll_retry(&mut self, now: Instant) {
        if !self.scene.is_play() {
            self.retry_hold = None;
        }
        if self.retry_progress(now).is_some_and(|t| t >= 1.0) {
            self.retry_hold = None;
            self.restart_map();
            if let Some(r) = self.pending_restart.as_mut() {
                r.held = self.cfg.hotkeys.get(keys::Hotkey::QuickRetry);
                r.at = Some(now);
            }
        }
    }

    pub(super) fn pause_key(&mut self, code: KeyCode) {
        let marathon = self.journey.marathon.is_some() && self.journey.in_play;
        let hardcore_marathon = marathon && self.cfg.journey_hardcore;
        if code == KeyCode::KeyO {
            self.apply_live_offset();
            return;
        }
        if code == KeyCode::Backquote {
            if !hardcore_marathon {
                self.hold_retry();
            }
            return;
        }
        if code == KeyCode::KeyR && self.modifiers_ctrl {
            if !hardcore_marathon {
                self.restart_map();
            }
            return;
        }
        let (Some((entry, from)), Some(game)) = (self.scene.song_play(), self.play.as_deref_mut())
        else {
            return;
        };
        if game.resuming().is_some() {
            if code == KeyCode::Escape {
                game.cancel_resume();
            }
            return;
        }
        let delay = Duration::from_millis(self.cfg.resume_delay_ms as u64);
        let item_count = if hardcore_marathon { 3 } else { PAUSE_ITEMS };
        let cursor = game.paused().unwrap_or(0).min(item_count - 1);
        match code {
            KeyCode::ArrowUp => game.set_pause_cursor((cursor + item_count - 1) % item_count),
            KeyCode::ArrowDown => game.set_pause_cursor((cursor + 1) % item_count),
            KeyCode::Escape => game.resume_after(delay, sound(&self.audio)),
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => match cursor {
                0 => game.resume_after(delay, sound(&self.audio)),
                1 if hardcore_marathon => self.open_settings(),
                2 if hardcore_marathon => self.marathon_end(),
                1 if marathon => self.marathon_skip_map(),
                2 if marathon => {
                    let to = self.scene.song_play_end();
                    self.retry_now_slice(entry, from, to);
                }
                4 if marathon => self.marathon_end(),
                1 => {
                    let (e, f, t) = (entry, from, self.scene.song_play_end());
                    self.retry_now_slice(e, f, t);
                }
                2 => self.open_dropdown(),
                3 => self.open_settings(),
                _ => self.show_select(),
            },
            _ => {}
        }
    }

    pub(crate) fn watching_play(&self, game: &Game) -> bool {
        game.replay().is_some() || self.auto || game.mods().has(mods::Mod::Autoplay)
    }

    pub(crate) fn seek_play(&mut self, t: f64) {
        let Some(game) = self.play.as_deref_mut() else {
            return;
        };
        if game.replay().is_none() && (self.auto || game.mods().has(mods::Mod::Autoplay)) {
            game.set_autoplay_style(self.cfg.autoplay);
            game.seek_autoplay(t, sound(&self.audio), self.play_offset);
        } else {
            game.seek(t, sound(&self.audio), self.play_offset);
        }
    }

    pub(super) fn record_play(&mut self, entry: usize) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let path = self.library[entry].path.clone();
        if path.starts_with(config::journey_cache_dir()) {
            return;
        }
        if let Some(file) = config::data_dir().map(|d| d.join("plays.tsv")) {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(file)
            {
                let _ = writeln!(f, "{now}\t{}", path.display());
            }
        }
        store::with(|s| s.add_play(&path, now));
        self.select.played.insert(path, now);
    }

    pub(super) fn open_mod_select(&mut self) {
        let first = self
            .cfg
            .mods
            .iter()
            .next()
            .and_then(|m| mods::ALL.iter().position(|&x| x == m))
            .unwrap_or(0);
        self.mod_select = Some(first);
    }

    pub(super) fn shown_mods(&self) -> Mods {
        match &self.mp {
            Some(s) if self.host_picks_lobby_mods() => match s.map.as_ref() {
                Some(m) if !s.is_host() => Mods::from_list(&m.mods).playable(),
                Some(m) => self.cfg.mods.lobby(m.defense, m.host_mods),
                None => self.cfg.mods,
            },
            Some(s) if self.in_lobby() && !s.is_host() => {
                let lobby = s
                    .map
                    .as_ref()
                    .map(|m| Mods::from_list(&m.mods).shared())
                    .unwrap_or(Mods::NONE);
                lobby.plus(self.cfg.mods.free())
            }
            _ => self.cfg.mods,
        }
    }

    pub(super) fn toggle_mod(&mut self, m: mods::Mod) {
        if m.shared() && self.in_lobby() && self.mp.as_ref().is_some_and(|s| !s.is_host()) {
            self.toast(format!(
                "the host picks the speed ({} is theirs to pick)",
                m.acronym()
            ));
            return;
        }
        if self.host_picks_lobby_mods()
            && let Some(s) = self.mp.as_ref()
        {
            if !s.is_host() {
                self.toast(self.host_picks_mods_text().into());
                return;
            }
            if self.lobby_defense().is_some() && !m.defense_ok() {
                self.toast(format!(
                    "{} {}",
                    m.acronym(),
                    tr!(
                        "doesn't work in Defense",
                        "はディフェンスでは使えない",
                        "не работает в Обороне"
                    )
                ));
                return;
            }
        }
        self.cfg.mods.toggle(m);
        self.mods_changed();
    }

    pub(super) fn mods_changed(&mut self) {
        self.cfg.save();
        self.select.mods_label = self.cfg.mods.label();
        self.update_lobby_map();
        self.send_my_mods();
    }

    pub(super) fn mod_select_key(&mut self, code: KeyCode) {
        let Some(cur) = self.mod_select else { return };
        match code {
            KeyCode::ArrowLeft => self.mod_select = Some(mods::step(cur, -1, 0)),
            KeyCode::ArrowRight => self.mod_select = Some(mods::step(cur, 1, 0)),
            KeyCode::ArrowUp => self.mod_select = Some(mods::step(cur, 0, -1)),
            KeyCode::ArrowDown => self.mod_select = Some(mods::step(cur, 0, 1)),
            KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter => {
                self.toggle_mod(mods::ALL[cur])
            }
            KeyCode::Backspace | KeyCode::Delete => {
                self.cfg.mods = Mods::NONE;
                self.mods_changed();
            }
            KeyCode::KeyR => {
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos() as u64);
                self.cfg.mods = Mods::shuffle(seed);
                self.mods_changed();
            }
            KeyCode::KeyF => self.toggle_favourite(mods::ALL[cur]),
            KeyCode::KeyS => self.start_preset_naming(),
            _ if preset_key(code).is_some() => self.apply_mod_preset(preset_key(code).unwrap_or(0)),
            KeyCode::KeyC | KeyCode::KeyM => match mods::customizable(self.cfg.mods).first() {
                Some(&m) => self.open_customization(m),
                None => self.toast(
                    "switch on Random, Multiverse, Shapeshift, Tact or OD Override to customize it"
                        .to_string(),
                ),
            },
            KeyCode::Escape | KeyCode::F1 | KeyCode::Tab => self.mod_select = None,
            _ => {}
        }
    }

    pub(super) fn start_preset_naming(&mut self) {
        if self.cfg.mod_presets.len() >= mods::MAX_PRESETS {
            self.toast(format!(
                "{} presets at most: right-click one to remove it",
                mods::MAX_PRESETS
            ));
            return;
        }
        self.preset_naming = Some(mods::Preset::auto_name(self.cfg.mods, self.cfg.rate));
    }

    pub(super) fn preset_naming_key(&mut self, code: KeyCode, text: Option<&str>) {
        let Some(name) = &mut self.preset_naming else {
            return;
        };
        match code {
            KeyCode::Escape | KeyCode::F1 => self.preset_naming = None,
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return;
                }
                self.preset_naming = None;
                if self.cfg.mod_presets.len() < mods::MAX_PRESETS {
                    self.cfg.mod_presets.push(mods::Preset {
                        name: name.clone(),
                        mods: self.cfg.mods,
                        rate: self.cfg.rate,
                    });
                    self.cfg.save();
                    self.toast(format!(
                        "preset {} saved: {name}",
                        self.cfg.mod_presets.len()
                    ));
                }
            }
            KeyCode::Backspace => {
                name.pop();
            }
            KeyCode::Delete => name.clear(),
            KeyCode::KeyA if self.modifiers_ctrl => name.clear(),
            _ => {
                if let Some(text) = text {
                    let room = 40usize.saturating_sub(name.chars().count());
                    name.extend(text.chars().filter(|c| !c.is_control()).take(room));
                }
            }
        }
    }

    pub(super) fn apply_mod_preset(&mut self, k: usize) {
        let Some(p) = self.cfg.mod_presets.get(k).cloned() else {
            return;
        };
        let guest = self.in_lobby() && self.mp.as_ref().is_some_and(|s| !s.is_host());
        if guest && self.host_picks_lobby_mods() {
            self.toast(self.host_picks_mods_text().into());
            return;
        }
        if guest {
            self.cfg.mods = self.cfg.mods.shared().plus(p.mods.free());
        } else {
            self.cfg.mods = p.mods;
            self.cfg.rate = p.rate.clamp(RATE_RANGE.0, RATE_RANGE.1);
        }
        self.mods_changed();
        self.toast(format!("preset {}: {}", k + 1, p.name));
    }

    pub(super) fn preset_deleting_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::KeyY | KeyCode::Delete => {
                if let Some(k) = self.preset_deleting.take() {
                    self.remove_mod_preset(k);
                }
            }
            KeyCode::Escape | KeyCode::F1 | KeyCode::KeyN | KeyCode::Backspace => {
                self.preset_deleting = None;
            }
            _ => {}
        }
    }

    pub(super) fn remove_mod_preset(&mut self, k: usize) {
        if k < self.cfg.mod_presets.len() {
            let p = self.cfg.mod_presets.remove(k);
            self.cfg.save();
            self.toast(format!("preset removed: {}", p.name));
        }
    }

    pub(super) fn toggle_favourite(&mut self, m: mods::Mod) {
        self.cfg.favourite_mods = self.cfg.favourite_mods.flip(m);
        self.cfg.save();
    }

    pub(super) fn open_customization(&mut self, m: mods::Mod) {
        if m == mods::Mod::Random
            && self.in_lobby()
            && self.mp.as_ref().is_some_and(|s| !s.is_host())
        {
            self.toast("The host picks the Random seed for this lobby".into());
            return;
        }
        self.random_setup = (m == mods::Mod::Random).then(|| self.cfg.random_seed.to_string());
        self.universe_setup = (m == mods::Mod::Multiverse)
            .then(|| mod_setup::multiverse::Setup::new(game::FIRST_FOCUS, 0));
        self.shapeshift_setup =
            (m == mods::Mod::Shapeshift).then(mod_setup::shapeshift::Setup::default);
        self.tact_setup =
            (m == mods::Mod::Tact).then(|| mod_setup::tact::Setup::new(self.cfg.tact));
        self.od_setup = (m == mods::Mod::OdOverride).then_some(mod_setup::od_override::Setup);
    }

    pub(super) fn customization_tab(&self) -> Option<mods::Mod> {
        if self.random_setup.is_some() {
            Some(mods::Mod::Random)
        } else if self.universe_setup.is_some() {
            Some(mods::Mod::Multiverse)
        } else if self.shapeshift_setup.is_some() {
            Some(mods::Mod::Shapeshift)
        } else if self.tact_setup.is_some() {
            Some(mods::Mod::Tact)
        } else {
            self.od_setup.is_some().then_some(mods::Mod::OdOverride)
        }
    }

    pub(super) fn customization_key(&mut self, code: KeyCode, text: Option<&str>, repeat: bool) {
        let typing = self.random_setup.is_some()
            || self
                .universe_setup
                .as_ref()
                .is_some_and(|s| s.typing.is_some());
        let tabs = mods::customizable(self.cfg.mods);
        if code == KeyCode::Tab && !typing && tabs.len() > 1 {
            let at = tabs
                .iter()
                .position(|&m| Some(m) == self.customization_tab())
                .unwrap_or(0);
            self.open_customization(tabs[(at + 1) % tabs.len()]);
            return;
        }
        let arrows = matches!(
            code,
            KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight
        );
        if repeat && !typing && !arrows {
            return;
        }
        if let Some(input) = &mut self.random_setup {
            match code {
                KeyCode::Escape | KeyCode::F1 | KeyCode::Tab => self.random_setup = None,
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    if let Ok(seed) = input.parse::<u64>() {
                        self.cfg.random_seed = seed;
                        self.cfg.save();
                        self.random_setup = None;
                        self.update_lobby_map();
                    } else {
                        self.toast("Enter a seed from 0 to 18446744073709551615".into());
                    }
                }
                KeyCode::KeyR => *input = fresh_seed().to_string(),
                KeyCode::Backspace => {
                    input.pop();
                }
                KeyCode::Delete => input.clear(),
                KeyCode::KeyA if self.modifiers_ctrl => input.clear(),
                _ => {
                    if let Some(text) = text {
                        input.extend(
                            text.chars()
                                .filter(char::is_ascii_digit)
                                .take(20usize.saturating_sub(input.len())),
                        );
                    }
                }
            }
        } else if let Some(setup) = &mut self.universe_setup {
            let count = multiverse::clamp_count(self.cfg.multiverse_count);
            let action = setup.key(
                code,
                text,
                self.modifiers_shift,
                &mut self.cfg.universes,
                &mut self.cfg.multiverse_count,
                &mut self.cfg.universe_presets,
                multiverse::first_focus(count),
            );
            self.universe_action(action);
        } else if let Some(setup) = &mut self.shapeshift_setup {
            if matches!(
                code,
                KeyCode::Escape | KeyCode::F1 | KeyCode::Backspace | KeyCode::Tab
            ) {
                self.shapeshift_setup = None;
            } else if setup.key(code, self.modifiers_shift, &mut self.cfg.shapeshift) {
                self.shapeshift_changed();
            }
        } else if let Some(setup) = &mut self.tact_setup {
            if matches!(
                code,
                KeyCode::Escape | KeyCode::F1 | KeyCode::Backspace | KeyCode::Tab
            ) {
                self.tact_setup = None;
            } else if let Some(step) = setup.key(code) {
                self.tact_changed(step);
            }
        } else if let Some(setup) = &self.od_setup {
            if matches!(
                code,
                KeyCode::Escape | KeyCode::F1 | KeyCode::Backspace | KeyCode::Tab
            ) {
                self.od_setup = None;
            } else if let Some(od) = setup.key(code, self.modifiers_shift, self.cfg.od_override) {
                self.cfg.od_override = od;
                od_override::set(od);
                self.cfg.save();
            }
        }
    }

    pub(super) fn tact_changed(&mut self, step: usize) {
        self.cfg.tact = step.min(tact::STEPS.len() - 1);
        tact::set(self.cfg.tact);
        self.cfg.save();
    }

    pub(super) fn shapeshift_changed(&mut self) {
        shapeshift::set(self.cfg.shapeshift);
        self.cfg.save();
        self.update_lobby_map();
    }

    pub(super) fn universe_action(&mut self, action: multiverse::Action) {
        match action {
            multiverse::Action::Changed => {
                multiverse::set(self.cfg.universes);
                multiverse::set_count(self.cfg.multiverse_count);
                self.cfg.save();
                self.update_lobby_map();
            }
            multiverse::Action::Close => self.universe_setup = None,
            multiverse::Action::None => {}
        }
    }

    #[cfg(target_os = "android")]
    pub(super) fn tell_media_controls(&mut self, now: Instant) {
        let Some(e) = self.preview_target().and_then(|i| self.library.get(i)) else {
            return;
        };
        if !self.preview.plays(e) {
            return;
        }
        let paused = self.music_paused;
        let speed = self.preview_rate().0;
        let sent = self.media_sent.as_ref();
        let (at, length) = match self.preview.music_times(self.audio.as_ref(), now) {
            Some(times) => times,
            None => match sent {
                Some(((path, _, length), at, _)) if *path == e.path => (*at, *length as f64),
                _ => return,
            },
        };
        let key = (e.path.clone(), paused, length as i64);
        let expected = sent.map_or(at, |(_, sent_at, when)| {
            let gone = now.saturating_duration_since(*when).as_secs_f64() * 1000.0;
            sent_at + if paused { 0.0 } else { gone * speed }
        });
        let same = sent.is_some_and(|sent| sent.0 == key);
        if same && (at - expected).abs() < 700.0 {
            return;
        }
        let art = e
            .meta
            .background
            .as_ref()
            .and_then(|b| Some(e.path.parent()?.join(b)))
            .filter(|p| p.is_file());
        android::now_playing(&android::NowPlaying {
            title: &e.meta.title,
            artist: &e.meta.artist,
            detail: &e.meta.version,
            art: art.as_deref().and_then(|p| p.to_str()).unwrap_or_default(),
            length_ms: length as i64,
            at_ms: at as i64,
            speed: speed as f32,
            paused,
        });
        self.media_sent = Some((key, at, now));
    }
}
