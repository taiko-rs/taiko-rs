use super::*;

impl State {
    /// The medals screen; `name`: whose, or None for just the list.
    pub(super) fn open_medals(&mut self, name: Option<String>) {
        self.medals = Some(medals::View::open(self.cfg.online_server.clone(), name));
    }

    /// Medals to celebrate; past the few that get the full show, a line says how many more.
    pub(super) fn medals_earned(&mut self, mut new: Vec<online::MedalNote>) {
        if let Some(event) = self.mp.as_mut().and_then(|room| room.last_man.as_mut()) {
            new.retain(|medal| {
                if !medal.id.starts_with("v_last_man_") {
                    return true;
                }
                if !event.medals.iter().any(|earned| earned.id == medal.id) {
                    event.medals.push(medal.clone());
                    event
                        .medals
                        .sort_by_key(|earned| std::cmp::Reverse(earned.tier));
                }
                false
            });
        }
        let more = self.unlock.add(new);
        if more > 0 {
            self.toast(
                tr!("and {more} more medals", "ほか{more}個のメダル", "и ещё медалей: {more}"; [] [more]),
            );
        }
    }

    /// Stars out the swear words already in the chats (the chat filter was just switched on).
    pub(super) fn censor_chats(&mut self) {
        let lines = self
            .social
            .chats
            .values_mut()
            .flatten()
            .chain(self.social.global.iter_mut());
        for line in lines {
            line.text = net::censor(&line.text);
        }
        if let Some(s) = &mut self.mp {
            for (_, text) in &mut s.chat {
                *text = net::censor(text);
            }
        }
    }

    /// `/np`'s line: the map on this screen, how hard and long it is, and its set's osu! link
    /// when it has one (shown as a card by this game, readable as text by older ones).
    pub(super) fn now_playing(&self) -> Option<String> {
        let entry = self.offset_entry()?;
        let e = self.library.get(entry)?;
        let song = format!("{} - {}", e.meta.artist, e.meta.title);
        let mut details = Vec::new();
        if let Some(st) = self.map_stats(entry) {
            if let Some(level) = e.meta.level {
                details.push(format!("level {}", crate::style::level_text(level)));
            } else if st.stars >= 0.0 {
                details.push(format!("{:.2}*", st.stars));
            }
            if st.bpm > 0.0 {
                details.push(format!("{:.0} BPM", st.bpm));
            }
            if st.length_ms > 0.0 {
                let secs = (st.length_ms / 1000.0).round() as u32;
                details.push(format!("{}:{:02}", secs / 60, secs % 60));
            }
        }
        Some(social::now_playing_line(
            &song,
            &e.meta.version,
            &details.join(" "),
            e.set_id(),
        ))
    }

