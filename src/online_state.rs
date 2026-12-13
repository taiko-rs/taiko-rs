use super::*;

impl State {
    pub(super) fn watch_replay(&mut self, file: &std::path::Path) {
        let r = match scores::load_replay(file) {
            Ok(r) => r,
            Err(e) => {
                self.toast(tr!("can't open the replay: {e}", "リプレイを開けません: {e}", "не удаётся открыть повтор: {e}"; [] [e]));
                return;
            }
        };
        let entry = self
            .library
            .iter()
            .position(|e| e.path.to_string_lossy() == r.map_path && e.hash() == r.map_hash)
            .or_else(|| {
                self.library
                    .iter()
                    .position(|e| e.label() == r.map_label && e.hash() == r.map_hash)
            });
        let Some(entry) = entry else {
            let map = &r.map_label;
            self.toast(tr!("{map} isn't in your songs", "{map}は曲の中にありません", "{map} нет среди ваших песен"; [] [map]));
            return;
        };
        self.stop_audio();
        self.preview.show_background_for(&self.library[entry]);
        let (player, map) = (&r.player, self.library[entry].label());
        let label = tr!("replay of {player}: {map}", "{player}のリプレイ: {map}", "повтор {player}: {map}"; [] [player, map]);
        let rx = self.load_replay(entry, &r, true);
        self.pending_replay = Some(r);
        self.scene = Loading::scene(rx, label, entry, None);
    }

    pub(super) fn open_local_score(&mut self, file: &std::path::Path) {
        let Some(entry) = self.select.selected() else {
            return;
        };
        let r = match scores::load_replay(file) {
            Ok(r) => r,
            Err(e) => {
                self.toast(tr!("can't open the replay: {e}", "リプレイを開けません: {e}", "не удаётся открыть повтор: {e}"; [] [e]));
                return;
            }
        };
        let stats = game::Stats {
            great: r.great,
            ok: r.ok,
            miss: r.miss,
            max_combo: r.max_combo,
            score: r.score,
            ..Default::default()
        };
        let mods = Mods::from_list(&r.mods);
        let e = &self.library[entry];
        let mut results = Results::new(
            results_title(&e.meta, None, None),
            stats,
            game::Windows::for_map(
                &e.meta,
                Mods::default(),
                crate::od_override::DEFAULT,
                game::WindowRule::Osu,
            ),
        );
        results.set_mods(mods, r.rate);
        results.seed = Some(r.seed);
        results.replay = Some(file.to_path_buf());
        results.partial = true;
        results.pp = self
            .scores
            .iter()
            .find(|row| row.file == file)
            .and_then(|row| row.pp);
        results.no_pp = if mods.unranked() {
            Some(tr!(
                "Autoplay gets no pp",
                "Autoplayではppは付きません",
                "Autoplay не даёт pp"
            ))
        } else {
            mods.in_rework().then_some(tr!(
                "mods being reworked give no pp for now",
                "調整中のModには今はppが付きません",
                "моды на переработке пока не дают pp"
            ))
        };
        results.opened = Some(ui::Opened {
            player: r.player.clone(),
            date: r.date,
            online: false,
        });
        let all = scores::top(&self.scores, r.map_hash, usize::MAX, mods.relax());
        results.rank = all
            .iter()
            .position(|row| row.file == file)
            .map(|p| (p + 1, all.len()));
        results.job = Some(results_job(
            e.path.clone(),
            r.pp_play(),
            Some(file.to_path_buf()),
            None,
        ));
        self.scene = ResultsScreen::scene(Box::new(results), entry, None);
    }

    pub(super) fn open_link(&mut self, link: link::Link) {
        self.main_menu = None;
        match link {
            link::Link::Score(id) => {
                let server = self.cfg.online_server.clone();
                let fetch = Job::spawn(move || {
                    match online::call(&server, online::Request::Score { id }) {
                        Ok(online::Reply::Score(s)) => Ok(*s),
                        Ok(_) => Err(crate::lang::odd_reply()),
                        Err(e) if e == "bad request" => Err(tr!(
                            "the server can't open score links yet",
                            "このサーバーはまだスコアのリンクを開けません",
                            "сервер пока не открывает ссылки на рекорды"
                        )
                        .to_string()),
                        Err(e) => Err(e),
                    }
                });
                self.score_link = Some(ScoreLink {
                    fetch,
                    score: None,
                    downloading: None,
                });
                let later = if self.in_song() || self.mp.is_some() {
                    tr!(
                        " (it opens once you're back in song select)",
                        " (選曲に戻ると開きます)",
                        " (откроется, когда вернётесь к выбору песни)"
                    )
                } else {
                    ""
                };
                self.toast(tr!("opening a score{later}...", "スコアを開いています{later}...", "открываем рекорд{later}..."; [] [later]));
            }
            link::Link::OsuSet(id) => {
                self.open_set_link(false, id);
            }
            link::Link::CustomSet(id) => {
                self.open_set_link(true, id);
            }
        }
    }

    pub(super) fn open_set_link(&mut self, custom: bool, id: u32) {
        self.set_link = Some(SetLink {
            custom,
            id,
            stage: SetLinkStage::Local,
        });
        let later = if self.in_song() || self.mp.is_some() {
            tr!(
                " (it opens once you're back in song select)",
                " (選曲に戻ると開きます)",
                " (откроется, когда вернётесь к выбору песни)"
            )
        } else {
            ""
        };
        self.toast(tr!("opening a map{later}...", "マップを開いています{later}...", "открываем карту{later}..."; [] [later]));
    }

    pub(super) fn poll_score_link(&mut self) {
        let Some(l) = &mut self.score_link else {
            return;
        };
        if l.fetch.is_busy() {
            match l.fetch.poll_ended() {
                Some(Some(Ok(s))) => l.score = Some(s),
                Some(Some(Err(e))) => {
                    self.score_link = None;
                    self.toast(tr!("can't open that score: {e}", "そのスコアを開けません: {e}", "не удаётся открыть рекорд: {e}"; [] [e]));
                    return;
                }
                None => return,
                Some(None) => {
                    self.score_link = None;
                    return;
                }
            }
        }
        let free =
            (self.scene.is_select() || self.scene.song_select() || self.scene.opens_score_links())
                && self.mp.is_none();
        if self.scan.is_running() || !free {
            return;
        }
        let Some(score) = self.score_link.as_ref().and_then(|l| l.score.clone()) else {
            return;
        };
        if let Some(entry) = find_score_map(&self.library, &score) {
            self.score_link = None;
            self.scene = SongSelect::scene();
            let path = self.library[entry].path.clone();
            self.select.select_path(&self.library, &path);
            if self.select.selected() != Some(entry) {
                self.select.filter.clear();
                self.select.refilter(&self.library);
                self.select.select_path(&self.library, &path);
            }
            self.open_online_score_on(entry, score);
            return;
        }
        let downloading = self.score_link.as_ref().and_then(|l| l.downloading);
        match (downloading, score.set_id) {
            (Some(since), _) => {
                if since.elapsed() > SCORE_LINK_WAIT
                    && !self
                        .downloads
                        .iter()
                        .any(|j| j.set.is_osu_set(score.set_id))
                {
                    self.score_link = None;
                }
            }
            (None, Some(id)) if self.installed_sets().contains(&id) => {
                self.score_link = None;
                let map = &score.map;
                self.toast(tr!(
                    "your copy of {map} is a different version than the one played",
                    "あなたの{map}はプレイされたものと別のバージョンです",
                    "ваша {map} — другая версия, не та, что играли"; [] [map]));
            }
            (None, Some(id)) => {
                let song = score
                    .map
                    .rsplit_once(" [")
                    .map_or(score.map.as_str(), |(s, _)| s);
                let (artist, title) = song.split_once(" - ").unwrap_or(("", song));
                self.start_download(download::SetInfo {
                    id,
                    artist: artist.to_string(),
                    title: title.to_string(),
                    creator: String::new(),
                    status: String::new(),
                    diffs: Vec::new(),
                    play_count: 0,
                    favourite_count: 0,
                    rating: 0.0,
                    ranked_date: String::new(),
                    genre_id: None,
                    language_id: None,
                    custom: None,
                });
                if let Some(l) = &mut self.score_link {
                    l.downloading = Some(Instant::now());
                }
                self.toast(tr!("downloading {song} for that score...", "そのスコアのため{song}をダウンロード中...", "скачиваем {song} для этого рекорда..."; [] [song]));
            }
            (None, None) => {
                self.score_link = None;
                let map = &score.map;
                self.toast(
                    tr!("you haven't got {map}", "{map}を持っていません", "у вас нет {map}"; [] [map]),
                );
            }
        }
    }

    pub(super) fn linked_set_here(&self, custom: bool, id: u32) -> bool {
        self.library.iter().any(|entry| {
            !self.select.gone.contains(&entry.path)
                && if custom {
                    entry
                        .path
                        .parent()
                        .and_then(|dir| self.select.custom_folder.get(dir))
                        == Some(&id)
                } else {
                    entry.set_id() == Some(id)
                }
        })
    }

    pub(super) fn poll_set_link(&mut self) {
        let free =
            (self.scene.is_select() || self.scene.song_select() || self.scene.opens_score_links())
                && self.mp.is_none();
        if self.scan.is_running() || !free {
            return;
        }
        let Some(mut pending) = self.set_link.take() else {
            return;
        };
        let (custom, id) = (pending.custom, pending.id);
        if self.linked_set_here(custom, id) {
            self.play_set(custom, id, &id.to_string());
            return;
        }
        match &mut pending.stage {
            SetLinkStage::Local => {
                // The existing library lookup also resolves website IDs from local manifests.
                if custom
                    && !self.library.is_empty()
                    && (self.custom_asked.is_none() || self.custom_call.is_busy())
                {
                    self.set_link = Some(pending);
                    return;
                }
                pending.stage = SetLinkStage::Remote(Job::spawn(move || {
                    if custom {
                        custom::set_by_id(id)
                    } else {
                        download::set_by_id(id)
                    }
                }));
                self.set_link = Some(pending);
            }
            SetLinkStage::Remote(fetch) => match fetch.poll_ended() {
                None => self.set_link = Some(pending),
                Some(None) => {}
                Some(Some(Ok(Some(set)))) => {
                    let title = format!("{} - {}", set.artist, set.title);
                    self.browse.show_opened(set);
                    self.open_download();
                    self.toast(tr!("opening {title}...", "{title}を開いています...", "открываем {title}..."; [] [title]));
                }
                Some(Some(Ok(None))) => {
                    self.toast(tr!("that map isn't there", "そのマップはありません", "этой карты нет"; [] []));
                }
                Some(Some(Err(e))) => {
                    self.toast(tr!("can't open that map: {e}", "そのマップを開けません: {e}", "не удаётся открыть карту: {e}"; [] [e]));
                }
            },
        }
    }

    pub(super) fn open_online_score(&mut self, score: online::OnlineScore) {
        let Some(entry) = self.select.selected() else {
            return;
        };
        self.open_online_score_on(entry, score);
    }