    /// A map set named in the chat, clicked: picked in song select when we have it, else downloaded.
    pub(super) fn open_chat_map(&mut self, set: u32) {
        self.main_menu = None;
        let have = self.library.iter().position(|e| e.set_id() == Some(set));
        match have {
            Some(i) if self.scene.is_select() => {
                let path = self.library[i].path.clone();
                self.select.select_path(&self.library, &path);
                self.social.close();
            }
            Some(i) => {
                let label = self.library[i].label();
                self.toast(format!("you have it: {label}"));
            }
            None => {
                self.start_download(download::SetInfo {
                    id: set,
                    artist: String::new(),
                    title: format!("set {set}"),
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
                // The chat may be closed by the time it's done: say it's coming right away.
                self.toast(download::download_text(None));
            }
        }
    }

    /// Someone else's play is being watched (a friend's, or a match spectated).
    pub(super) fn watching(&self) -> bool {
        self.scene.screen().is_some_and(|s| s.watching())
    }

    /// The friends overlay (and notifications) can show: outside songs, and while watching
    /// someone else play (spectating a match, watching a friend), never over your own play.
    pub(super) fn overlay_allowed(&self) -> bool {
        !self.in_song() || self.watching()
    }

    /// Where the friends tab goes on this screen, if it shows: not over a play, or over anything
    /// that takes up the whole screen (F9 still opens the panel there).
    pub(super) fn social_tab_middle(&self) -> Option<f32> {
        let covered = self.in_song()
            || self.in_editor()
            || self.player.is_some()
            || self.mod_select.is_some()
            || self.random_setup.is_some()
            || self.universe_setup.is_some()
            || self.select.menu.is_some()
            || self.select.clears_open
            || self.in_settings()
            || self.scene.screen().is_some_and(|s| s.covers_social_tab());
        let middle = if self.on_menu() {
            social::TAB_MENU_MIDDLE
        } else {
            social::TAB_MIDDLE
        };
        (!covered).then_some(middle)
    }

    /// The map editor or its start screen: the friends chip replaces the edge tab there, and an
    /// open panel leaves the keys to the editor until one of its fields is clicked.
    pub(super) fn in_editor(&self) -> bool {
        self.scene.screen().is_some_and(|s| s.editor())
    }

    /// Where the friends overlay's chip goes in the editors' top bar (its left edge), on a
    /// screen `width` wide; None outside the editors.
    pub(super) fn editor_chip_x(&self, width: f32) -> Option<f32> {
        match &self.scene {
            Scene::Other(_) if self.scene.screen_is::<MapEditor>() => {
                Some(editor::view::View::menu_end() + 6.0)
            }
            Scene::Other(s) => s.chip_from_right().map(|right| width - right),
        }
    }

    /// The open friends panel has the keyboard.
    pub(super) fn social_keys(&self) -> bool {
        self.social.open && (self.social.typing || !self.in_editor())
    }

    pub(super) fn open_social(&mut self) {
        if !self.social.open {
            self.social.open = true;
            self.social.opened_at = Some(Instant::now());
        }
    }

    /// F9: the friends overlay (not during songs).
    pub(super) fn toggle_social(&mut self) {
        if self.social.open {
            self.social.close();
        } else if self.overlay_allowed() {
            self.open_social();
            self.social.mark_read(self.mp.is_some());
        }
    }

    pub(super) fn social_key(&mut self, code: KeyCode, text: Option<&str>) {
        use social::Row;
        let in_lobby = self.mp.is_some();
        let rows = self.social.rows(in_lobby).len();
        let row = self.social.row(in_lobby);
        let talking = self.social.in_conversation(in_lobby);
        match code {
            KeyCode::Escape if talking => self.social.close_conversation(),
            KeyCode::Escape
                if self.social.tab == social::Tab::Admin && self.social.info.is_some() =>
            {
                self.social.info = None
            }
            KeyCode::Escape => self.social.close(),
            KeyCode::Tab => self.social.cycle_tab(self.modifiers_shift),
            KeyCode::PageUp | KeyCode::PageDown => {
                let notches = if code == KeyCode::PageUp { 5 } else { -5 };
                if !self.social.scroll_admin_log(notches, None) {
                    self.social.wheel(notches, in_lobby);
                }
            }
            KeyCode::ArrowUp if talking => self.social.wheel(1, in_lobby),
            KeyCode::ArrowDown if talking => self.social.wheel(-1, in_lobby),
            KeyCode::ArrowUp => {
                self.social.cursor = self.social.cursor.min(rows - 1).saturating_sub(1)
            }
            KeyCode::ArrowDown => self.social.cursor = (self.social.cursor + 1).min(rows - 1),
            KeyCode::Backspace => {
                self.social.input.pop();
            }
            KeyCode::Delete if self.social.input.is_empty() && !talking => match row {
                Row::Request(_) => self.social_action(social::Action::Decline),
                Row::AdminRoom(_) => self.social_action(social::Action::CloseRoom),
                Row::Friend(k) => {
                    if let (Some(f), Some(c)) = (self.social.friends.get(k), &self.social.conn) {
                        c.send(online::Up::RemoveFriend(f.name.clone()));
                        self.toast(format!("removed {} from your friends", f.name));
                    }
                }
                _ => {}
            },
            KeyCode::KeyW if self.modifiers_ctrl => self.social_action(social::Action::Watch),
            KeyCode::KeyP if self.modifiers_ctrl => self.social_action(social::Action::Profile),
            KeyCode::KeyJ if self.modifiers_ctrl => self.social_action(social::Action::Join),
            KeyCode::KeyK if self.modifiers_ctrl && self.admin => {
                self.social_action(social::Action::Kick)
            }
            KeyCode::KeyM if self.modifiers_ctrl && self.admin => {
                self.social_action(social::Action::Mute)
            }
            KeyCode::KeyL if self.modifiers_ctrl && self.admin => {
                self.social_action(social::Action::Lookup)
            }
            // An admin's /command, from any chat box (or the admin tab's).
            KeyCode::Enter | KeyCode::NumpadEnter
                if self.admin
                    && admin::is_command(&self.social.input)
                    && matches!(
                        row,
                        Row::AdminInput | Row::Friend(_) | Row::Lobby | Row::Global
                    ) =>
            {
                let text = std::mem::take(&mut self.social.input);
                self.admin_command(text.trim());
            }
            KeyCode::Enter | KeyCode::NumpadEnter if row == Row::AdminInput => {
                let text = self.social.input.trim().to_string();
                if text.starts_with('/') {
                    self.admin_command(&text);
                } else if !text.is_empty() {
                    self.toast("admin commands start with / (/help lists them)".into());
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let mut text = self.social.input.trim().to_string();
                if text.eq_ignore_ascii_case("/shot")
                    && matches!(row, Row::Friend(_) | Row::Lobby | Row::Global)
                {
                    self.social.input.clear();
                    self.send_shot(row);
                    return;
                }
                // `/np` in a chat: the map on screen, with its osu! link (a link others can click).
                if text.eq_ignore_ascii_case("/np")
                    && matches!(row, Row::Friend(_) | Row::Lobby | Row::Global)
                {
                    match self.now_playing() {
                        Some(np) => text = np,
                        None => {
                            self.toast("no map to share: pick one first".into());
                            return;
                        }
                    }
                }
                let sends =
                    row == Row::Global || (talking && matches!(row, Row::Friend(_) | Row::Lobby));
                // A mistyped command stays in the box instead of going out as a message.
                if sends && let Some(word) = admin::command_word(&text) {
                    let hint = if self.admin {
                        tr!(
                            "no such command: {word} (/help lists them)",
                            "そのコマンドはありません: {word} (/help で一覧)",
                            "нет такой команды: {word} (список: /help)";
                            [] [word]
                        )
                    } else {
                        tr!(
                            "no such command: {word} (the chat has /np and /shot)",
                            "そのコマンドはありません: {word} (チャットでは /np と /shot が使えます)",
                            "нет такой команды: {word} (в чате есть /np и /shot)";
                            [] [word]
                        )
                    };
                    self.toast(hint);
                    return;
                }
                match row {
                    Row::Friend(_) | Row::Lobby if !talking => self.social.open_conversation(),
                    Row::AddFriend if !text.is_empty() => {
                        if let Some(c) = &self.social.conn {
                            c.send(online::Up::AddFriend(text));
                        }
                        self.social.input.clear();
                    }
                    Row::Request(_) => self.social_action(social::Action::Accept),
                    Row::Friend(k) if !text.is_empty() => {
                        if let (Some(f), Some(c)) = (self.social.friends.get(k), &self.social.conn)
                        {
                            c.send(online::Up::Chat {
                                to: f.name.clone(),
                                text,
                            });
                        }
                        self.social.input.clear();
                    }
                    Row::Lobby if !text.is_empty() => {
                        if let Some(s) = &self.mp {
                            s.client.send(net::ClientMsg::Chat(text));
                        }
                        self.social.input.clear();
                    }
                    Row::Global if !text.is_empty() => {
                        if let Some(c) = self.social.conn.as_ref().filter(|_| self.social.connected)
                        {
                            c.send(online::Up::GlobalChat(text));
                            self.social.input.clear();
                            self.social.chat_scroll = 0;
                        } else {
                            self.toast("not connected to the server".into());
                        }
                    }
                    Row::Player(k) => {
                        let name = self
                            .social
                            .players
                            .as_ref()
                            .and_then(|v| v.get(k))
                            .map(|p| p.name.clone())
                            .unwrap_or_default();
                        match self.social.standing(&name) {
                            social::Standing::Stranger => self.social_action(social::Action::Add),
                            social::Standing::AsksUs => self.social_action(social::Action::Accept),
                            social::Standing::Friend => self.social_action(social::Action::Chat),
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            _ => {
                let Some(text) = text else { return };
                let searching = self.social.tab == social::Tab::Players;
                // Typing on a friend starts talking to them.
                if matches!(row, Row::Friend(_) | Row::Lobby)
                    && !talking
                    && text.chars().any(|c| net::drawable_char(c) && c != ' ')
                {
                    self.social.open_conversation();
                }
                for ch in text.chars().filter(|c| net::drawable_char(*c)) {
                    let len = self.social.input.chars().count();
                    let ok = match row {
                        _ if searching => {
                            len < 16 && (ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
                        }
                        Row::AddFriend => {
                            len < 16 && (ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
                        }
                        _ => len < 200,
                    };
                    if ok {
                        self.social.input.push(ch);
                    }
                }
            }
        }
        self.social.mark_read(in_lobby);
        if self.social.row(in_lobby) == Row::Lobby
            && self.social.in_conversation(in_lobby)
            && let Some(s) = &mut self.mp
        {
            s.chat_unread = 0;
        }
    }

    /// A button on the selected overlay row (or its keyboard shortcut).
    pub(super) fn social_action(&mut self, action: social::Action) {
        use social::{Action, Row};
        let in_lobby = self.mp.is_some();
        match (self.social.row(in_lobby), action) {
            (Row::Request(k), Action::Accept | Action::Decline) => {
                let Some(name) = self.social.requests.get(k).cloned() else {
                    return;
                };
                if let Some(c) = &self.social.conn {
                    c.send(if action == Action::Accept {
                        online::Up::AddFriend(name)
                    } else {
                        online::Up::RemoveFriend(name)
                    });
                }
            }
            (Row::Player(k), Action::Add | Action::Accept | Action::Chat) => {
                let Some(name) = self
                    .social
                    .players
                    .as_ref()
                    .and_then(|v| v.get(k))
                    .map(|p| p.name.clone())
                else {
                    return;
                };
                if action == Action::Chat {
                    self.social.select_friend(&name, in_lobby);
                    self.social.mark_read(in_lobby);
                } else if let Some(c) = self.social.conn.as_ref().filter(|_| self.social.connected)
                {
                    // Accepting is the same request: the server sees they asked first.
                    c.send(online::Up::AddFriend(name));
                } else {
                    self.toast("not connected to the server".into());
                }
            }
            (Row::Friend(k), Action::Profile) => {
                if let Some(f) = self.social.friends.get(k) {
                    self.open_profile(f.name.clone());
                }
            }
            (Row::Player(k), Action::Profile) => {
                if let Some(p) = self.social.players.as_ref().and_then(|v| v.get(k)) {
                    self.open_profile(p.name.clone());
                }
            }
            (Row::AdminPlayer(k), Action::Profile) => {
                if let Some(p) = self.social.overview.as_ref().and_then(|o| o.players.get(k)) {
                    self.open_profile(p.name.clone());
                }
            }
            // Elsewhere: our own.
            (_, Action::Profile) => match self.mp_menu.account.clone() {
                Some(me) => self.open_profile(me),
                None => self.toast("log in (F9) to have a profile".into()),
            },
            (Row::Friend(k), Action::Watch) => {
                if let Some(f) = self.social.friends.get(k).cloned() {
                    self.watch(f.name);
                }
            }
            (Row::Friend(k), Action::Invite) => {
                if let Some(f) = self.social.friends.get(k).cloned() {
                    self.invite_to_mapping(f.name);
                }
            }
            (Row::AdminPlayer(k), action) => {
                let Some(p) = self
                    .social
                    .overview
                    .as_ref()
                    .and_then(|o| o.players.get(k))
                    .cloned()
                else {
                    return;
                };
                let muted = p.muted_until.is_some_and(|t| t > discord::unix_now());
                match action {
                    Action::Watch => self.watch(p.name),
                    Action::Kick => self.moderate(online::AdminOp::Kick { name: p.name }),
                    Action::Mute => self.moderate(online::AdminOp::Mute {
                        name: p.name,
                        minutes: if muted { 0 } else { 30 },
                    }),
                    Action::Lookup => self.admin_op(online::AdminOp::Lookup { name: p.name }),
                    _ => {}
                }
            }
            (Row::AdminRoom(k), action) => {
                let Some(r) = self
                    .social
                    .overview
                    .as_ref()
                    .and_then(|o| o.rooms.get(k))
                    .cloned()
                else {
                    return;
                };
                match action {
                    Action::Join => self.join_room(r.id, r.title),
                    Action::CloseRoom => self.moderate(online::AdminOp::CloseRoom { room: r.id }),
                    _ => {}
                }
            }
            // Admins watch any solo play from the players tab too.
            (Row::Player(k), Action::Watch) if self.admin => {
                if let Some(p) = self.social.players.as_ref().and_then(|v| v.get(k)).cloned() {
                    self.watch(p.name);
                }
            }
            (Row::Friend(k), Action::Join) => {
                let Some(f) = self.social.friends.get(k).cloned() else {
                    return;
                };
                let Some(online::Activity::Lobby {
                    room: Some(room),
                    title,
                }) = f.activity
                else {
                    self.toast(format!("{} isn't in an online lobby", f.name));
                    return;
                };
                self.join_room(room, title);
            }
            _ => {}
        }
    }

    /// Joins online lobby `room` (from a friend's row, or an admin's list).
    /// A lobby known to run The Last Man: the server turns away a plain join there.
    pub(super) fn is_last_man_room(&self, room: u32) -> bool {
        let listed = |rooms: &[online::RoomInfo]| rooms.iter().any(|r| r.id == room && r.last_man);
        listed(&self.mp_menu.rooms)
            || self
                .social
                .overview
                .as_ref()
                .is_some_and(|o| listed(&o.rooms))
            || self.last_man_open.is_some_and(|(open, _)| open == room)
    }

    pub(super) fn join_room(&mut self, room: u32, title: String) {
        if self.has_open_editor() {
            self.toast(
                tr!(
                    "leave the editor first",
                    "先にエディタを閉じてください",
                    "сначала закройте редактор"
                )
                .into(),
            );
            return;
        }
        if self.mp.is_some() || self.mp_connecting.is_some() {
            self.toast("leave your lobby first".into());
            return;
        }
        self.social.close();
        if self.is_last_man_room(room) {
            self.join_last_man(room);
            return;
        }
        self.mp_status = format!("joining {title}...");
        self.scene = MpMenu::scene();
        let request = online::Request::JoinRoom {
            token: self.cfg.online_token.clone(),
            room,
        };
        let account = self.mp_menu.account.clone().unwrap_or_default();
        self.mp_connecting = Some(multiplayer::start_online(
            self.cfg.online_server.clone(),
            request,
            account,
            None,
        ));
    }

    /// Sends an admin action (the server answers with a notice).
    pub(super) fn admin_op(&mut self, op: online::AdminOp) {
        match self.social.conn.as_ref().filter(|_| self.social.connected) {
            Some(c) => {
                c.send(online::Up::Admin(op));
                // What it changed shows in the next overview, soon.
                self.social.overview_asked = None;
            }
            None => self.toast("not connected to the server".into()),
        }
    }

    /// An admin's typed /command.
    pub(super) fn admin_command(&mut self, text: &str) {
        match admin::parse(text) {
            Ok(admin::Command::Op(op)) => self.moderate(op),
            Ok(admin::Command::Watch(name)) => self.watch(name),
            Ok(admin::Command::DeleteBoard(map)) => {
                let map = map.or_else(|| {
                    self.offset_entry()
                        .and_then(|entry| self.library.get(entry))
                        .map(|entry| entry.hash())
                });
                match map {
                    Some(map) => self.moderate(online::AdminOp::DeleteBoard { map }),
                    None => self.toast("select a map, or give its hash: /delboard hash".into()),
                }
            }
            Ok(admin::Command::Help) => {
                self.social.set_tab(social::Tab::Admin);
                self.social.info = Some((
                    "admin commands".into(),
                    social::pack(admin::HELP.split(" /").map(|c| {
                        if c.starts_with('/') {
                            c.to_string()
                        } else {
                            format!("/{c}")
                        }
                    })),
                ));
            }
            Err(e) => self.toast(e),
        }
    }

    /// Sends the last F12's picture to the chat on `row`, on a thread.
    pub(super) fn send_shot(&mut self, row: social::Row) {
        use social::Row;
        let to = match row {
            Row::Friend(k) => match self.social.friends.get(k) {
                Some(f) => ShotTo::Friend(f.name.clone()),
                None => return,
            },
            Row::Lobby => ShotTo::Lobby,
            Row::Global => ShotTo::Global,
            _ => return,
        };
        if !online::is_official(&self.cfg.online_server) || self.cfg.online_token.is_empty() {
            self.toast("log in to send screenshots".into());
            return;
        }
        if self.shot_upload.is_some() {
            self.toast("one's on its way already".into());
            return;
        }
        let Some(shot) = self.last_shot.clone() else {
            self.toast("take one with F12 first".into());
            return;
        };
        let token = self.cfg.online_token.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let sent = shots::shot_jpeg(shot.0, shot.1, shot.2.clone())
                .and_then(|jpeg| shots::upload_shot(&token, jpeg));
            let _ = tx.send(sent);
        });
        self.shot_upload = Some((rx, to));
        self.toast("sending the screenshot...".into());
    }

    /// A screenshot uploaded goes in its chat; one opened goes up on the screen.
    pub(super) fn poll_shots(&mut self) {
        if let Some((rx, _)) = &self.shot_upload {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.shot_upload = None,
                Ok(result) => {
                    let to = self.shot_upload.take().map(|u| u.1);
                    match (result, to) {
                        (Ok(id), Some(to)) => self.post_shot(id, to),
                        (Err(e), _) => self.toast(format!("couldn't send it: {e}")),
                        _ => {}
                    }
                }
            }
        }
        let got = self.shot_view.as_mut().and_then(|v| v.rx.poll_ended());
        match got {
            Some(Some(Ok((w, h, rgba)))) => {
                self.preview
                    .show_image(render::BgImage::from_rgba(w, h, &rgba));
            }
            Some(Some(Err(e))) => {
                self.shot_view = None;
                self.toast(format!("couldn't open it: {e}"));
            }
            // The fetch ended without a picture: nothing to show.
            Some(None) => self.shot_view = None,
            None => {}
        }
    }

    pub(super) fn post_shot(&mut self, id: u128, to: ShotTo) {
        let text = shots::shot_url(id);
        match to {
            ShotTo::Lobby => {
                if let Some(s) = &self.mp {
                    s.client.send(net::ClientMsg::Chat(text));
                }
            }
            ShotTo::Friend(to) => {
                if let Some(c) = &self.social.conn {
                    c.send(online::Up::Chat { to, text });
                }
            }
            ShotTo::Global => {
                if let Some(c) = self.social.conn.as_ref().filter(|_| self.social.connected) {
                    c.send(online::Up::GlobalChat(text));
                    self.social.chat_scroll = 0;
                }
            }
        }
    }

    /// Opens a chat screenshot over everything. Not over a play being watched: its background
    /// is in use.
    pub(super) fn open_shot(&mut self, id: u128) {
        if self.in_song() {
            self.toast("open it once this play is over".into());
            return;
        }
        self.shot_view = Some(ShotView {
            rx: Job::spawn(move || shots::fetch_shot(id)),
        });
    }

    /// Back from a screenshot, the background as it was.
    pub(super) fn close_shot(&mut self) {
        self.shot_view = None;
        self.preview.forget_background();
        if let Some(e) = self.preview_target().and_then(|i| self.library.get(i)) {
            self.preview.show_background_for(e);
        }
    }

    /// The screenshot open, alone on the screen: nothing else of the frame is left.
    pub(super) fn draw_shot_view(&mut self, canvas: &mut Canvas) {
        let Some(view) = &self.shot_view else { return };
        let loading = view.rx.is_busy();
        let w = canvas.width;
        canvas.clear(w);
        self.frame_clip = None;
        self.bg_brightness = 1.0;
        if loading {
            canvas.rect(0.0, 0.0, w, render::VIRTUAL_HEIGHT, rgba(0x000000, 1.0));
            let text = tr!("loading...", "読み込み中...", "загрузка...");
            canvas.text_centered(w / 2.0, 234.0, 9.0, rgba(0xc8c8d8, 1.0), text);
        }
        let hint = tr!(
            "click or any key to close",
            "クリックかキーで閉じる",
            "клик или клавиша: закрыть"
        );
        let hw = Canvas::text_width(7.0, hint) + 12.0;
        canvas.round_rect(
            [w / 2.0 - hw / 2.0, 462.0],
            [hw, 13.0],
            3.0,
            rgba(0x000000, 0.6),
            rgba(0, 0.0),
            0.0,
        );
        canvas.text_centered(w / 2.0, 465.0, 7.0, rgba(0xc8c8d8, 1.0), hint);
    }

    pub(super) fn open_profile(&mut self, name: String) {
        self.profile = Some(profile::View::open(
            self.cfg.online_server.clone(),
            name,
            self.cfg.mods.relax(),
        ));
    }

    /// Starts watching a friend's solo plays.
    pub(super) fn watch(&mut self, name: String) {
        if self.has_open_editor() {
            self.toast(
                tr!(
                    "leave the editor first",
                    "先にエディタを閉じてください",
                    "сначала закройте редактор"
                )
                .into(),
            );
            return;
        }
        if self.mp.is_some() {
            self.toast("leave your lobby first".into());
            return;
        }
        let Some(c) = self.social.conn.as_ref().filter(|_| self.social.connected) else {
            self.toast("not connected to the server".into());
            return;
        };
        c.send(online::Up::Watch(name.clone()));
        self.stop_audio();
        self.social.close();
        self.scene = Watch::scene(Box::new(WatchView::new(name)));
    }

    pub(super) fn stop_watching(&mut self) {
        if let Some(c) = &self.social.conn {
            c.send(online::Up::StopWatching);
        }
        self.stop_audio();
        self.show_select();
    }

    /// What we're doing, for friends.
    pub(super) fn activity(&self) -> online::Activity {
        use online::Activity;
        let lobby_map = || {
            self.mp
                .as_ref()
                .and_then(|s| s.map.as_ref())
                .map(|m| m.label())
                .unwrap_or_default()
        };
        if let Some(activity) = self.scene.screen().and_then(|s| s.friends_activity()) {
            return activity;
        }
        match &self.scene {
            // The editor and its test plays (`editor_back` holds the editor while one runs)
            // count as editing: a test play is the mapper checking their own work, there's
            // nothing to watch, and flipping to "playing" would offer friends a Watch button.
            _ if self.editor_back.is_some() && (self.scene.is_play() || self.loading_song()) => {
                Activity::Editing {
                    map: self
                        .editor_back
                        .as_ref()
                        .map(|v| v.presence_label())
                        .unwrap_or_default(),
                }
            }
            Scene::Other(s)
                if s.song_play().is_some() && self.game().is_some_and(|g| g.replay().is_none()) =>
            {
                Activity::Playing {
                    map: s
                        .song_play()
                        .and_then(|(entry, _)| self.library.get(entry))
                        .map(|e| e.label())
                        .unwrap_or_default(),
                }
            }
            Scene::Other(s) if s.in_match() || s.spectating() => {
                Activity::Match { map: lobby_map() }
            }
            _ => match &self.mp {
                Some(s) => Activity::Lobby {
                    room: s.online_room,
                    title: s
                        .label
                        .strip_prefix("online: ")
                        .unwrap_or(&s.label)
                        .to_string(),
                },
                None => Activity::Menus,
            },
        }
    }

    /// The social connection: (re)connects while logged in, applies what the server says and
    /// keeps our status current.
    pub(super) fn poll_social(&mut self) {
        if self.social.conn.is_none()
            && self.mp_menu.account.is_some()
            && !self.cfg.online_token.is_empty()
        {
            self.social.conn = Some(online::Social::start(
                self.cfg.online_server.clone(),
                self.cfg.online_token.clone(),
            ));
        }
        let Some(conn) = &self.social.conn else {
            return;
        };
        for event in conn.poll() {
            match event {
                online::SocialEvent::Connected(name, features) => {
                    // The social reply lists the server's features too: the account check
                    // started with it may still be on its way, and a game that doesn't declare
                    // `mapping/1` here gets invites as a plain notice it can't join from.
                    if taiko_proto::mapping::supported(&features) {
                        self.mapping_sessions = true;
                    }
                    // Plays it never answered go again now (`resend_unsent`).
                    self.submit_keys = features.iter().any(|f| f == online::SUBMIT_KEY_FEATURE);
                    self.tja_boards = features.iter().any(|f| f == online::TJA_BOARDS_FEATURE);
                    self.journey_supported = features.iter().any(|f| f == online::JOURNEY_FEATURE);
                    self.wanted_charts
                        .set_supported(features.iter().any(|f| f == online::WANTED_CHARTS_FEATURE));
                    self.play_marks = features.iter().any(|f| f == online::PLAY_MARK_FEATURE);
                    self.tja_lobby_files = features
                        .iter()
                        .any(|f| f == online::TJA_LOBBY_FILES_FEATURE);
                    self.resend_at = Instant::now();
                    self.social.connected = true;
                    self.social.me = Some(name);
                    // The server resends the friend list and recent chat.
                    self.social.chats.clear();
                    self.social.global.clear();
                    self.social.players = None;
                    self.social.have_list = false;
                    self.social.sent_activity = None;
                    self.stream = None;
                    let mut declared = self.social_features();
                    // Told before the server moves us (`Down::Moving`), we reconnect quietly.
                    if features.iter().any(|f| f == online::MOVING_FEATURE) {
                        declared.push(online::MOVING_FEATURE.to_string());
                    }
                    if features.iter().any(|f| f == taiko_proto::last_man::FEATURE) {
                        declared.push(taiko_proto::last_man::FEATURE.into());
                    }
                    self.last_man_ghosts = features
                        .iter()
                        .any(|f| f == taiko_proto::last_man::GHOSTS_FEATURE);
                    if self.last_man_ghosts {
                        declared.push(taiko_proto::last_man::GHOSTS_FEATURE.into());
                    }
                    self.last_man_cheers = features
                        .iter()
                        .any(|f| f == taiko_proto::last_man::CHEERS_FEATURE);
                    if self.last_man_cheers {
                        declared.push(taiko_proto::last_man::CHEERS_FEATURE.into());
                    }
                    if !declared.is_empty()
                        && let Some(c) = &self.social.conn
                    {
                        c.send(online::Up::Features(declared));
                    }
                    if let Some(w) = self.scene.screen_as::<Watch>() {
                        let player = w.view.player.clone();
                        if let Some(c) = &self.social.conn {
                            c.send(online::Up::Watch(player));
                        }
                    }
                }
                online::SocialEvent::Disconnected(_) => {
                    if self.social.connected {
                        self.social.notify(
                            "offline",
                            "lost the connection to the server",
                            0xFF4B4B,
                            social::NoteAction::None,
                        );
                    }
                    self.social.connected = false;
                    self.social.players = None;
                    for f in &mut self.social.friends {
                        f.activity = None;
                    }
                }
                online::SocialEvent::SessionExpired => {
                    self.sign_out("your session expired: log in again");
                    return;
                }
                online::SocialEvent::Down(d) => self.social_down(*d),
            }
        }
        if self.social.connected {
            let a = self.activity();
            if self.social.sent_activity.as_ref() != Some(&a) {
                if let Some(c) = &self.social.conn {
                    c.send(online::Up::Status(a.clone()));
                }
                self.social.sent_activity = Some(a);
            }
        }
        self.social.admin = self.admin;
        if !self.admin && self.social.tab == social::Tab::Admin {
            self.social.set_tab(social::Tab::Friends);
        }
        // The admin tab keeps its overview fresh while it's open.
        if self.admin
            && self.social.open
            && self.social.tab == social::Tab::Admin
            && self.social.connected
            && self
                .social
                .overview_asked
                .is_none_or(|t| t.elapsed() > Duration::from_secs(3))
            && let Some(c) = &self.social.conn
        {
            c.send(online::Up::Admin(online::AdminOp::Overview));
            self.social.overview_asked = Some(Instant::now());
        }
        let hold = !self.overlay_allowed();
        self.social.expire_notes(hold);
        if self.social.open
            && self.social.row(self.mp.is_some()) == social::Row::Lobby
            && self.social.in_conversation(self.mp.is_some())
            && let Some(s) = &mut self.mp
        {
            s.chat_unread = 0;
        }
    }

    pub(super) fn social_down(&mut self, d: online::Down) {
        use online::{Activity, Down};
        use social::{NoteAction, key};
        match d {
            Down::Friends {
                friends,
                requests,
                sent,
            } => {
                if self.social.have_list {
                    for f in &friends {
                        let old = self
                            .social
                            .friends
                            .iter()
                            .find(|o| key(&o.name) == key(&f.name));
                        // A new friend isn't "coming online"; only one who was offline is.
                        let was_online = old.is_none_or(|o| o.activity.is_some());
                        let was_playing = old
                            .is_some_and(|o| matches!(o.activity, Some(Activity::Playing { .. })));
                        match &f.activity {
                            Some(Activity::Playing { map })
                                if !was_playing && self.cfg.notify_playing =>
                            {
                                self.social.notify(
                                    format!("{} is playing", f.name),
                                    map.clone(),
                                    0x438EAD,
                                    NoteAction::Watch(f.name.clone()),
                                )
                            }
                            Some(a) if !was_online && self.cfg.notify_online => self.social.notify(
                                format!("{} is online", f.name),
                                a.describe(),
                                0x86E05A,
                                NoteAction::Chat(f.name.clone()),
                            ),
                            _ => {}
                        }
                    }
                    for r in &requests {
                        if !self.social.requests.contains(r) && self.cfg.notify_requests {
                            self.social.notify(
                                "friend request",
                                format!("{r} wants to be friends"),
                                0xFFD34D,
                                NoteAction::Requests,
                            );
                        }
                    }
                }
                self.social.have_list = true;
                self.social
                    .set_friends(friends, requests, sent, self.mp.is_some());
            }
            Down::Chat(mut line) => {
                if self.cfg.chat_filter {
                    line.text = net::censor(&line.text);
                }
                let me = self.social.me.clone().unwrap_or_default();
                let mine = key(&line.from) == key(&me);
                let other = if mine {
                    line.to.clone()
                } else {
                    line.from.clone()
                };
                // Lines from before we connected are history (sent again on connect): no alerts.
                let fresh = line.at + 10 >= discord::unix_now();
                let log = self.social.chats.entry(key(&other)).or_default();
                log.push(line.clone());
                if log.len() > 200 {
                    log.remove(0);
                }
                let viewing = self.social.open
                    && self.social.in_conversation(self.mp.is_some())
                    && matches!(self.social.row(self.mp.is_some()), social::Row::Friend(k) if self.social.friends.get(k).is_some_and(|f| key(&f.name) == key(&other)));
                // A chime for every fresh message from a friend, unless it would land in the middle
                // of a play.
                if !mine
                    && fresh
                    && self.cfg.message_sound
                    && !self.playing()
                    && let Some(a) = &self.audio
                {
                    a.sfx_at(audio::Sfx::Message, 1.0);
                }
                if !mine && fresh && !viewing {
                    self.social.add_unread(&other, self.mp.is_some());
                    if self.cfg.notify_messages {
                        self.social.notify(
                            line.from.clone(),
                            line.text.clone(),
                            0x4fb4ff,
                            NoteAction::Chat(line.from.clone()),
                        );
                    }
                }
            }
            Down::Notice(text) => self
                .social
                .notify("taiko.rs", text, 0x9a9ab0, NoteAction::None),
            Down::GlobalChatDeleted { from, at } => self.social.delete_global(&from, at),
            Down::Groups(list) => self.social.set_groups(list),
            Down::MappingInvite {
                from,
                session,
                title,
                mode,
            } => self.mapping_invited(from, session, title, mode),
            Down::MappingClosed { session } => self.mapping_closed(session),
            Down::LastManOpen { room, title } => {
                let clock = self.event_clock.unwrap_or_else(discord::unix_now);
                self.last_man_open = Some((room, clock));
                self.social.notify(
                    tr!("The Last Man is open"),
                    tr!("{title} · click to join"; title),
                    last_man::OPEN_COLOUR,
                    NoteAction::JoinLastMan(room),
                );
            }
            // The social link acts on it itself: it reconnects without reporting a lost link.
            Down::Moving => {}
            Down::AdminOverview(o) => self.social.set_overview(*o, self.mp.is_some()),
            Down::AdminLookup(l) => {
                let now = discord::unix_now();
                let mut lines = vec![format!(
                    "{}  joined {} ago  {} plays  {}",
                    if l.online { "online" } else { "offline" },
                    admin::span(now.saturating_sub(l.created)),
                    l.plays,
                    if l.has_email {
                        "email linked"
                    } else {
                        "no email"
                    }
                )];
                let mut marks = Vec::new();
                if l.banned {
                    marks.push("BANNED".to_string());
                }
                if l.nominator {
                    marks.push("loved nominator".to_string());
                }
                if let Some(t) = l.muted_until.filter(|&t| t > now) {
                    marks.push(format!("muted for {}", admin::span(t - now)));
                }
                if !marks.is_empty() {
                    lines.push(marks.join("  "));
                }
                lines.push(if l.alts.is_empty() {
                    "no other accounts from the same places".into()
                } else {
                    format!("same places as: {}", l.alts.join(", "))
                });
                self.social.info = Some((l.name.clone(), lines));
            }
            Down::Players { count, players } => {
                self.social
                    .set_players(count as usize, players, self.mp.is_some());
            }
            Down::Medals(new) => self.medals_earned(new),
            Down::GlobalChat(mut line) => {
                if self.cfg.chat_filter {
                    line.text = net::censor(&line.text);
                }
                let mine = self
                    .social
                    .me
                    .as_deref()
                    .is_some_and(|me| key(me) == key(&line.from));
                let fresh = line.at + 10 >= discord::unix_now();
                let viewing = self.social.open && self.social.tab == social::Tab::Chat;
                if !mine && fresh && !viewing {
                    self.social.global_unread += 1;
                    // Only lines that call us by name pop up: the rest just count.
                    if self.cfg.notify_mentions && self.social.mentions_me(&line.text) {
                        self.social.notify(
                            format!("{} in chat", line.from),
                            line.shown(),
                            0x4fb4ff,
                            NoteAction::Global,
                        );
                    }
                }
                // Scrolled back, the view stays on the same lines.
                if self.social.chat_scroll > 0 && viewing {
                    self.social.chat_scroll += self.social.global_rows_added(&line);
                }
                self.social.global.push(line);
                if self.social.global.len() > 200 {
                    self.social.global.remove(0);
                }
            }
            Down::WatchStart {
                player,
                play,
                t,
                paused,
                inputs,
            } => {
                if let Some(v) = self.scene.screen_mut::<Watch>().map(|w| &mut w.view)
                    && key(&v.player) == key(&player)
                {
                    let start = WatchStart {
                        play,
                        t,
                        paused,
                        inputs,
                    };
                    if v.ending.is_some() && v.game.is_some() {
                        // Finish the last play first.
                        v.next = Some(start);
                    } else {
                        v.begin(start);
                        if let Some(a) = &self.audio {
                            a.stop();
                        }
                    }
                }
            }
            Down::WatchFrame { t, paused, inputs } => {
                if let Some(v) = self.scene.screen_mut::<Watch>().map(|w| &mut w.view) {
                    if let Some(n) = &mut v.next {
                        n.t = t;
                        n.paused = paused;
                        n.inputs.extend_from_slice(&inputs);
                    } else if v.ending.is_none() {
                        v.clock = (t, Instant::now(), paused);
                        match v.game.as_mut().and_then(|g| g.replay_mut().as_mut()) {
                            Some((list, _)) => list.extend_from_slice(&inputs),
                            None => v.inputs.extend_from_slice(&inputs),
                        }
                    }
                }
            }
            Down::WatchEnd { player } => {
                if let Some(v) = self.scene.screen_mut::<Watch>().map(|w| &mut w.view)
                    && key(&v.player) == key(&player)
                {
                    if v.game.is_some() && v.ending.is_none() {
                        // Watch the rest of it: we're a couple of seconds behind.
                        v.ending = Some((v.their_time(), Instant::now()));
                    } else if v.game.is_none() {
                        let name = v.player.clone();
                        **v = WatchView::new(name);
                        if let Some(a) = &self.audio {
                            a.stop();
                        }
                    }
                }
            }
            Down::WatchStopped(why) => {
                self.toast(why);
                if self.scene.screen_is::<Watch>() {
                    self.stop_audio();
                    self.show_select();
                }
            }
            Down::Pong => {}
        }
    }

    /// Streams a solo play to friends who watch: its start, then every 100 ms where it is and
    /// the presses since (the first frame sends all of them, for a mid-play reconnect).
    pub(super) fn stream_play(&mut self) {
        let connected = self.social.connected;
        let (Some((entry, _)), Some(game)) = (self.scene.song_play(), self.play.as_deref_mut())
        else {
            if self.stream.take().is_some()
                && connected
                && let Some(c) = &self.social.conn
            {
                c.send(online::Up::PlayEnd);
            }
            return;
        };
        let Some(conn) = self
            .social
            .conn
            .as_ref()
            // OD Override's value doesn't travel: a watcher would judge by their own.
            .filter(|_| {
                connected && game.replay().is_none() && !game.mods().has(mods::Mod::OdOverride)
            })
        else {
            self.stream = None;
            return;
        };
        let id = &*game as *const Play as usize;
        if self.stream.map(|s| s.0) != Some(id) {
            if self.stream.is_some() {
                conn.send(online::Up::PlayEnd);
            }
            game.set_log_inputs(true);
            let Some(e) = self.library.get(entry) else {
                return;
            };
            conn.send(online::Up::PlayStart(online::SoloPlay {
                map: net::MapInfo {
                    seed: (game.seed() != 0).then_some(game.seed()),
                    ..map_info(e, game.rate(), game.mods())
                },
                anti_mash: true,
            }));
            self.stream = Some((id, 0, Instant::now() - Duration::from_secs(1)));
        }
        let Some((_, sent, last)) = self.stream.as_mut() else {
            return;
        };
        if last.elapsed() >= Duration::from_millis(100) {
            *last = Instant::now();
            let inputs = game.inputs().get(*sent..).unwrap_or_default().to_vec();
            *sent = game.inputs().len();
            conn.send(online::Up::PlayFrame {
                t: game.time(),
                paused: game.paused().is_some() || game.resuming().is_some(),
                inputs,
            });
        }
    }

    /// The watch view: finds (or downloads) and loads the map, starts the replay where the
    /// friend is (minus the delay), holds while they pause and catches up when they skip.
    pub(super) fn watch_tick(&mut self) {
        // Out of the scene while it runs (the scene is song select meanwhile), as when it was
        // a variant.
        let Some(watch) = self.scene.take_screen::<Watch>() else {
            return;
        };
        let mut v = watch.view;
        if let (Some(play), None, None) = (v.play.clone(), v.entry, &v.game)
            && v.looked
                .is_none_or(|t| t.elapsed() > Duration::from_secs(1))
        {
            v.looked = Some(Instant::now());
            match find_map(&self.library, &play.map) {
                Some(i) => {
                    v.entry = Some(i);
                    self.preview.show_background_for(&self.library[i]);
                    v.rx = self.load_with(i, play.map.rate, Mods::from_list(&play.map.mods));
                }
                None if !v.fetching => {
                    v.fetching = true;
                    self.fetch_map(play.map.clone());
                }
                None => {}
            }
        }
        if v.rx.is_busy() {
            match v.rx.poll() {
                Some(Ok((map, track))) => {
                    let rate = v.play.as_ref().map(|p| p.map.rate).unwrap_or(1.0);
                    let mods = v
                        .play
                        .as_ref()
                        .map(|p| Mods::from_list(&p.map.mods))
                        .unwrap_or_default();
                    let seed = v.play.as_ref().and_then(|p| p.map.seed).unwrap_or(0);
                    let mut g = Play::new(
                        Game::with_seed(map, track, sound(&self.audio), mods, seed)
                            .with_settings(&crate::game::settings()),
                    );
                    let live_pp = v.entry.and_then(|i| {
                        pp::Live::start(
                            self.library[i].path.clone(),
                            stars::read,
                            g.rate(),
                            mods,
                            1.0,
                            seed,
                            Default::default(),
                        )
                    });
                    g.set_live_pp(live_pp);
                    if let Some(p) = &v.play {
                        use_mod_settings(&mut g, &p.map);
                    }
                    g.set_replay(Some((std::mem::take(&mut v.inputs), 0)));
                    g.view.watched = true;
                    g.view.banner = Some(format!("WATCHING  -  {}", v.player));
                    let target = v.their_time() - WATCH_DELAY_MS * rate;
                    if target > g.time() {
                        g.seek(target, sound(&self.audio), self.play_offset);
                    }
                    v.game = Some(Box::new(g));
                }
                Some(Err(e)) => self.toast(format!("can't load the map: {e}")),
                None => {}
            }
        }
        let rate = v.play.as_ref().map(|p| p.map.rate).unwrap_or(1.0);
        // Once they've stopped, play on to where they stopped.
        let target = match v.ending {
            Some((end, _)) => end,
            None => v.their_time() - WATCH_DELAY_MS * rate,
        };
        let mut over = false;
        if let Some(g) = &mut v.game {
            if let Some((end, heard)) = v.ending {
                // Their last note is on screen; or the view stalled / the map ended.
                over = g.time() >= end - 50.0
                    || heard.elapsed()
                        > Duration::from_millis((WATCH_DELAY_MS * 2.0 + 4000.0) as u64);
                if v.held {
                    g.resume(sound(&self.audio));
                    v.held = false;
                }
            } else if !v.held && g.time() > target + 250.0 {
                g.pause(sound(&self.audio));
                v.held = true;
            } else if v.held && target >= g.time() {
                g.resume(sound(&self.audio));
                v.held = false;
            } else if !v.held && g.time() < target - 4000.0 * rate {
                // Far behind (they skipped the intro, or we stalled): jump to them.
                g.seek(target, sound(&self.audio), self.play_offset);
            }
        }
        if over {
            match v.next.take() {
                Some(next) => v.begin(next),
                None => {
                    let name = v.player.clone();
                    *v = WatchView::new(name);
                }
            }
            if let Some(a) = &self.audio {
                a.stop();
            }
        }
        self.scene = Watch::scene(v);
    }
}