    pub(super) fn open_online_score_on(&mut self, entry: usize, score: online::OnlineScore) {
        let stats = game::Stats {
            great: score.great,
            ok: score.ok,
            miss: score.miss,
            max_combo: score.max_combo,
            score: score.score,
            ..Default::default()
        };
        let mods = Mods::from_list(&score.mods);
        let e = &self.library[entry];
        let mut results = Results::new(
            results_title(&e.meta, None, None),
            stats,
            game::Windows::for_map(
                &e.meta,
                Mods::default(),
                crate::od_override::DEFAULT,
                game::WindowRule::Osu,
            ),
        );
        results.set_mods(mods, score.rate);
        results.seed = score.seed;
        results.partial = true;
        results.pp = score.pp;
        results.no_pp = if mods.unranked() {
            Some(tr!(
                "Autoplay gets no pp",
                "Autoplayではppは付きません",
                "Autoplay не даёт pp"
            ))
        } else {
            mods.in_rework().then_some(tr!(
                "mods being reworked give no pp for now",
                "調整中のModには今はppが付きません",
                "моды на переработке пока не дают pp"
            ))
        };
        results.opened = Some(ui::Opened {
            player: score.player.clone(),
            date: score.date,
            online: true,
        });
        let play = pp::Play {
            great: score.great,
            ok: score.ok,
            miss: score.miss,
            max_combo: score.max_combo,
            rate: score.rate,
            mods,
            scroll_speed: score.scroll_speed.unwrap_or(1.0),
            seed: score.seed.unwrap_or(0),
            half: mods::HalfRule::of_pp_version(score.pp_version),
        };
        let online = (self.cfg.online_server.clone(), score, e.label());
        results.job = Some(results_job(e.path.clone(), play, None, Some(online)));
        self.scene = ResultsScreen::scene(Box::new(results), entry, None);
    }

    pub(crate) fn startup_blocking(&self) -> bool {
        self.splash.is_some() || self.startup_update.is_some() || self.restarting.is_some()
    }

    pub(crate) fn skip_startup_update(&mut self) {
        self.updater.cancel_launch_install();
        self.startup_update = None;
    }

    pub(crate) fn begin_restart(
        &mut self,
        skip_splash: bool,
        from_startup: bool,
        reason: RestartReason,
        now: Instant,
    ) {
        if self.restarting.is_some() {
            return;
        }
        self.restarting = Some(Restarting {
            started: now,
            skip_splash,
            from_startup,
            reason,
        });
    }

    pub(super) fn poll_startup_update(&mut self, now: Instant) {
        let Some(phase) = self.startup_update.as_ref().map(|u| u.phase.clone()) else {
            return;
        };
        match phase {
            StartupUpdatePhase::Checking { started } => match self.updater.status() {
                update::Status::Available { name, .. } => {
                    self.updater.install_at_launch();
                    if matches!(self.updater.status(), update::Status::Available { .. }) {
                        self.updater.install();
                    }
                    self.startup_update = Some(StartupUpdate {
                        phase: StartupUpdatePhase::Downloading { version: name },
                    });
                }
                update::Status::Downloading => {
                    self.startup_update = Some(StartupUpdate {
                        phase: StartupUpdatePhase::Downloading {
                            version: String::new(),
                        },
                    });
                }
                update::Status::Installed => {
                    self.begin_restart(false, true, RestartReason::Update, now);
                }
                update::Status::UpToDate | update::Status::Off | update::Status::Failed(_) => {
                    self.startup_update = None;
                }
                update::Status::Checking => {
                    if now.saturating_duration_since(started) >= STARTUP_CHECK_TIMEOUT {
                        self.skip_startup_update();
                    }
                }
            },
            StartupUpdatePhase::Downloading { .. } => match self.updater.status() {
                update::Status::Installed => {
                    self.begin_restart(false, true, RestartReason::Update, now);
                }
                update::Status::Failed(e) => {
                    self.startup_update = None;
                    self.toast(tr!("update failed: {e}", "アップデートに失敗しました: {e}", "ошибка обновления: {e}"; [] [e]));
                }
                update::Status::Off | update::Status::UpToDate => {
                    self.startup_update = None;
                }
                update::Status::Checking
                | update::Status::Available { .. }
                | update::Status::Downloading => {}
            },
        }
    }

    pub(super) fn poll_restarting(&mut self, now: Instant) {
        let Some(r) = self.restarting.clone() else {
            return;
        };
        let fade_len = if self.cfg.animations {
            RESTART_FADE
        } else {
            Duration::from_millis(80)
        };
        let elapsed = now.saturating_duration_since(r.started);
        let p = (elapsed.as_secs_f32() / fade_len.as_secs_f32()).clamp(0.0, 1.0);
        if let Some(a) = &self.audio {
            let (music, fx) = self.cfg.volumes();
            a.set_volume(music * (1.0 - p), fx * (1.0 - p));
        }
        if elapsed < fade_len {
            return;
        }
        if let Some(a) = &self.audio {
            a.stop();
        }
        // On disk before the new game reads it (saves are written in the background).
        self.cfg.save();
        config::flush_saves();
        if r.reason == RestartReason::Renderer {
            eprintln!(
                "closing: restarting for the renderer ({})",
                self.cfg.graphics_api
            );
        }
        match update::restart(r.skip_splash) {
            Ok(()) => self.quit = true,
            Err(e) => {
                if let Some(a) = &self.audio {
                    let (music, fx) = self.cfg.volumes();
                    a.set_volume(music, fx);
                }
                self.restarting = None;
                self.startup_update = None;
                match r.reason {
                    RestartReason::Update => {
                        self.toast(tr!("installed; restart taiko.rs ({e})", "インストールしました。taiko.rsを再起動してください ({e})", "установлено; перезапустите taiko.rs ({e})"; [] [e]));
                        self.updater = update::Updater::new(false);
                    }
                    RestartReason::Renderer => {
                        self.toast(tr!("restart taiko.rs to switch the renderer ({e})", "レンダラーの切り替えはtaiko.rsの再起動後 ({e})", "рендер сменится после перезапуска taiko.rs ({e})"; [] [e]));
                    }
                }
            }
        }
    }

    pub(super) fn update_now(&mut self) {
        if update::BUILD.is_none()
            && !matches!(
                self.updater.status(),
                update::Status::Available { .. } | update::Status::Installed
            )
        {
            self.toast(
                tr!(
                    "a local build doesn't update itself",
                    "ローカルビルドは自分で更新しません",
                    "локальная сборка не обновляется сама"
                )
                .into(),
            );
            return;
        }
        match self.updater.status() {
            update::Status::Available { name, .. } => {
                self.updater.install();
                self.toast_download(&name);
            }
            update::Status::Installed => {
                if !self.can_restart() {
                    if self.mp.is_some() {
                        self.toast(
                            tr!(
                                "leave multiplayer to restart",
                                "再起動するにはマルチプレイを退出してください",
                                "выйди из мультиплеера для перезапуска"
                            )
                            .into(),
                        );
                    }
                    return;
                }
                self.begin_restart(true, false, RestartReason::Update, Instant::now());
            }
            update::Status::Checking | update::Status::Downloading => {}
            _ => {
                self.updater.check();
                self.toast(
                    tr!(
                        "checking for updates...",
                        "アップデートを確認中...",
                        "проверяем обновления..."
                    )
                    .into(),
                );
            }
        }
    }

    pub(super) fn toast_download(&mut self, build: &str) {
        self.toast(
            tr!("downloading {build}...", "{build}をダウンロード中...", "загрузка {build}..."; [] [build]),
        );
    }

    pub(super) fn can_restart(&self) -> bool {
        let scene = self.behind_settings().unwrap_or(&self.scene);
        (scene.is_select() || scene.update_corner())
            && self.mp.is_none()
            && !self.startup_blocking()
    }

    pub(super) fn presence_due(&self) -> bool {
        self.presence_at
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
    }

    pub(super) fn update_presence(&mut self) {
        if !self.presence_due() {
            return;
        }
        self.presence_at = Some(Instant::now());
        let app_id = if self.cfg.discord_app_id.is_empty() {
            discord::DEFAULT_APP_ID
        } else {
            self.cfg.discord_app_id.as_str()
        };
        if !self.cfg.discord_presence || app_id.is_empty() {
            // Dropping the connection clears the status.
            self.discord = None;
            self.presence = None;
            return;
        }
        let app_id = app_id.to_string();
        let Some((details, state)) = self.presence_text() else {
            return;
        };
        let discord = self
            .discord
            .get_or_insert_with(|| discord::Presence::start(app_id));
        let start = match &self.presence {
            Some(p) if p.details == details => p.start,
            _ => discord::unix_now(),
        };
        let activity = discord::Activity {
            details,
            state,
            start,
        };
        if self.presence.as_ref() != Some(&activity) {
            discord.set(Some(activity.clone()));
            self.presence = Some(activity);
        }
    }

    pub(super) fn presence_text(&self) -> Option<(String, String)> {
        let map_label = multiplayer::map_label;
        let players = |s: &multiplayer::Session| {
            let n = s.players.len();
            let s = if n == 1 { "" } else { "s" };
            let ru = lang::ru_plural(n, ["игрок", "игрока", "игроков"]);
            tr!("{n} player{s}", "{n}人", "{n} {ru}"; [] [n, s])
        };
        let rate_text = |rate: f64| {
            if (rate - 1.0).abs() > 1e-6 {
                format!("  {rate:.2}x")
            } else {
                String::new()
            }
        };
        let lobby = |s: &multiplayer::Session| {
            let n = players(s);
            let details = if s.is_host() {
                tr!("Multiplayer lobby ({n}, hosting)", "マルチのロビー ({n}、ホスト)", "Лобби мультиплеера ({n}, хост)"; [] [n])
            } else {
                tr!("Multiplayer lobby ({n}, in)", "マルチのロビー ({n}、参加中)", "Лобби мультиплеера ({n}, участник)"; [] [n])
            };
            let state =
                s.map.as_ref().map(map_label).unwrap_or_else(|| {
                    tr!("picking a map", "譜面を選択中", "выбирает карту").into()
                });
            (details, state)
        };
        let in_match = || {
            let s = self.mp.as_ref()?;
            let label = s
                .playing_entry()
                .and_then(|i| self.library.get(i))
                .map(Entry::label)
                .or_else(|| s.map.as_ref().map(map_label))
                .unwrap_or_default();
            let (n, rate) = (
                players(s),
                rate_text(s.map.as_ref().map(|m| m.rate).unwrap_or(1.0)),
            );
            Some((
                label,
                tr!("Multiplayer match, {n}{rate}", "マルチの対戦、{n}{rate}", "Матч мультиплеера, {n}{rate}"; [] [n, rate]),
            ))
        };
        if self.idle.amount() >= 1.0 {
            let song = self
                .idle_song()
                .map(|(title, artist)| format!("{artist} - {title}"))
                .unwrap_or_default();
            return Some((tr!("AFK", "離席中", "Отошёл").into(), song));
        }
        Some(if self.scene.in_match() {
            in_match()?
        } else if self.scene.presence_first() {
            self.scene.presence(self)?
        } else if let Some(room) = self.mp.as_ref() {
            lobby(room)
        } else if self.scene.select_screen() && self.player.is_some() {
            let song = self
                .player
                .as_ref()
                .and_then(|p| p.list.entry())
                .and_then(|i| self.library.get(i))
                .map(Entry::label);
            (
                tr!("Listening to music", "音楽を聴いている", "Слушает музыку").into(),
                song.unwrap_or_default(),
            )
        } else if self.on_menu() {
            let song = self
                .idle_song()
                .map(|(title, artist)| format!("{artist} - {title}"))
                .unwrap_or_default();
            (
                tr!("In the main menu", "メインメニュー", "В главном меню").into(),
                song,
            )
        } else if let Some(presence) = self.scene.presence(self) {
            presence
        } else {
            (
                tr!("Choosing a song", "曲を選んでいます", "Выбирает песню").into(),
                self.select
                    .selected()
                    .and_then(|i| self.library.get(i))
                    .map(|e| e.label())
                    .unwrap_or_default(),
            )
        })
    }

    pub(super) fn step_replay_speed(&mut self, by: i32) {
        let (true, Some(game)) = (self.scene.is_play(), self.play.as_deref()) else {
            return;
        };
        if !game.has_constant_speed() {
            self.toast(
                tr!(
                    "this replay's speed changes by itself",
                    "このリプレイの速度は変更できません",
                    "скорость этого повтора меняется сама"
                )
                .into(),
            );
            return;
        }
        let at = REPLAY_SPEEDS
            .iter()
            .position(|&s| s >= self.replay_speed_wanted)
            .unwrap_or(REPLAY_SPEEDS.len() - 1) as i32;
        let next = (at + by).clamp(0, REPLAY_SPEEDS.len() as i32 - 1);
        self.replay_speed_wanted = REPLAY_SPEEDS[next as usize];
    }

    pub(super) fn poll_replay_speed(&mut self) {
        let (Some((entry, _)), Some(game)) = (self.scene.song_play(), self.play.as_deref_mut())
        else {
            self.replay_speed = 1.0;
            self.replay_speed_wanted = 1.0;
            self.replay_speed_rx.cancel();
            return;
        };
        if self.replay_speed_rx.is_busy() {
            match self.replay_speed_rx.poll() {
                Some(Ok((track, speed))) => {
                    let rate = game.rate() * speed;
                    game.change_speed(track, rate, sound(&self.audio), self.play_offset);
                    self.replay_speed = speed;
                }
                Some(Err(e)) => {
                    self.replay_speed_wanted = self.replay_speed;
                    self.status = format!("failed to change the speed: {e}");
                }
                None => {}
            }
            return;
        }
        if self.replay_speed_wanted == self.replay_speed {
            return;
        }
        let speed = self.replay_speed_wanted;
        let rate = game.rate() * speed;
        let Some(sample_rate) = self.audio.as_ref().map(|a| a.rate) else {
            let track = Arc::new(Track {
                samples: Vec::new(),
                rate,
                stream: None,
            });
            game.change_speed(track, rate, None, self.play_offset);
            self.replay_speed = speed;
            return;
        };
        let keep_pitch = game
            .mods()
            .speed(
                1.0,
                game.replay_keep_pitch.unwrap_or(self.cfg.rate_keep_pitch),
            )
            .1;
        let path = preview::audio_path(&self.library[entry]);
        self.replay_speed_rx = Job::spawn(move || {
            let constant = mods::Speed::constant(rate);
            let track = stream::open(&path, sample_rate, constant, keep_pitch).and_then(|t| {
                t.map_or_else(
                    || {
                        audio::decode_shared(&path, sample_rate)
                            .map(|t| audio::with_rate(t, sample_rate, rate, keep_pitch))
                    },
                    Ok,
                )
            });
            track.map(|t| (t, speed))
        });
    }

    pub(super) fn terms_showing(&self) -> bool {
        self.terms.is_some() && !self.in_song() && !self.startup_blocking()
    }

    pub(super) fn terms_answer(&mut self, answer: terms::Answer) {
        let Some(view) = self.terms.take() else {
            return;
        };
        match (answer, view.purpose) {
            (terms::Answer::Agreed, purpose) => {
                self.cfg.terms_version = terms::VERSION;
                self.cfg.save();
                self.send_terms();
                if purpose == terms::Purpose::Register
                    && self.mp_menu.form == multiplayer::Form::Register
                    && self.mp_menu.account.is_none()
                {
                    self.mp_menu.select(multiplayer::Row::Register);
                    self.mp_menu_key(KeyCode::Enter, None);
                }
            }
            (terms::Answer::Declined, terms::Purpose::Register) => {
                self.mp_status = tr!(
                    "an account needs the terms agreed to: SEND CODE shows them again",
                    "アカウントには規約への同意が必要です: 「コードを送信」でもう一度表示します",
                    "для аккаунта нужно согласиться с правилами: ОТПРАВИТЬ КОД покажет их снова"
                )
                .into();
            }
            (terms::Answer::Declined, terms::Purpose::Account) => self.sign_out(tr!(
                "logged out: playing online needs the terms agreed to (they show again when you log in)",
                "ログアウトしました: オンラインで遊ぶには規約への同意が必要です(ログインするとまた表示されます)",
                "ты вышел: для онлайна нужно согласиться с правилами (они покажутся снова при входе)"
            )),
        }
    }

    pub(super) fn send_terms(&mut self) {
        let Some(kept) = self.terms_kept else {
            return;
        };
        let version = self.cfg.terms_version;
        if version <= kept || self.cfg.online_token.is_empty() {
            return;
        }
        self.terms_kept = Some(version);
        let server = self.cfg.online_server.clone();
        let token = self.cfg.online_token.clone();
        std::thread::spawn(move || {
            if let Err(e) = online::call(&server, online::Request::AcceptTerms { token, version }) {
                eprintln!("couldn't record the terms on the server: {e}");
            }
        });
    }

    pub(super) fn sign_out(&mut self, why: &str) {
        self.terms_kept = None;
        self.social = social::Social::default();
        self.select.nominator = false;
        self.admin = false;
        self.select.admin = false;
        self.mapping_sessions = false;
        self.mapping_join = None;
        self.left_mapping = None;
        self.mp_menu.account = None;
        self.mp_menu.has_email = None;
        self.mp_menu.can_host_last_man = false;
        self.mp_menu.new_last_man = false;
        self.mp_menu.form = multiplayer::Form::Main;
        self.mp_menu.code_for = None;
        self.mp_menu.rooms.clear();
        self.wanted_charts.reset();
        self.cfg.online_token.clear();
        self.cfg.save();
        self.mp_status = why.to_string();
        self.mp_menu.cursor = 0;
    }

    pub(super) fn live_play_ms(&self) -> Option<f64> {
        let scene = self.behind_settings().unwrap_or(&self.scene);
        let plays = scene.plays_song();
        let g = self.play.as_deref().filter(|_| plays)?;
        (g.replay().is_none()
            && g.event_health().is_none()
            && !self.auto
            && !g.mods().has(mods::Mod::Autoplay))
        .then_some(g.played_ms())
    }

    pub(super) fn open_map_website(&mut self) {
        let Some(i) = self.select.selected() else {
            return;
        };
        let url = map_url(self.library[i].hash());
        if !open_url(&url) {
            self.toast(url);
        }
    }

    pub(crate) fn has_online_board(&self, e: &Entry) -> bool {
        !e.is_tja() || self.tja_boards
    }

    pub(crate) fn live_is_tja(&self) -> bool {
        let scene = self.behind_settings().unwrap_or(&self.scene);
        scene
            .song_play()
            .map(|p| p.0)
            .or_else(|| scene.map_entry().filter(|_| scene.in_match()))
            .or_else(|| self.mp.as_ref().and_then(|s| s.playing_entry()))
            .and_then(|i| self.library.get(i))
            .is_some_and(Entry::is_tja)
    }

    pub(super) fn live_map(&self) -> Option<online::PlayedMap> {
        let scene = self.behind_settings().unwrap_or(&self.scene);
        let entry = scene
            .song_play()
            .map(|p| p.0)
            .or_else(|| scene.map_entry().filter(|_| scene.in_match()));
        if let Some(e) = entry.and_then(|i| self.library.get(i)) {
            return Some(online::PlayedMap {
                hash: e.hash(),
                name: e.label(),
                set_id: e.set_id(),
            });
        }
        let map = self.mp.as_ref()?.map.as_ref()?;
        Some(online::PlayedMap {
            hash: map.hash,
            name: format!("{} - {} [{}]", map.artist, map.title, map.version),
            set_id: map.set_id,
        })
    }

    pub(super) fn track_play(&mut self) {
        if self.live_is_tja() {
            self.playing = None;
            self.play_attempt = None;
            return;
        }
        if let Some(ms) = self.live_play_ms() {
            let (before, map) = match self.playing.take() {
                Some(playing) => playing,
                None => (0.0, self.live_map()),
            };
            self.session_play_ms += (ms - before).max(0.0);
            self.playing = Some((ms, map));
            self.follow_attempt();
            return;
        }
        let Some(request) = self.played_request() else {
            return;
        };
        let server = self.cfg.online_server.clone();
        std::thread::spawn(move || {
            if let Err(e) = online::call(&server, request) {
                eprintln!("counting the play: {e}");
            }
        });
    }

    pub(super) fn send_vote(&self, map: online::PlayedMap, vote: Option<online::MapVote>) {
        let Some(request) = self.vote_request(map, vote) else {
            return;
        };
        let server = self.cfg.online_server.clone();
        std::thread::spawn(move || {
            if let Err(e) = online::call(&server, request) {
                eprintln!("sending the vote: {e}");
            }
        });
    }

    pub(super) fn vote_request(
        &self,
        map: online::PlayedMap,
        vote: Option<online::MapVote>,
    ) -> Option<online::Request> {
        (!self.cfg.online_token.is_empty()).then(|| online::Request::MapVote {
            token: self.cfg.online_token.clone(),
            map,
            vote,
        })
    }

    pub(super) fn follow_attempt(&mut self) {
        let scene = self.behind_settings().unwrap_or(&self.scene);
        let from = scene.song_play().and_then(|(_, from)| from);
        let in_match = scene.in_match();
        let Some(g) = self.play.as_deref() else {
            return;
        };
        let st = g.stats();
        let ms = |t: f64| t.max(0.0) as u64;
        let live = self.play_attempt.get_or_insert_with(|| LiveAttempt {
            attempt: online::PlayedAttempt {
                ended: online::AttemptEnd::Quit,
                at_ms: 0,
                length_ms: 0,
                from_ms: None,
                great: 0,
                ok: 0,
                miss: 0,
                max_combo: 0,
                mods: g.mods().list(),
                rate: g.rate(),
                scroll_speed: g.scroll_speed(),
                from_journey: self.journey.in_play,
            },
            failed: false,
            failed_early: false,
            in_match: false,
        });
        let a = &mut live.attempt;
        a.at_ms = ms(g.time());
        a.length_ms = ms(g.end_time());
        a.from_ms = from.map(ms);
        (a.great, a.ok, a.miss, a.max_combo) = (st.great, st.ok, st.miss, st.max_combo);
        live.failed = g.failed();
        live.failed_early = g.failed_early();
        live.in_match = in_match;
    }

    pub(super) fn played_request(&mut self) -> Option<online::Request> {
        let attempt = self.play_attempt.take();
        let (ms, map) = self.playing.take()?;
        if ms < 1000.0 || self.cfg.online_token.is_empty() {
            return None;
        }
        let attempt = attempt.filter(|_| map.is_some()).map(|live| {
            let ended = self.attempt_end(&live);
            online::PlayedAttempt {
                ended,
                ..live.attempt
            }
        });
        Some(online::Request::Played {
            token: self.cfg.online_token.clone(),
            ms: ms as u64,
            map,
            attempt,
        })
    }

    pub(super) fn attempt_end(&self, live: &LiveAttempt) -> online::AttemptEnd {
        let scene = self.behind_settings().unwrap_or(&self.scene);
        if live.in_match {
            online::AttemptEnd::Match
        } else if live.failed_early {
            online::AttemptEnd::Failed
        } else if scene.screen_as::<Loading>().is_some_and(|l| l.retry) {
            online::AttemptEnd::Restarted
        } else if scene.screen_is::<ResultsScreen>() {
            if live.failed {
                online::AttemptEnd::Failed
            } else {
                online::AttemptEnd::Finished
            }
        } else {
            online::AttemptEnd::Quit
        }
    }

    pub(super) fn call_loved(&mut self, ask: LovedAsk) {
        let request = match &ask {
            LovedAsk::Change(set, loved, version) => online::Request::SetLoved {
                token: self.cfg.online_token.clone(),
                set: *set,
                loved: *loved,
                version: version.clone(),
            },
            LovedAsk::Maps => online::Request::LovedMaps,
            LovedAsk::Sets => online::Request::LovedSets,
        };
        let (tx, rx) = mpsc::channel();
        let server = self.cfg.online_server.clone();
        std::thread::spawn(move || {
            let _ = tx.send(online::call(&server, request));
        });
        self.loved_call = Some((rx, ask));
    }

    pub(super) fn poll_custom(&mut self, now: Instant) {
        let due = self.custom_asked.is_none_or(|t| {
            self.scene.is_select() && now.saturating_duration_since(t) >= CUSTOM_REFRESH
        });
        // taiko.rs's own folder is known by its manifests offline too; the rest (copies in osu!'s
        // Songs folder) only with the website to ask.
        let official = online::is_official(&self.cfg.online_server);
        if due && self.custom_call.is_idle() && !self.library.is_empty() {
            self.custom_asked = Some(now);
            self.ensure_library_indices();
            let folders = if official {
                self.library_indices.folders()
            } else {
                self.library_indices.own_folders()
            };
            self.custom_call = Job::spawn(move || {
                let known: std::collections::HashMap<PathBuf, u32> = folders
                    .iter()
                    .filter_map(|d| custom::sidecar_id(d).map(|id| (d.clone(), id)))
                    .collect();
                if !official {
                    return (known, Vec::new(), None);
                }
                if known.is_empty() {
                    return (known, Vec::new(), Some(Vec::new()));
                }
                let mut ids: Vec<u32> = known.values().copied().collect();
                ids.sort_unstable();
                ids.dedup();
                // A failed answer keeps them listed as custom, not approved.
                let Some(sets) = custom::site_sets(&ids) else {
                    return (known, Vec::new(), None);
                };
                let approved = sets.iter().filter(|s| s.approved).map(|s| s.id).collect();
                let mut outdated: Vec<u32> = known
                    .iter()
                    .filter(|(dir, id)| {
                        sets.iter()
                            .find(|s| s.id == **id)
                            .is_some_and(|s| custom::outdated(dir, s))
                    })
                    .map(|(_, id)| *id)
                    .collect();
                outdated.sort_unstable();
                outdated.dedup();
                (known, approved, Some(outdated))
            });
        }
        match self.custom_call.poll() {
            None => {}
            Some((folders, approved, outdated)) => {
                if let Some(outdated) = outdated {
                    // An update on its way keeps its state.
                    let updates = &mut self.select.custom_updates;
                    for &id in folders.values() {
                        if updates.get(&id) != Some(&ui::SetUpdate::Updating) {
                            let state = if outdated.contains(&id) {
                                ui::SetUpdate::Available
                            } else {
                                ui::SetUpdate::UpToDate
                            };
                            updates.insert(id, state);
                        }
                    }
                }
                let changed = if official {
                    let approved_set: std::collections::HashSet<u32> =
                        approved.into_iter().collect();
                    let diff = self.select.custom_folder != folders
                        || self.select.custom_approved != approved_set;
                    self.select.custom_folder = folders;
                    self.select.custom_approved = approved_set;
                    diff
                } else {
                    let mut next = self.select.custom_folder.clone();
                    next.retain(|d, _| !library::is_own_map(d));
                    next.extend(folders);
                    let diff = self.select.custom_folder != next;
                    self.select.custom_folder = next;
                    diff
                };
                if changed
                    && (!self.select.filter.is_empty()
                        || self.select.lists_by_status()
                        || self.select.lens_ui.is_some())
                {
                    self.select.refilter(&self.library);
                }
            }
        }
    }

    pub(super) fn call_epic(&mut self, ask: EpicAsk) {
        let request = match &ask {
            EpicAsk::List => online::Request::EpicMaps,
            EpicAsk::Change(map, epic) => online::Request::SetEpic {
                token: self.cfg.online_token.clone(),
                map: map.clone(),
                epic: *epic,
            },
        };
        let server = self.cfg.online_server.clone();
        self.epic_call = Job::spawn(move || (ask, online::call(&server, request)));
    }

    pub(super) fn poll_epic(&mut self) {
        if !self.epic_asked && self.epic_call.is_idle() {
            self.epic_asked = true;
            self.call_epic(EpicAsk::List);
        }
        let Some((ask, result)) = self.epic_call.poll() else {
            return;
        };
        let list = match (result, ask) {
            (Ok(online::Reply::EpicMaps(list)), EpicAsk::List) => list,
            (Ok(online::Reply::EpicMaps(list)), EpicAsk::Change(map, on)) => {
                let what = match &map {
                    online::EpicMap::Set {
                        set,
                        version: Some(v),
                    } => format!("[{v}] of set {set}"),
                    online::EpicMap::Set { set, version: None } => format!("set {set}"),
                    online::EpicMap::Custom(id) => format!("custom set {id}"),
                };
                self.toast(if on {
                    format!("{what} is EPIC on taiko.rs now")
                } else {
                    format!("{what} isn't EPIC on taiko.rs any more")
                });
                list
            }
            (Err(e), EpicAsk::Change(..)) => {
                self.toast(format!("couldn't: {e}"));
                return;
            }
            _ => return,
        };
        let epic = ui::ServerEpic::from_list(list);
        self.browse.set_epic(&epic);
        self.select.server_epic = epic;
        if !self.select.filter.is_empty() {
            self.select.refilter(&self.library);
        }
    }

    pub(super) fn poll_loved(&mut self) {
        if !self.loved_asked && self.loved_call.is_none() {
            self.loved_asked = true;
            self.call_loved(LovedAsk::Maps);
        }
        let Some((rx, _)) = &self.loved_call else {
            return;
        };
        let Ok(result) = rx.try_recv() else { return };
        let Some((_, ask)) = self.loved_call.take() else {
            return;
        };
        let loved: Option<ui::ServerLoved> = match (result, &ask) {
            (Ok(online::Reply::LovedMaps(maps)), _) => Some(maps.into_iter().collect()),
            // Just the sets: the whole of each (the server doesn't love single difficulties yet).
            (Ok(online::Reply::LovedSets(sets)), LovedAsk::Maps | LovedAsk::Sets) => {
                Some(sets.into_iter().map(|s| (s, Vec::new())).collect())
            }
            (Ok(online::Reply::LovedSets(_)), LovedAsk::Change(set, on, version)) => {
                let what = match version {
                    Some(v) => format!("[{v}] of set {set}"),
                    None => format!("set {set}"),
                };
                self.toast(if *on {
                    format!("loved {what} on taiko.rs: its plays give pp now")
                } else {
                    format!("{what} isn't loved on taiko.rs any more")
                });
                self.call_loved(LovedAsk::Maps);
                None
            }
            (Err(e), LovedAsk::Change(..)) => {
                self.toast(format!("couldn't: {e}"));
                None
            }
            // A server from before `LovedMaps`: the sets alone.
            (Err(_), LovedAsk::Maps) => {
                self.call_loved(LovedAsk::Sets);
                None
            }
            _ => None,
        };
        if let Some(loved) = loved {
            self.browse.set_loved_here(loved.keys().copied());
            self.select.server_loved = loved;
            if !self.select.filter.is_empty() {
                self.select.refilter(&self.library);
            }
        }
    }

    pub(super) fn poll_online(&mut self) {
        self.poll_server_move();
        self.poll_mapping();
        self.poll_loved();
        self.poll_epic();
        self.wanted_charts.maybe_start(
            &self.cfg.online_server,
            &self.cfg.online_token,
            &self.library,
            self.scan.is_running(),
        );
        self.poll_custom(Instant::now());
        self.poll_custom_move();
        let menu = &mut self.mp_menu;
        if !menu.session_loaded {
            menu.session_loaded = true;
            if !self.cfg.online_token.is_empty() {
                menu.account = Some(self.cfg.online_user.clone());
                menu.user = self.cfg.online_user.clone();
                let token = self.cfg.online_token.clone();
                menu.account_call(
                    &self.cfg.online_server,
                    online::Request::WhoAmI {
                        token,
                        device: online::install_id(),
                    },
                );
            }
        }
        if let Some(rx) = &menu.account_request {
            match rx.try_recv() {
                Ok(result) => {
                    menu.account_request = None;
                    match result {
                        Ok(online::Reply::Account {
                            name,
                            token,
                            nominator,
                            admin,
                            email,
                            features,
                            terms: terms_kept,
                            server,
                        }) => {
                            self.select.nominator = nominator;
                            self.admin = admin;
                            menu.can_host_last_man = admin
                                && features.iter().any(|f| f == taiko_proto::last_man::FEATURE);
                            menu.new_last_man &= menu.can_host_last_man;
                            self.select.admin = admin;
                            self.social.admin = admin;
                            self.epic_asked = false;
                            self.mapping_sessions = taiko_proto::mapping::supported(&features);
                            self.journey_supported =
                                features.iter().any(|f| f == online::JOURNEY_FEATURE);
                            self.wanted_charts.set_supported(
                                features.iter().any(|f| f == online::WANTED_CHARTS_FEATURE),
                            );
                            self.loved_asked = false;
                            let fresh = menu.account.as_deref() != Some(&name)
                                || self.cfg.online_token != token;
                            menu.account = Some(name.clone());
                            menu.online = Some(Ok(()));
                            menu.has_email = email;
                            menu.asking = None;
                            let reset =
                                menu.form == multiplayer::Form::Reset && menu.code_for.is_some();
                            if menu.form != multiplayer::Form::Main || menu.code_for.is_some() {
                                menu.open(multiplayer::Form::Main);
                            }
                            if reset {
                                self.mp_status = tr!("password changed: you're logged in as {name}", "パスワードを変更しました: {name} でログイン中", "пароль изменён, ты вошёл как {name}"; [] [name]);
                            } else if fresh {
                                self.mp_status = tr!("logged in as {name}", "{name} でログインしました", "ты вошёл как {name}"; [] [name]);
                            }
                            // Local plays take the account's name. Plays under a local name (the
                            // computer's user, at first) move to it; another account's stay theirs.
                            if self.cfg.mp_name != name {
                                let local = self.cfg.mp_name != self.cfg.online_user;
                                if local {
                                    match scores::rename_player(
                                        &mut self.scores,
                                        &self.cfg.mp_name,
                                        &name,
                                    ) {
                                        Ok(0) => {}
                                        Ok(n) => {
                                            self.toast = Some(Toast::new(
                                                tr!("{n} local plays now show as {name}", "ローカルの {n} プレイを {name} の名前にしました", "локальные игры ({n}) теперь под ником {name}"; [] [n, name]),
                                                Duration::from_secs(5),
                                            ))
                                        }
                                        Err(e) => eprintln!("couldn't rename the local plays: {e}"),
                                    }
                                }
                                self.cfg.mp_name = name.clone();
                            }
                            if fresh {
                                menu.cursor = 0;
                                // A new login: reconnect the social side with its token.
                                self.social = social::Social::default();
                                if email == Some(false) {
                                    self.toast = Some(Toast::new(tr!("no email on your account: link one in the Online menu to reset a forgotten password", "アカウントにメールがありません: オンラインメニューで登録するとパスワードを再設定できます", "к аккаунту не привязана почта: привяжи её в меню онлайна, чтобы можно было сбросить пароль").into(), Duration::from_secs(8)));
                                }
                            }
                            self.cfg.online_user = name;
                            self.cfg.online_token = token;
                            self.cfg.save();
                            self.mp_menu.refresh(&self.cfg.online_server);
                            // The server keeps the agreement: agreed on another install counts
                            // here, and agreed here goes to the server.
                            self.terms_kept = online::keeps_terms(&features).then_some(terms_kept);
                            if self.terms_kept.is_some() && terms_kept > self.cfg.terms_version {
                                self.cfg.terms_version = terms_kept;
                                self.cfg.save();
                            }
                            self.send_terms();
                            if self.cfg.terms_version < terms::VERSION && self.terms.is_none() {
                                self.terms = Some(terms::View::new(terms::Purpose::Account));
                            }
                            if let Some(server) = server {
                                self.follow_server(server);
                            }
                        }
                        Ok(online::Reply::CodeSent(to)) => {
                            menu.code_for = menu.asking.take();
                            menu.code.clear();
                            self.mp_status = tr!("code sent to {to}: look in spam too if it isn't there", "{to} にコードを送信しました: 見つからなければ迷惑メールも確認", "код отправлен на {to}: если его нет, загляни в спам"; [] [to]);
                            menu.select(multiplayer::Row::Code);
                        }
                        Ok(online::Reply::EmailLinked(to)) => {
                            menu.has_email = Some(true);
                            menu.open(multiplayer::Form::Main);
                            self.mp_status = tr!("email linked: {to}", "メールを登録しました: {to}", "почта привязана: {to}"; [] [to]);
                        }
                        Ok(_) => {}
                        Err(e) if e.contains("session") => self.sign_out(&e),
                        Err(e) => {
                            if online::is_unreachable(&e) {
                                menu.online = Some(Err(e.clone()));
                            }
                            self.mp_status = if e.starts_with("wrong name or password")
                                && menu.account.is_none()
                            {
                                menu.select(multiplayer::Row::Password);
                                tr!("wrong name or password (forgot it? FORGOT PASSWORD below)", "名前かパスワードが違います(忘れたら下の「パスワードを忘れた?」)", "неверный ник или пароль (забыл? жми ЗАБЫЛ ПАРОЛЬ ниже)").into()
                            } else {
                                e
                            };
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => menu.account_request = None,
            }
        }
        let menu = &mut self.mp_menu;
        if let Some(rx) = &menu.rooms_request {
            match rx.try_recv() {
                Ok(result) => {
                    menu.rooms_request = None;
                    match result {
                        Ok(rooms) => {
                            let on = match menu.row() {
                                multiplayer::Row::Lobby(k) => menu.rooms.get(k).map(|r| r.id),
                                _ => None,
                            };
                            menu.rooms = rooms;
                            menu.online = Some(Ok(()));
                            match on.and_then(|id| menu.rooms.iter().position(|r| r.id == id)) {
                                Some(k) => menu.select(multiplayer::Row::Lobby(k)),
                                None => menu.cursor = menu.cursor.min(menu.rows().len() - 1),
                            }
                        }
                        Err(e) => {
                            menu.rooms.clear();
                            menu.online = Some(Err(e));
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => menu.rooms_request = None,
            }
        }
        if self.scene.screen_is::<MpMenu>()
            && self
                .mp_menu
                .last_refresh
                .is_none_or(|t| t.elapsed() > Duration::from_secs(4))
        {
            self.mp_menu.refresh(&self.cfg.online_server);
        }
    }

    pub(super) fn follow_server(&mut self, server: String) {
        let from = self.cfg.online_server.clone();
        let server = server.trim().to_string();
        let trusted = self.trusted_server;
        if server == from.trim()
            || !trusted(&from)
            || !trusted(&server)
            || self.cfg.online_token.is_empty()
            || self.server_move.is_busy()
        {
            return;
        }
        let token = self.cfg.online_token.clone();
        let name = self.cfg.online_user.clone();
        self.server_move = Job::spawn(move || {
            match online::call(
                &server,
                online::Request::WhoAmI {
                    token,
                    device: online::install_id(),
                },
            ) {
                Ok(online::Reply::Account { name: answered, .. }) if answered == name => {
                    Some((from, server))
                }
                _ => None,
            }
        });
    }

    pub(super) fn poll_server_move(&mut self) {
        let Some(Some((from, server))) = self.server_move.poll() else {
            return;
        };
        if self.cfg.online_server != from {
            return;
        }
        eprintln!("the online server moved to {server}");
        self.cfg.online_server = server;
        self.cfg.save();
        self.social = social::Social::default();
        self.mp_menu.refresh(&self.cfg.online_server);
    }

    pub(super) fn map_status(&self, i: usize) -> Option<(&'static str, u32)> {
        let e = self.library.get(i)?;
        if e.is_tja() {
            return Some(("TJA", ui::TJA_COLOUR));
        }
        // Never for a map in taiko.rs's own folder: osu! isn't asked about those.
        let edited = self.select.edited.contains(&e.path) && !e.is_own();
        // As the song list has it (`Select::status_of`): an edited copy is nobody's.
        let custom = e
            .path
            .parent()
            .and_then(|d| self.select.custom_folder.get(d));
        if let Some(id) = custom.filter(|_| !edited) {
            return Some(if self.select.custom_approved.contains(id) {
                ("CUSTOM APPROVED", 0x4fd1b0)
            } else {
                ("CUSTOM", 0x9b6cff)
            });
        }
        let Some(set) = e.set_id().filter(|_| !edited) else {
            return Some(("NOT SUBMITTED", 0x8a8aa0));
        };
        if ui::loved_here(&self.select.server_loved, e) {
            return Some(("LOVED HERE", 0xff66aa));
        }
        if let Some(Some(s)) = self.set_status.get(&set) {
            let known = match s.as_str() {
                "ranked" => Some(("RANKED", 0xb3ff66)),
                "approved" => Some(("APPROVED", 0xb3ff66)),
                "qualified" => Some(("QUALIFIED", 0x66ccff)),
                "loved" => Some(("LOVED", 0xff66aa)),
                "pending" => Some(("PENDING", 0xffd966)),
                "wip" => Some(("WIP", 0xffd966)),
                "graveyard" => Some(("GRAVEYARD", 0x8a8aa0)),
                _ => None,
            };
            if known.is_some() {
                return known;
            }
        }
        Some(match self.db_status.get(&e.path)? {
            4 => ("RANKED", 0xb3ff66),
            5 => ("APPROVED", 0xb3ff66),
            6 => ("QUALIFIED", 0x66ccff),
            7 => ("LOVED", 0xff66aa),
            2 => ("PENDING", 0xffd966),
            1 => ("NOT SUBMITTED", 0x8a8aa0),
            _ => return None,
        })
    }

    pub(crate) fn journey_map_is_epic(
        &self,
        item: &online::JourneyItem,
        entry: Option<&Entry>,
    ) -> bool {
        if let Some(id) = item.custom_id {
            return self.select.server_epic.custom.contains(&id);
        }
        if let Some(e) = entry {
            return self.select.is_epic(e);
        }
        item.set_id
            .and_then(|set| self.select.server_epic.sets.get(&set))
            .is_some_and(|v| ui::covers(v, &item.version))
    }

    pub(crate) fn journey_map_status(
        &self,
        item: &online::JourneyItem,
        entry: Option<&Entry>,
        library_idx: Option<usize>,
    ) -> Option<(&'static str, u32)> {
        if let Some(e) = entry {
            if e.is_tja() {
                return Some(("TJA", ui::TJA_COLOUR));
            }
            if let Some(i) = library_idx {
                return self.map_status(i);
            }
        }
        if let Some(id) = item.custom_id {
            return Some(if self.select.custom_approved.contains(&id) {
                ("CUSTOM APPROVED", 0x4fd1b0)
            } else {
                ("CUSTOM", 0x9b6cff)
            });
        }
        let Some(set) = item.set_id.or_else(|| entry.and_then(Entry::set_id)) else {
            return Some(("NOT SUBMITTED", 0x8a8aa0));
        };
        if self
            .select
            .server_loved
            .get(&set)
            .is_some_and(|v| ui::covers(v, &item.version))
        {
            return Some(("LOVED HERE", 0xff66aa));
        }
        if let Some(Some(s)) = self.set_status.get(&set) {
            let known = match s.as_str() {
                "ranked" => Some(("RANKED", 0xb3ff66)),
                "approved" => Some(("APPROVED", 0xb3ff66)),
                "qualified" => Some(("QUALIFIED", 0x66ccff)),
                "loved" => Some(("LOVED", 0xff66aa)),
                "pending" => Some(("PENDING", 0xffd966)),
                "wip" => Some(("WIP", 0xffd966)),
                "graveyard" => Some(("GRAVEYARD", 0x8a8aa0)),
                _ => None,
            };
            if known.is_some() {
                return known;
            }
        }
        let path = &entry?.path;
        Some(match self.db_status.get(path)? {
            4 => ("RANKED", 0xb3ff66),
            5 => ("APPROVED", 0xb3ff66),
            6 => ("QUALIFIED", 0x66ccff),
            7 => ("LOVED", 0xff66aa),
            2 => ("PENDING", 0xffd966),
            1 => ("NOT SUBMITTED", 0x8a8aa0),
            _ => return None,
        })
    }

    pub(super) fn status_cache_due(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.status_saved) >= Duration::from_secs(15)
    }

    pub(super) fn apply_cached_statuses(&mut self) {
        for e in &self.library {
            let code = e
                .set_id()
                .and_then(|set| self.status_cache.status(set))
                .and_then(search::status_code);
            if let Some(code) = code {
                self.select.status.insert(e.path.clone(), code);
            }
        }
    }

    pub(super) fn start_status_sweep(&mut self) {
        // A newer sweep (more maps came in) takes over from one still asking.
        static LATEST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if cfg!(test) {
            return;
        }
        let generation = LATEST.fetch_add(1, Ordering::SeqCst) + 1;
        let now = setstatus::now();
        let mut maps: Vec<(u32, u32)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for e in &self.library {
            let (Some(set), Some(map)) = (e.meta.set_id, e.meta.beatmap_id) else {
                continue;
            };
            let sure = matches!(self.db_status.get(&e.path), Some(4 | 5 | 7));
            if !sure && self.status_cache.due(set, now) && seen.insert(set) {
                maps.push((set, map));
            }
        }
        if maps.is_empty() {
            return;
        }
        let (server, token) = (
            self.cfg.online_server.clone(),
            self.cfg.online_token.clone(),
        );
        let tx = self.set_status_tx.clone();
        let verdict_tx = self.pp_verdict_tx.clone();
        std::thread::spawn(move || {
            let mut failed = 0;
            // The server looks up what it doesn't know in the background (some 45 maps a second):
            // ask again, now and then, about what's left.
            for round in 0..STATUS_ROUNDS {
                if round > 0 {
                    std::thread::sleep(Duration::from_secs(STATUS_ROUND_SECS));
                }
                if LATEST.load(Ordering::SeqCst) != generation {
                    return;
                }
                let mut left = Vec::new();
                for chunk in maps.chunks(online::MAX_STATUS_MAPS) {
                    match online::call(
                        &server,
                        online::Request::SetStatuses {
                            token: token.clone(),
                            maps: chunk.to_vec(),
                            pp: true,
                        },
                    ) {
                        Ok(online::Reply::SetVerdicts(verdicts)) => {
                            failed = 0;
                            let got: std::collections::HashSet<u32> = verdicts
                                .iter()
                                .filter(|v| !v.status.is_empty() && v.gives_pp().is_some())
                                .map(|v| v.set)
                                .collect();
                            left.extend(
                                chunk.iter().filter(|(set, _)| !got.contains(set)).copied(),
                            );
                            for v in verdicts {
                                let status = (!v.status.is_empty()).then(|| v.status.clone());
                                if status.is_some_and(|s| tx.send((v.set, Some(s))).is_err())
                                    || verdict_tx.send((v.set, v.gives_pp())).is_err()
                                {
                                    return;
                                }
                            }
                        }
                        // A server from before verdicts: the statuses alone.
                        Ok(online::Reply::SetStatuses(found)) => {
                            failed = 0;
                            let got: std::collections::HashSet<u32> =
                                found.iter().map(|(set, _)| *set).collect();
                            left.extend(
                                chunk.iter().filter(|(set, _)| !got.contains(set)).copied(),
                            );
                            for (set, status) in found {
                                if tx.send((set, Some(status))).is_err() {
                                    return;
                                }
                            }
                        }
                        _ => {
                            failed += 1;
                            left.extend_from_slice(chunk);
                        }
                    }
                }
                maps = left;
                // Without a login the server only says what it has: nothing more will come.
                if maps.is_empty() || failed >= 3 || token.is_empty() {
                    break;
                }
            }
        });
    }

    pub(super) fn poll_set_status(&mut self, now: Instant) {
        let mut ensured = false;
        while let Ok((set, status)) = self.set_status_rx.try_recv() {
            // The mirrors know graveyard from pending, which osu!.db doesn't: the search uses theirs.
            if let Some(code) = status.as_deref().and_then(search::status_code) {
                if !ensured {
                    self.ensure_library_indices();
                    ensured = true;
                }
                for &i in self.library_indices.set_entries(set) {
                    self.select
                        .status
                        .insert(self.library[i].path.clone(), code);
                }
            }
            if let Some(status) = &status {
                self.status_cache.put(set, status, setstatus::now());
                self.status_new = true;
            }
            self.set_status.insert(set, status);
        }
        while let Ok((set, verdict)) = self.pp_verdict_rx.try_recv() {
            match verdict {
                Some(gives) => {
                    self.pp_verdict.insert(set, gives);
                }
                None => {
                    self.pp_verdict.remove(&set);
                }
            }
        }
        if self.status_sweep_due.is_some_and(|t| now >= t) {
            self.status_sweep_due = None;
            self.start_status_sweep();
        }
        if self.status_cache_due(now) {
            self.status_cache.save();
            self.status_saved = now;
        }
        let by_status = self.select.lists_by_status();
        if self.status_new
            && by_status
            && now.saturating_duration_since(self.status_resorted) >= Duration::from_secs(10)
        {
            self.status_new = false;
            self.status_resorted = now;
            self.select.refilter(&self.library);
        }
        let (set, map) = if self.scene.screen_is::<screens::journey::JourneyScreen>() {
            let lib_idx = self.journey.current_library_index(&self.library);
            let cur = self.journey.current();
            let entry = cur.and_then(|q| match &q.source {
                crate::journey::MapSource::Local(_) | crate::journey::MapSource::Saved(_) => {
                    lib_idx.and_then(|i| self.library.get(i))
                }
                crate::journey::MapSource::Cached { entry, .. } => Some(entry.as_ref()),
                _ => None,
            });
            let set = cur
                .and_then(|q| q.item.set_id)
                .or_else(|| entry.and_then(Entry::set_id));
            let map = entry.and_then(|e| e.meta.beatmap_id);
            (set, map)
        } else {
            let selected = self.select.selected().and_then(|i| self.library.get(i));
            (
                selected.and_then(Entry::set_id),
                selected.and_then(|e| e.meta.beatmap_id),
            )
        };
        let wants_verdict = |s: &u32| {
            map.is_some()
                && !self.pp_verdict.contains_key(s)
                && self
                    .verdict_asked
                    .get(s)
                    .is_none_or(|t| now.saturating_duration_since(*t) >= VERDICT_AGAIN)
        };
        let Some(set) = set.filter(|s| !self.set_status.contains_key(s) || wants_verdict(s)) else {
            self.status_wait = None;
            return;
        };
        match self.status_wait {
            Some((s, since)) if s == set => {
                if now.saturating_duration_since(since) < Duration::from_millis(500) {
                    return;
                }
            }
            _ => {
                self.status_wait = Some((set, now));
                return;
            }
        }
        self.status_wait = None;
        if let Some(map) = map.filter(|_| wants_verdict(&set)) {
            self.verdict_asked.insert(set, now);
            self.ask_verdict(set, map);
        }
        if self.set_status.contains_key(&set) {
            return;
        }
        self.set_status.insert(set, None);
        if cfg!(test) {
            return;
        }
        let tx = self.set_status_tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send((set, download::set_status(set).ok()));
        });
    }

    pub(super) fn ask_verdict(&self, set: u32, map: u32) {
        if cfg!(test) {
            return;
        }
        let (server, token) = (
            self.cfg.online_server.clone(),
            self.cfg.online_token.clone(),
        );
        let (tx, verdict_tx) = (self.set_status_tx.clone(), self.pp_verdict_tx.clone());
        std::thread::spawn(move || {
            let request = online::Request::SetStatuses {
                token,
                maps: vec![(set, map)],
                pp: true,
            };
            match online::call(&server, request) {
                Ok(online::Reply::SetVerdicts(verdicts)) => {
                    for v in verdicts.into_iter().filter(|v| v.set == set) {
                        if !v.status.is_empty() {
                            let _ = tx.send((set, Some(v.status.clone())));
                        }
                        let _ = verdict_tx.send((set, v.gives_pp()));
                    }
                }
                Ok(online::Reply::SetStatuses(found)) => {
                    for (s, status) in found.into_iter().filter(|(s, _)| *s == set) {
                        let _ = tx.send((s, Some(status)));
                    }
                }
                _ => {}
            }
        });
    }

    pub(super) fn installed_sets(&mut self) -> &std::collections::HashSet<u32> {
        self.library_indices
            .installed(&self.library, &self.select.gone)
    }

    pub(super) fn start_download(&mut self, set: download::SetInfo) {
        let here = match set.custom {
            Some(_) => self.select.custom_folder.values().any(|&id| id == set.id),
            None => self.installed_sets().contains(&set.id),
        };
        if here && set.custom.is_some() {
            let older = self.select.custom_updates.get(&set.id) == Some(&ui::SetUpdate::Available);
            let entry = self.library.iter().position(|e| {
                e.path
                    .parent()
                    .and_then(|d| self.select.custom_folder.get(d))
                    == Some(&set.id)
            });
            if let (true, Some(entry)) = (older, entry)
                && let Some(folder) = self.library[entry].path.parent().map(Path::to_path_buf)
            {
                self.start_custom_update(set, folder);
                return;
            }
        }
        if here {
            self.toast(format!(
                "{} - {} is already in your songs",
                set.artist, set.title
            ));
            return;
        }
        if self.downloads.iter().any(|j| j.set.same(&set)) {
            return;
        }
        self.browse.failed_jobs.retain(|(s, _)| !s.same(&set));
        let job = match set.custom {
            Some(_) => download::start_custom(set, self.custom_dir.clone(), None),
            None => download::start(set, self.songs_dir.clone()),
        };
        self.downloads.push(job);
    }

    pub(super) fn play_downloaded(&mut self, set: &download::SetInfo) {
        self.play_set(
            set.custom.is_some(),
            set.id,
            &format!("{} - {}", set.artist, set.title),
        );
    }

    pub(super) fn play_set(&mut self, custom: bool, id: u32, name: &str) {
        let custom_folders: Vec<&Path> = if custom {
            self.select
                .custom_folder
                .iter()
                .filter(|(_, i)| **i == id)
                .map(|(dir, _)| dir.as_path())
                .collect()
        } else {
            Vec::new()
        };
        let maps = main_maps(self.library.iter().filter(|e| {
            !self.select.gone.contains(&e.path)
                && if custom {
                    e.path.parent().is_some_and(|d| custom_folders.contains(&d))
                } else {
                    e.set_id() == Some(id)
                }
        }));
        if maps.is_empty() {
            self.toast(format!("{name} isn't in your songs"));
            return;
        }
        self.browse.menu = None;
        self.scene = SongSelect::scene();
        self.reveal_maps(maps);
    }

    pub(super) fn poll_pp_backfill(&mut self) {
        if !self.pp_backfill_started {
            self.pp_backfill_started = true;
            let missing: Vec<PathBuf> = self
                .scores
                .iter()
                .filter(|r| r.pp.is_none())
                .map(|r| r.file.clone())
                .collect();
            if !missing.is_empty() {
                self.pp_backfill = Job::from_receiver(scores::backfill_pp(missing));
            }
        }
        let Some(found) = self.pp_backfill.poll() else {
            return;
        };
        if found.is_empty() {
            return;
        }
        let found: std::collections::HashMap<PathBuf, f64> = found.into_iter().collect();
        for row in &mut self.scores {
            if let Some(&pp) = found.get(&row.file) {
                row.pp = Some(pp);
            }
        }
        if let Err(e) = scores::rewrite_index(&self.scores) {
            eprintln!("couldn't save the scores' pp: {e}");
        }
    }

    pub(super) fn poll_online_scores(&mut self) {
        let mut done = Vec::new();
        self.submits
            .retain_mut(|submit| match submit.poll(&mut self.score_outbox) {
                Ok(reply) => {
                    done.push((submit.key.clone(), submit.again, reply));
                    false
                }
                Err(mpsc::TryRecvError::Empty) => true,
                Err(mpsc::TryRecvError::Disconnected) => false,
            });
        for (key, again, sent) in done {
            let r = match sent {
                screens::results::Sent::Answered(reply) => {
                    self.score_outbox.remove(&key);
                    reply
                }
                screens::results::Sent::Unanswered(error) => {
                    if !again {
                        self.toast(format!(
                            "online: score not sent yet ({error}), it goes again once the server is back"
                        ));
                    }
                    continue;
                }
            };
            let text = match r {
                Ok(online::Reply::Submitted {
                    relax,
                    map_rank,
                    pp,
                    rank,
                    medals,
                }) => {
                    self.medals_earned(medals);
                    let mine = if relax {
                        &mut self.me_relax
                    } else {
                        &mut self.me
                    };
                    let before = mine.map(|(b, _)| b);
                    // + 0.0: servers before the fix sent a new player's pp as -0.0 ("-0 pp").
                    let pp = pp + 0.0;
                    *mine = Some((pp, rank));
                    // The server settles the play's pp off this answer: ask again shortly, and
                    // drop a fetch already on its way, which may hold the total before the play.
                    self.me_fetch.cancel();
                    self.me_due = Some(Instant::now() + ME_AFTER_SUBMIT);
                    if let Some(screen) = self.scene.screen_mut::<ResultsScreen>()
                        && screen.submit_key.as_deref() == Some(&key)
                        && screen.results.opened.is_none()
                        && screen.results.replay.is_some()
                    {
                        screen.results.total = Some(ui::Total {
                            before,
                            after: pp,
                            rank,
                            settling: true,
                        });
                        self.total_follow = Some((key, relax, Instant::now() + TOTAL_FOLLOW));
                    }
                    let board = if relax { " (Relax)" } else { "" };
                    let place = map_rank
                        .map(|r| format!("#{r} on this map{board}"))
                        .unwrap_or_else(|| "sent (not your best here)".into());
                    let total = rank
                        .map(|r| format!("  |  {pp:.0} pp, #{r} overall{board}"))
                        .unwrap_or_default();
                    let earlier = if again { "an earlier score " } else { "" };
                    format!("online: {earlier}{place}{total}")
                }
                Err(e) if e == "bad request" => "online: the server doesn't take scores yet".into(),
                Err(e) if again => format!("online: an earlier score wasn't taken ({e})"),
                Err(e) => format!("online: score not sent ({e})"),
                Ok(_) => continue,
            };
            self.toast(text);
        }
        self.resend_unsent();
        if let Some((map, rx)) = &self.board_fetch
            && let Ok(rows) = rx.try_recv()
        {
            let rows = rows.map_err(|e| {
                if e == "bad request" {
                    "the server doesn't keep scores yet".into()
                } else {
                    e
                }
            });
            self.online_boards.insert(*map, (Instant::now(), rows));
            self.board_fetch = None;
        }
    }

    pub(super) fn resend_unsent(&mut self) {
        if self.score_outbox.is_empty()
            || !self.submit_keys
            || !self.social.connected
            || !self.submits.is_empty()
            || Instant::now() < self.resend_at
        {
            return;
        }
        self.resend_at = Instant::now() + Duration::from_secs(30);
        let due = self
            .score_outbox
            .due(&self.cfg.online_server, &self.cfg.online_user);
        for unsent in due {
            self.submits.push(screens::results::submit_score(
                unsent,
                self.cfg.online_token.clone(),
                None,
                true,
            ));
        }
    }

    pub(super) fn online_board(
        &mut self,
        hash: u64,
        relax: bool,
    ) -> Option<&Result<Vec<online::OnlineScore>, String>> {
        let key = (hash, relax);
        let stale = self
            .online_boards
            .get(&key)
            .is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(60));
        if stale && self.board_fetch.is_none() {
            self.board_fetch = Some((
                key,
                fetch_board(self.cfg.online_server.clone(), hash, relax),
            ));
        }
        self.online_boards.get(&key).map(|(_, rows)| rows)
    }

    pub(super) fn poll_me(&mut self) {
        let account = self.mp_menu.account.clone().unwrap_or_default();
        if account != self.me_for {
            self.me_for = account.clone();
            self.me = None;
            self.me_relax = None;
            self.me_fetch.cancel();
            self.me_due = (!account.is_empty()).then(Instant::now);
        }
        if self.me_fetch.is_idle()
            && !self.me_for.is_empty()
            && self.me_due.is_some_and(|due| Instant::now() >= due)
            && !self.in_song()
        {
            self.me_due = Some(Instant::now() + ME_REFRESH);
            let (server, name) = (self.cfg.online_server.clone(), self.me_for.clone());
            self.me_fetch = Job::spawn(move || {
                online::call(&server, online::Request::Profile { name }).and_then(|r| match r {
                    online::Reply::Profile(p) => Ok(*p),
                    _ => Err(crate::lang::odd_reply()),
                })
            });
        }
        match self.me_fetch.poll() {
            Some(Ok(p)) => {
                self.me = Some((p.pp + 0.0, p.rank));
                self.me_relax = Some((p.relax.pp + 0.0, p.relax.rank));
                self.follow_total();
            }
            Some(Err(_)) => self.follow_total(),
            None => {}
        }
    }

    pub(super) fn follow_total(&mut self) {
        let Some((key, relax, until)) = &self.total_follow else {
            return;
        };
        let mine = if *relax { self.me_relax } else { self.me };
        let Some(total) = self
            .scene
            .screen_mut::<ResultsScreen>()
            .filter(|r| r.submit_key.as_ref() == Some(key))
            .map(|r| &mut r.results)
            .filter(|r| r.opened.is_none())
            .and_then(|r| r.total.as_mut())
        else {
            self.total_follow = None;
            return;
        };
        if let Some((pp, rank)) = mine {
            total.after = pp;
            total.rank = rank;
        }
        let moved = total.before.is_none_or(|b| total.after - b >= 0.05);
        if moved || Instant::now() >= *until {
            total.settling = false;
            self.total_follow = None;
        } else {
            self.me_due = Some(Instant::now() + TOTAL_FOLLOW_STEP);
        }
    }

    pub(super) fn poll_changelog(&mut self) {
        if let Some(view) = &mut self.changelog {
            view.poll();
        }
        // A delayed response must not open an overlay in the middle of a song or replace
        // a changelog the player has already opened manually, and the guide comes first: what's
        // new would cover it while its keys still went to the guide, closing it unseen.
        if !self.in_song()
            && self.guide.page.is_none()
            && self.guide.after.is_none()
            && let Some(view) = changelog::poll_automatic(&mut self.pending_changelog)
            && self.changelog.is_none()
        {
            self.changelog = Some(view);
        }
    }

    pub(super) fn poll_downloads(&mut self) {
        self.poll_shots();
        self.auto_fetch_lobby_map();
        self.poll_me();
        self.poll_pp_backfill();
        self.poll_online_scores();
        if let Some(p) = &mut self.profile {
            p.poll();
        }
        if let Some(view) = &mut self.medals {
            view.poll();
        }
        if let Some((tier, secret)) = self.unlock.tick(
            !self.in_song()
                && !self.startup_blocking()
                && !self
                    .scene
                    .screen_is::<screens::last_man_results::Ceremony>(),
        ) {
            self.sfx(audio::Sfx::medal(tier, secret));
        }
        self.tick_guide();
        self.poll_changelog();
        #[cfg(target_os = "android")]
        if self.imports_checked.elapsed() >= Duration::from_secs(1) {
            self.imports_checked = Instant::now();
            for (archive, name) in android::take_imports() {
                self.import_osz(archive, &name, true);
            }
        }
        match self.lobby_lookup.poll() {
            Some(Ok(set)) => self.finish_lobby_lookup(set),
            Some(Err(e)) => self.toast(format!("download failed: {e}")),
            None => {}
        }
        let mut finished = Vec::new();
        self.downloads.retain(|job| match job.rx.try_recv() {
            Ok(result) => {
                let old = job.old_version.load(Ordering::Relaxed);
                finished.push((job.set.clone(), job.update, old, result));
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => {
                finished.push((
                    job.set.clone(),
                    job.update,
                    false,
                    Err("download stopped".into()),
                ));
                false
            }
        });
        for (set, update, old, result) in finished {
            match result {
                Ok(folder) if update => self.add_updated(&set, &folder, old),
                Ok(folder) => {
                    self.add_downloaded(&set, &folder);
                    if old {
                        // Said after the "downloaded" toast, so it's the one that stays.
                        self.toast(format!(
                            "{} - {}: the mirrors only have an older version for now",
                            set.artist, set.title
                        ));
                    }
                }
                Err(e) if e == download::CANCELLED => {
                    if update {
                        self.set_update_state(&set, ui::SetUpdate::Unknown);
                    }
                    self.toast(format!(
                        "stopped downloading {} - {}",
                        set.artist, set.title
                    ));
                }
                Err(e) => {
                    if update {
                        self.set_update_state(&set, ui::SetUpdate::Unknown);
                    } else if !set.diffs.is_empty() || set.custom.is_some() {
                        let short: String = e.chars().take(60).collect();
                        self.browse.failed_jobs.retain(|(s, _)| !s.same(&set));
                        self.browse.failed_jobs.push((set.clone(), short));
                    }
                    eprintln!("download {} failed: {e}", set.id);
                    self.toast(format!(
                        "download failed: {}",
                        e.chars().take(80).collect::<String>()
                    ));
                }
            }
        }
        self.social.fetching = self
            .downloads
            .iter()
            .filter(|j| j.set.custom.is_none())
            .map(|j| (j.set.id, j.fraction()))
            .collect();
    }

    pub(super) fn poll_set_check(&mut self, now: Instant) {
        if let Some((id, rx)) = &self.set_check {
            let id = *id;
            let state = match rx.try_recv() {
                Ok(Ok((outdated, edited))) => {
                    // Like osu!stable: a difficulty whose file osu! doesn't know (edited from a
                    // ranked one) isn't ranked, whatever its set is.
                    let mut added = false;
                    for p in edited {
                        added |= self.select.edited.insert(p);
                    }
                    if added && (self.select.lists_by_status() || self.select.lens_ui.is_some()) {
                        self.select.refilter(&self.library);
                    }
                    if outdated {
                        ui::SetUpdate::Available
                    } else {
                        ui::SetUpdate::UpToDate
                    }
                }
                Ok(Err(e)) => {
                    eprintln!("checking set {id} for updates: {e}");
                    ui::SetUpdate::Unknown
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => ui::SetUpdate::Unknown,
            };
            self.set_check = None;
            // An update started meanwhile keeps its state.
            self.select
                .updates
                .entry(id)
                .and_modify(|s| {
                    if *s == ui::SetUpdate::Checking {
                        *s = state
                    }
                })
                .or_insert(state);
        }
        if !self.cfg.check_updates || !self.scene.is_select() {
            self.set_check_due = None;
            return;
        }
        let Some(entry) = self.select.selected() else {
            return;
        };
        let Some(id) = self.library[entry].set_id() else {
            return;
        };
        // A custom map keeps the IDs of the osu! set it was made from, but osu! never has its
        // difficulties: asking would call them edited (NOT SUBMITTED instead of CUSTOM) and offer
        // the osu! set as their update. Until the custom folders are known, wait for them.
        let custom_unknown = online::is_official(&self.cfg.online_server)
            && (self.custom_asked.is_none() || self.custom_call.is_busy());
        let custom = self.library[entry]
            .path
            .parent()
            .is_some_and(|d| self.select.custom_folder.contains_key(d));
        if custom || custom_unknown || self.select.updates.contains_key(&id) {
            return;
        }
        match self.set_check_due {
            Some((due, since)) if due == id => {
                if self.set_check.is_some()
                    || now.saturating_duration_since(since) < Duration::from_millis(800)
                {
                    return;
                }
            }
            _ => {
                self.set_check_due = Some((id, now));
                return;
            }
        }
        self.ensure_library_indices();
        let folder = self.library[entry].path.parent().map(|p| p.to_path_buf());
        let maps: Vec<(Option<u32>, String, PathBuf)> = folder
            .as_deref()
            .and_then(|dir| self.library_indices.folder_entries(dir))
            .into_iter()
            .flatten()
            .map(|&i| &self.library[i])
            .filter(|e| e.set_id() == Some(id) && !self.select.gone.contains(&e.path))
            .map(|e| (e.meta.beatmap_id, e.meta.version.clone(), e.path.clone()))
            .collect();
        self.select.updates.insert(id, ui::SetUpdate::Checking);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = download::set_checksums(id).map(|mut online| {
                let here: Vec<(Option<u32>, String, String, &PathBuf)> = maps
                    .iter()
                    .filter_map(|(bid, version, p)| {
                        Some((
                            *bid,
                            version.clone(),
                            download::md5_hex(&std::fs::read(p).ok()?),
                            p,
                        ))
                    })
                    .collect();
                let ids: Vec<(Option<u32>, String, String)> = here
                    .iter()
                    .map(|(bid, version, md5, _)| (*bid, version.clone(), md5.clone()))
                    .collect();
                // The first mirror's description of a set can be the old one: before saying
                // there's a newer version, the newest description the mirrors have decides.
                if download::outdated(&ids, &online)
                    && let Ok(fresh) = download::freshest_checksums(id)
                {
                    online = fresh;
                }
                let edited = here
                    .iter()
                    .filter(|(_, _, md5, _)| !download::is_osus(md5, &online))
                    .map(|(_, _, _, p)| (*p).clone())
                    .collect();
                (download::outdated(&ids, &online), edited)
            });
            let _ = tx.send(result);
        });
        self.set_check = Some((id, rx));
    }

    pub(super) fn update_set(&mut self, entry: usize) {
        let e = &self.library[entry];
        // A custom set keeps the IDs of the osu! set it was made from: its newer version is the
        // website's, never osu!'s.
        if let Some((dir, &id)) = e
            .path
            .parent()
            .and_then(|d| self.select.custom_folder.get_key_value(d))
        {
            let folder = dir.clone();
            self.update_custom(entry, id, folder);
            return;
        }
        let (Some(id), Some(folder)) = (e.set_id(), e.path.parent().map(|p| p.to_path_buf()))
        else {
            self.toast("this map has no osu! set ID to update it by".into());
            return;
        };
        if self.downloads.iter().any(|j| j.set.is_osu_set(Some(id))) {
            return;
        }
        let here: Vec<download::LocalDiff> = self
            .library
            .iter()
            .filter(|m| {
                m.path.parent() == Some(folder.as_path())
                    && m.meta.beatmap_id.is_some()
                    && m.set_id() == Some(id)
                    && !self.select.gone.contains(&m.path)
            })
            .map(|m| download::LocalDiff {
                id: m.meta.beatmap_id,
                version: m.meta.version.clone(),
                path: m.path.clone(),
            })
            .collect();
        let set = download::SetInfo {
            id,
            artist: e.meta.artist.clone(),
            title: e.meta.title.clone(),
            creator: e.meta.creator.clone(),
            status: String::new(),
            diffs: Vec::new(),
            play_count: 0,
            favourite_count: 0,
            rating: 0.0,
            ranked_date: String::new(),
            genre_id: None,
            language_id: None,
            custom: None,
        };
        self.toast(format!("updating {} - {}...", set.artist, set.title));
        self.select.updates.insert(id, ui::SetUpdate::Updating);
        self.downloads
            .push(download::start_update(set, folder, here));
    }

    pub(super) fn update_custom(&mut self, entry: usize, id: u32, folder: PathBuf) {
        let e = &self.library[entry];
        let set = download::SetInfo {
            id,
            artist: e.meta.artist.clone(),
            title: e.meta.title.clone(),
            creator: e.meta.creator.clone(),
            custom: Some(download::CustomSet {
                approved: self.select.custom_approved.contains(&id),
                ..download::CustomSet::default()
            }),
            ..download::SetInfo::default()
        };
        self.start_custom_update(set, folder);
    }

    pub(super) fn start_custom_update(&mut self, set: download::SetInfo, folder: PathBuf) {
        let id = set.id;
        if self.downloads.iter().any(|j| j.set.same(&set)) {
            return;
        }
        self.toast(format!("updating {} - {}...", set.artist, set.title));
        self.select
            .custom_updates
            .insert(id, ui::SetUpdate::Updating);
        // In taiko.rs's own folder the new version takes the old one's place whole; an older copy
        // in osu!'s Songs folder gets the archive's files over its own.
        let job = if folder.starts_with(&self.custom_dir) {
            download::start_custom(set, self.custom_dir.clone(), Some(folder))
        } else {
            download::start_custom_update(set, folder)
        };
        self.downloads.push(job);
    }

    pub(super) fn set_update_state(&mut self, set: &download::SetInfo, state: ui::SetUpdate) {
        let updates = match set.custom {
            Some(_) => &mut self.select.custom_updates,
            None => &mut self.select.updates,
        };
        updates.insert(set.id, state);
    }

    pub(super) fn add_updated(
        &mut self,
        set: &download::SetInfo,
        folder: &std::path::Path,
        old: bool,
    ) {
        self.reread_set(folder);
        if old {
            // Not "updated": song select would say so again on the next launch.
            self.set_update_state(set, ui::SetUpdate::Available);
            self.toast(format!(
                "{} - {}: the mirrors only have an older version for now, try again later",
                set.artist, set.title
            ));
        } else {
            self.set_update_state(set, ui::SetUpdate::UpToDate);
            self.toast(format!("updated {} - {}", set.artist, set.title));
        }
    }

    pub(super) fn previous_version(&mut self, entry: usize) {
        let e = &self.library[entry];
        let Some(folder) = e.path.parent().map(Path::to_path_buf) else {
            return;
        };
        let title = e.meta.title.clone();
        if self
            .downloads
            .iter()
            .any(|j| j.set.custom.is_some() && custom::sidecar_id(&folder) == Some(j.set.id))
        {
            return;
        }
        match custom::store::roll_back(&self.custom_dir, &folder) {
            Ok(()) => {
                self.reread_set(&folder);
                if let Some(id) = custom::sidecar_id(&folder) {
                    self.select.custom_folder.insert(folder.clone(), id);
                    self.select.custom_updates.remove(&id);
                }
                self.custom_asked = None;
                self.select.refilter(&self.library);
                self.toast(tr!(
                    "{title}: back to the previous version",
                    "{title}: 前のバージョンに戻しました",
                    "{title}: возвращена прошлая версия"; [] [title]
                ));
            }
            Err(e) => self.toast(tr!(
                "{title}: couldn't go back ({e})",
                "{title}: 戻せませんでした ({e})",
                "{title}: не удалось вернуть ({e})"; [] [title, e]
            )),
        }
    }

    pub(super) fn reread_set(&mut self, folder: &std::path::Path) {
        let mut fresh: std::collections::HashMap<PathBuf, Entry> =
            library::scan(&[folder.to_path_buf()], &AtomicUsize::new(0), &mut |_| {})
                .into_iter()
                .map(|e| (e.path.clone(), e))
                .collect();
        let mut changed = Vec::new();
        for (i, e) in self.library.iter_mut().enumerate() {
            if e.path.parent() != Some(folder) {
                continue;
            }
            match fresh.remove(&e.path) {
                Some(new) => {
                    *e = new;
                    self.select.gone.remove(&e.path);
                    self.select.edited.remove(&e.path);
                    changed.push((i, e.path.clone(), e.modified, e.size));
                }
                None => {
                    self.select.gone.insert(e.path.clone());
                }
            }
        }
        if !changed.is_empty() {
            self.invalidate_library_indices();
        }
        self.maps_rewritten(changed);
        let mut added: Vec<Entry> = fresh.into_values().collect();
        added.sort_by(|a, b| a.path.cmp(&b.path));
        self.append_maps(added);
    }

    pub(super) fn reveal_maps(&mut self, maps: Vec<PathBuf>) {
        if !(self.scene.is_play() || self.scene.in_match()) && self.mp.is_none() {
            self.select.reveal(&self.library, maps);
        } else {
            self.select.pin(&self.library, maps);
        }
    }

    pub(super) fn add_downloaded(&mut self, set: &download::SetInfo, folder: &std::path::Path) {
        let mut scanned: std::collections::HashMap<PathBuf, Entry> =
            library::scan(&[folder.to_path_buf()], &AtomicUsize::new(0), &mut |_| {})
                .into_iter()
                .map(|e| (e.path.clone(), e))
                .collect();
        // Files unpacked over ones of the same name (a newer version of the set imported over
        // the old) are read anew in place: their old header and hash would stay otherwise, and
        // plays would go to the old version's leaderboard.
        let mut changed = Vec::new();
        for (i, e) in self.library.iter_mut().enumerate() {
            if !e.path.starts_with(folder) {
                continue;
            }
            match scanned.remove(&e.path) {
                Some(new) if (new.size, new.modified) != (e.size, e.modified) => {
                    *e = new;
                    self.select.edited.remove(&e.path);
                    self.select.gone.remove(&e.path);
                    changed.push((i, e.path.clone(), e.modified, e.size));
                }
                Some(_) => {}
                None if !e.path.exists() => {
                    self.select.gone.insert(e.path.clone());
                }
                None => {}
            }
        }
        let rewritten = changed.len();
        if rewritten > 0 {
            self.invalidate_library_indices();
        }
        self.maps_rewritten(changed);
        let mut fresh: Vec<Entry> = scanned.into_values().collect();
        fresh.sort_by(|a, b| a.path.cmp(&b.path));
        let maps = if fresh.is_empty() {
            main_maps(self.library.iter().filter(|e| e.path.starts_with(folder)))
        } else {
            main_maps(fresh.iter())
        };
        let n = fresh.len();
        self.append_maps(fresh);
        match &set.custom {
            Some(custom) => {
                self.select
                    .custom_folder
                    .insert(folder.to_path_buf(), set.id);
                if custom.approved {
                    self.select.custom_approved.insert(set.id);
                }
                self.select.refilter(&self.library);
            }
            // An archive from the website opened from the file manager: its marker says which
            // custom set it is, so it isn't taken for the osu! set it was made from.
            None => match custom::sidecar_id(folder) {
                Some(id) => {
                    self.select.custom_folder.insert(folder.to_path_buf(), id);
                    self.select.custom_updates.remove(&id);
                    self.select.edited.retain(|p| !p.starts_with(folder));
                    self.custom_asked = None;
                    self.select.refilter(&self.library);
                }
                None => {
                    self.library_indices
                        .record_install(&self.library, &self.select.gone, set.id)
                }
            },
        }
        eprintln!(
            "downloaded set {} into {} ({n} maps)",
            set.id,
            folder.display()
        );
        let library = &self.library;
        let mut lobby_note = None;
        if let Some(s) = &mut self.mp
            && let (Some(m), false) = (&s.map, s.have_map)
        {
            s.map_entry = find_map(library, m);
            s.have_map = s.map_entry.is_some();
            s.report_map(Some(m.hash));
            if !s.have_map && m.set_id == Some(set.id) {
                lobby_note = Some(
                    "downloaded, but the host has a different version of this map".to_string(),
                );
            }
        }
        self.reveal_maps(maps);
        let text = lobby_note.unwrap_or_else(|| match set.artist.is_empty() {
            // An imported .osz: only its file name is known.
            true if n == 0 && rewritten > 0 => format!("updated {}", set.title),
            true if n == 0 => format!("{} is already in the list", set.title),
            true => format!("imported {} ({n} maps)", set.title),
            false => format!("downloaded {} - {}", set.artist, set.title),
        });
        self.toast(text);
    }
}
