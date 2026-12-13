use super::*;

impl State {
    /// The room's lobby is up.
    pub(super) fn in_lobby(&self) -> bool {
        self.scene.screen().is_some_and(|s| s.room_lobby())
    }

    pub(super) fn event_chat_open(&self) -> bool {
        self.scene
            .screen_as::<Spectate>()
            .is_some_and(|watch| watch.chat.open)
            || self
                .scene
                .screen_as::<MpWait>()
                .is_some_and(|wait| wait.chat.open)
    }

    pub(super) fn open_multiplayer(&mut self) {
        self.scene = if self.mp.is_some() {
            Lobby::scene()
        } else {
            MpMenu::scene()
        };
    }

    /// A library map's numbers for a lobby (stars, length and BPM -1 while the background work
    /// hasn't reached it).
    pub(super) fn map_stats(&self, entry: usize) -> Option<Box<net::MapStats>> {
        let e = self.library.get(entry)?;
        let info = self
            .select
            .info
            .as_ref()
            .and_then(|i| i.lock().unwrap().get(entry).copied().flatten());
        Some(Box::new(
            net::MapStats {
                stars: info.map_or(-1.0, |i| i.stars),
                length_ms: info.map_or(-1.0, |i| i.length_ms),
                bpm: info.map_or(-1.0, |i| i.bpm),
                od: e.meta.od as f32,
                hp: e.meta.hp as f32,
                creator: e.meta.creator.clone(),
            }
            .finite(),
        ))
    }

    pub(super) fn pick_lobby_map(&mut self, entry: usize) {
        self.picking_lobby_map = false;
        // A TJA chart is played in a lobby (the players without it get it from the host), but
        // isn't a song to guess: mapguessr's songs are osu! maps.
        if self.library[entry].is_tja() && self.mp.as_ref().is_some_and(|s| s.mapguessr) {
            self.toast(
                tr!(
                    "TJA charts can't be guessed in mapguessr",
                    "TJA譜面はマップ当てに使えません",
                    "TJA-чарты нельзя угадывать в mapguessr"
                )
                .into(),
            );
            self.scene = Lobby::scene();
            return;
        }
        if let (Some(s), Some(g)) = (self.mp.as_ref().filter(|s| s.mapguessr), &mut self.guessr) {
            let e = &self.library[entry];
            if g.can_guess(s) {
                s.client.send(net::ClientMsg::Guess {
                    hash: e.hash(),
                    song: mapguessr::entry_song(e),
                });
                g.last_guess = Some(format!("{} - {}", e.meta.artist, e.meta.title));
            }
            self.scene = Lobby::scene();
            return;
        }
        let mut info = map_info(&self.library[entry], self.play_speed().0, self.cfg.mods);
        info.stats = self.map_stats(entry);
        info.seed = lobby_seed(Some(self.cfg.random_seed));
        // Defense stays on (with its rules) from one map to the next, and so does who picks
        // the mods.
        info.defense = self.lobby_defense();
        info.host_mods = self.lobby_host_mods();
        info.freestyle = self.lobby_freestyle() && info.defense.is_none();
        let lobby_mods = self.cfg.mods.lobby(info.defense, info.host_mods);
        info.mods = lobby_mods.list();
        (info.multiverse, info.shapeshift) = mod_settings(lobby_mods);
        if let Some(s) = &self.mp {
            s.client.send(net::ClientMsg::SelectMap(info));
        }
        self.scene = Lobby::scene();
    }

    /// The lobby's Defense rules, when the map picked is a Defense match.
    pub(super) fn lobby_defense(&self) -> Option<net::Defense> {
        self.mp
            .as_ref()
            .and_then(|s| s.map.as_ref())
            .and_then(|m| m.defense)
    }

    /// The lobby host took the mods for everyone (outside Defense, which always has them).
    /// The lobby plays freestyle: it stays on from one map to the next.
    pub(super) fn lobby_freestyle(&self) -> bool {
        self.mp
            .as_ref()
            .and_then(|s| s.map.as_ref())
            .is_some_and(|m| m.freestyle)
    }

    /// Freestyle: the lobby set's difficulties sorted by star rating (known first), matching
    /// what the lobby draws.
    pub(crate) fn lobby_freestyle_choices(&self) -> Vec<(usize, String, f32)> {
        let Some(s) = &self.mp else {
            return Vec::new();
        };
        let freestyle = s.map.as_ref().is_some_and(|m| m.freestyle);
        let Some(host) = s.map_entry.filter(|_| freestyle) else {
            return Vec::new();
        };
        let mut difficulties = library::freestyle_choices(&self.library, host)
            .into_iter()
            .map(|i| {
                let stars = self.map_stats(i).map_or(-1.0, |st| st.stars);
                (i, self.library[i].meta.version.clone(), stars)
            })
            .collect::<Vec<_>>();
        difficulties.sort_by(|a, b| match (a.2 >= 0.0, b.2 >= 0.0) {
            (true, true) => a.2.total_cmp(&b.2),
            (x, y) => y.cmp(&x),
        });
        difficulties
    }

    /// Freestyle: open or close the scrollable difficulty picker popover.
    pub(super) fn toggle_lobby_difficulty_menu(&mut self) {
        let choices = self.lobby_freestyle_choices();
        let Some(s) = &mut self.mp else { return };
        if s.difficulty_menu.is_some() || s.in_match || choices.len() <= 1 {
            s.difficulty_menu = None;
            return;
        }
        let playing = s.playing_entry();
        let cursor = playing
            .and_then(|p| choices.iter().position(|(i, _, _)| *i == p))
            .unwrap_or(0);
        let visible = multiplayer::difficulty_menu_visible_rows(crate::mobile::active());
        s.difficulty_menu = Some(multiplayer::DifficultyMenu::open(
            cursor,
            choices.len(),
            visible,
        ));
    }

    /// Freestyle: scroll the open difficulty picker popover by `delta` rows.
    pub(super) fn scroll_lobby_difficulty_menu(&mut self, delta: i32) {
        let total = self.lobby_freestyle_choices().len();
        let Some(s) = &mut self.mp else { return };
        if let Some(menu) = &mut s.difficulty_menu {
            let visible = multiplayer::difficulty_menu_visible_rows(crate::mobile::active());
            menu.scroll_by(delta, total, visible);
        }
    }

    /// Freestyle: play difficulty `i` of the lobby map's set (the host's own goes back to it).
    pub(crate) fn pick_lobby_difficulty(&mut self, i: usize) {
        let Some(s) = &mut self.mp else { return };
        s.difficulty_menu = None;
        let Some(host) = s
            .map_entry
            .filter(|_| !s.in_match && s.map.as_ref().is_some_and(|m| m.freestyle))
        else {
            return;
        };
        if !library::freestyle_choices(&self.library, host).contains(&i) {
            return;
        }
        let pick = (i != host).then_some(i);
        if s.difficulty != pick {
            s.difficulty = pick;
            let name = pick.map(|i| self.library[i].meta.version.clone());
            s.client.send(net::ClientMsg::Difficulty(name));
        }
    }

    pub(super) fn lobby_host_mods(&self) -> bool {
        self.mp
            .as_ref()
            .and_then(|s| s.map.as_ref())
            .is_some_and(|m| m.host_mods)
    }

    /// In a lobby whose host picks every mod (Defense, or the host took them for everyone).
    pub(super) fn host_picks_lobby_mods(&self) -> bool {
        self.in_lobby()
            && self
                .mp
                .as_ref()
                .and_then(|s| s.map.as_ref())
                .is_some_and(multiplayer::host_picks_mods)
    }

    /// T or a click on the chat line: the keys go to a message until Enter or Esc.
    pub(super) fn focus_lobby_chat(&mut self) {
        if let Some(s) = self.mp.as_mut().filter(|s| !s.mapguessr) {
            s.focus_chat();
        }
    }

    /// A key while a lobby chat line is being typed.
    pub(super) fn lobby_chat_key(&mut self, code: KeyCode, text: Option<&str>) {
        let Some(s) = self.mp.as_mut() else {
            return;
        };
        let Some(typed) = s.chat_input.as_mut() else {
            return;
        };
        match code {
            KeyCode::Escape => s.chat_input = None,
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let mut line = typed.trim().to_string();
                // A line sent leaves the box open for the next; Enter on an empty one puts it away.
                s.chat_input = (!line.is_empty()).then(String::new);
                s.chat_caret = 0;
                // `/np`: the map on screen, with its osu! link.
                if line.eq_ignore_ascii_case("/np") {
                    match self.now_playing() {
                        Some(np) => line = np,
                        None => {
                            self.toast("no map to share: pick one first".into());
                            return;
                        }
                    }
                }
                if !line.is_empty()
                    && let Some(s) = &self.mp
                {
                    s.client.send(net::ClientMsg::Chat(line));
                }
            }
            KeyCode::Backspace => settings::caret_backspace(typed, &mut s.chat_caret),
            _ if settings::caret_nav(typed, &mut s.chat_caret, code) => {}
            _ => settings::caret_insert(typed, &mut s.chat_caret, text.unwrap_or(""), 200),
        }
    }

    pub(super) fn leave_room(&mut self, why: &str) {
        self.stop_audio();
        self.stop_host_transfer();
        self.auto_fetched = None;
        self.mp = None;
        self.picking_lobby_map = false;
        self.mp_status = why.to_string();
        self.scene = MpMenu::scene();
    }

    /// A key in a mapguessr lobby.
    pub(super) fn guessr_key(&mut self, code: KeyCode) {
        let (Some(s), Some(g)) = (&self.mp, &mut self.guessr) else {
            return;
        };
        let in_game = s.in_match;
        let digit = mapguessr::digit_of(code);
        if !(digit.is_some() || code == KeyCode::Backspace) {
            g.rounds_typed = false;
        }
        match code {
            // The host types the rounds: 2 then 5 is 25. A digit that would go past the most
            // starts a new number.
            _ if s.is_host() && !in_game && digit.is_some() => {
                let d = digit.unwrap_or(0);
                let longer = g.rounds * 10 + d;
                let typed = if g.rounds_typed && longer <= mapguessr::MAX_ROUNDS {
                    longer
                } else {
                    d
                };
                if typed >= 1 {
                    g.rounds = typed;
                    g.rounds_typed = true;
                }
            }
            KeyCode::Backspace if s.is_host() && !in_game => {
                g.rounds = (g.rounds / 10).max(1);
                g.rounds_typed = true;
            }
            KeyCode::KeyG
            | KeyCode::Tab
            | KeyCode::Space
            | KeyCode::Enter
            | KeyCode::NumpadEnter
                if in_game =>
            {
                if g.can_guess(s) {
                    self.picking_lobby_map = true;
                    self.scene = SongSelect::scene();
                } else if s.me().is_some_and(|p| p.guessed) {
                    self.toast("you've got this one".into());
                }
            }
            KeyCode::BracketLeft | KeyCode::BracketRight if s.is_host() && !in_game => {
                let step = if self.modifiers_shift { 5 } else { 1 };
                // Past either end it comes round again (the button only goes up).
                g.rounds = match code {
                    KeyCode::BracketRight if g.rounds >= mapguessr::MAX_ROUNDS => 1,
                    KeyCode::BracketRight => (g.rounds + step).min(mapguessr::MAX_ROUNDS),
                    _ if g.rounds <= 1 => mapguessr::MAX_ROUNDS,
                    _ => g.rounds.saturating_sub(step).max(1),
                };
            }
            KeyCode::Enter | KeyCode::NumpadEnter if s.is_host() && !in_game => {
                s.client
                    .send(net::ClientMsg::StartGuessr { rounds: g.rounds });
            }
            KeyCode::KeyS if !in_game => {
                let on = !s.me().is_some_and(|p| p.spectator);
                s.client.send(net::ClientMsg::Spectator(on));
                self.toast(
                    if on {
                        "you'll watch the next game"
                    } else {
                        "you'll play the next game"
                    }
                    .into(),
                );
            }
            KeyCode::Tab => self.scene = SongSelect::scene(),
            KeyCode::Escape => {
                let why = if s.owns_room() {
                    "room closed"
                } else {
                    "left the room"
                };
                self.leave_room(why);
            }
            _ => {}
        }
    }

    pub(super) fn mp_menu_key(&mut self, code: KeyCode, text: Option<&str>) {
        use multiplayer::Row;
        let row = self.mp_menu.row();
        let rows = self.mp_menu.rows().len();
        let server = self.cfg.online_server.clone();
        match code {
            KeyCode::ArrowUp => {
                self.mp_menu.cursor = self.mp_menu.cursor.min(rows - 1).saturating_sub(1)
            }
            KeyCode::ArrowDown => self.mp_menu.cursor = (self.mp_menu.cursor + 1).min(rows - 1),
            // The new lobby's steppers step; elsewhere the arrows go between the lobbies
            // (left) and the new lobby (right).
            KeyCode::ArrowLeft | KeyCode::ArrowRight if row == Row::NewMode => self
                .mp_menu
                .step_mode(if code == KeyCode::ArrowLeft { -1 } else { 1 }),
            KeyCode::ArrowLeft | KeyCode::ArrowRight if row == Row::NewSlots => self
                .mp_menu
                .step_slots(if code == KeyCode::ArrowLeft { -1 } else { 1 }),
            KeyCode::ArrowLeft => self.mp_menu.cursor = 0,
            KeyCode::ArrowRight => self.mp_menu.select(Row::NewMode),
            KeyCode::F5 => self.mp_menu.refresh(&server),
            KeyCode::Escape if self.mp_menu.joining.is_some() => {
                self.mp_menu.joining = None;
                self.mp_menu.cursor = 0;
            }
            KeyCode::Escape if self.mp_menu.form != multiplayer::Form::Main => {
                self.mp_menu.open(multiplayer::Form::Main);
                self.mp_status.clear();
            }
            KeyCode::Escape | KeyCode::Tab => self.scene = SongSelect::scene(),
            KeyCode::Backspace => {
                match row {
                    Row::User => {
                        self.mp_menu.user.pop();
                    }
                    Row::Password => {
                        self.mp_menu.password.pop();
                    }
                    Row::Email => {
                        self.mp_menu.email.pop();
                    }
                    Row::Code => {
                        self.mp_menu.code.pop();
                    }
                    Row::NewPassword => {
                        self.mp_menu.new_password.pop();
                    }
                    Row::JoinPassword => {
                        self.mp_menu.join_password.pop();
                    }
                    _ => {}
                }
                self.cfg.save();
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if self.mp_connecting.is_some() {
                    return;
                }
                let token = self.cfg.online_token.clone();
                let account = self.mp_menu.account.clone().unwrap_or_default();
                use multiplayer::{CodeFor, Form};
                let menu = &mut self.mp_menu;
                let code = (!menu.code.trim().is_empty()).then(|| menu.code.trim().to_string());
                let email = menu.email.trim().to_string();
                let busy = menu.account_request.is_some();
                match row {
                    Row::User | Row::Email | Row::Code => {
                        self.mp_menu.cursor = (self.mp_menu.cursor + 1).min(rows - 1)
                    }
                    // Only on the login form does the password send.
                    Row::Password if menu.form != Form::Main => {
                        self.mp_menu.cursor = (self.mp_menu.cursor + 1).min(rows - 1)
                    }
                    // The ways to the other forms.
                    Row::Register if menu.form == Form::Main => {
                        menu.open(Form::Register);
                        self.mp_status.clear();
                    }
                    Row::Forgot if menu.form == Form::Main => {
                        menu.open(Form::Reset);
                        self.mp_status.clear();
                    }
                    Row::ChangePassword if menu.has_email == Some(false) => {
                        menu.open(Form::Link);
                        self.mp_status = tr!("link an email first: the code for a new password goes there", "先にメールを登録してください: 新しいパスワードのコードはそこに届きます", "сначала привяжи почту: код для нового пароля придёт туда").into();
                    }
                    Row::ChangePassword => {
                        menu.open(Form::Reset);
                        self.mp_status.clear();
                    }
                    Row::LinkEmail if menu.form != Form::Link => {
                        menu.open(Form::Link);
                        self.mp_status.clear();
                    }
                    Row::Back => {
                        menu.open(Form::Main);
                        self.mp_status.clear();
                    }
                    Row::LogIn | Row::Register | Row::Password | Row::Forgot | Row::LinkEmail
                        if busy => {}
                    Row::Forgot => {
                        // Logged in, it's this account's password.
                        let who = match &menu.account {
                            Some(a) => a.clone(),
                            None => menu.user.trim().to_string(),
                        };
                        if who.is_empty() {
                            self.mp_status = tr!(
                                "type your name or email first",
                                "先に名前かメールを入力してください",
                                "сначала впиши ник или почту"
                            )
                            .into();
                            self.mp_menu.select(Row::User);
                        } else if menu.code_for == Some(CodeFor::Reset) {
                            if code.is_none() {
                                self.mp_status = tr!(
                                    "type the code from the email first",
                                    "先にメールのコードを入力してください",
                                    "сначала введи код из письма"
                                )
                                .into();
                                self.mp_menu.select(Row::Code);
                            } else if !online::valid_password(&menu.password) {
                                self.mp_status = tr!(
                                    "type a new password of at least 6 characters",
                                    "6文字以上の新しいパスワードを入力してください",
                                    "впиши новый пароль от 6 символов"
                                )
                                .into();
                                self.mp_menu.select(Row::Password);
                            } else {
                                let password = Some(menu.password.clone());
                                self.mp_status = tr!(
                                    "setting the new password...",
                                    "新しいパスワードを設定中...",
                                    "сохраняю новый пароль..."
                                )
                                .into();
                                menu.account_call(
                                    &server,
                                    online::Request::ResetPassword {
                                        who,
                                        code,
                                        password,
                                    },
                                );
                            }
                        } else {
                            menu.asking = Some(CodeFor::Reset);
                            self.mp_status = tr!(
                                "sending a code to the account's email...",
                                "アカウントのメールにコードを送信中...",
                                "отправляю код на почту аккаунта..."
                            )
                            .into();
                            menu.account_call(
                                &server,
                                online::Request::ResetPassword {
                                    who,
                                    code: None,
                                    password: None,
                                },
                            );
                        }
                    }
                    Row::LinkEmail => {
                        if !email.contains('@') {
                            self.mp_status = tr!(
                                "type your email first",
                                "先にメールを入力してください",
                                "сначала впиши почту"
                            )
                            .into();
                            self.mp_menu.select(Row::Email);
                        } else if menu.code_for == Some(CodeFor::Link) && code.is_some() {
                            self.mp_status = tr!(
                                "linking the email...",
                                "メールを登録中...",
                                "привязываю почту..."
                            )
                            .into();
                            menu.account_call(
                                &server,
                                online::Request::LinkEmail { token, email, code },
                            );
                        } else {
                            menu.asking = Some(CodeFor::Link);
                            self.mp_status = tr!("sending a code to {email}...", "{email} にコードを送信中...", "отправляю код на {email}..."; [] [email]);
                            menu.account_call(
                                &server,
                                online::Request::LinkEmail {
                                    token,
                                    email,
                                    code: None,
                                },
                            );
                        }
                    }
                    Row::Register => {
                        let user = menu.user.trim().to_string();
                        if !online::valid_name(&user) {
                            self.mp_status = tr!("names are {}", "名前は {}", "ник: {}"; [online::NAME_RULES] []);
                            self.mp_menu.select(Row::User);
                        } else if !online::valid_password(&menu.password) {
                            self.mp_status = tr!(
                                "pick a password of at least 6 characters",
                                "6文字以上のパスワードを決めてください",
                                "придумай пароль от 6 символов"
                            )
                            .into();
                            self.mp_menu.select(Row::Password);
                        } else if !email.contains('@') {
                            self.mp_status = tr!(
                                "type your email: the code goes there",
                                "メールを入力してください: コードはそこに届きます",
                                "впиши почту: туда придёт код"
                            )
                            .into();
                            self.mp_menu.select(Row::Email);
                        } else if self.cfg.terms_version < terms::VERSION {
                            // Agreeing to the terms sends this on (`terms_answer`).
                            self.terms = Some(terms::View::new(terms::Purpose::Register));
                        } else {
                            let code = code.filter(|_| menu.code_for == Some(CodeFor::Register));
                            self.mp_status = if code.is_some() {
                                tr!("creating {user}...", "{user} を作成中...", "создаю {user}..."; [] [user])
                            } else {
                                tr!("sending a code to {email}...", "{email} にコードを送信中...", "отправляю код на {email}..."; [] [email])
                            };
                            menu.asking = Some(CodeFor::Register);
                            let password = menu.password.clone();
                            menu.account_call(
                                &server,
                                online::Request::Register {
                                    name: user,
                                    password,
                                    email: Some(email),
                                    code,
                                    device: online::install_id(),
                                },
                            );
                        }
                    }
                    Row::LogIn | Row::Password => {
                        let user = menu.user.trim().to_string();
                        if !online::valid_login(&user) {
                            self.mp_status = tr!(
                                "type your name (or the account's email)",
                                "名前(またはアカウントのメール)を入力してください",
                                "впиши ник (или почту аккаунта)"
                            )
                            .into();
                            self.mp_menu.select(Row::User);
                        } else if menu.password.is_empty() {
                            self.mp_status = tr!(
                                "type your password",
                                "パスワードを入力してください",
                                "впиши пароль"
                            )
                            .into();
                            self.mp_menu.select(Row::Password);
                        } else {
                            // Logging in forgets the typed password.
                            let password = std::mem::take(&mut menu.password);
                            self.mp_status = tr!("logging in as {user}...", "{user} でログイン中...", "вхожу как {user}..."; [] [user]);
                            menu.account_call(
                                &server,
                                online::Request::Login {
                                    name: user,
                                    password,
                                    device: online::install_id(),
                                },
                            );
                        }
                    }
                    Row::LogOut => {
                        self.mp_menu
                            .account_call(&server, online::Request::Logout { token });
                        self.sign_out("logged out");
                    }
                    Row::NewMode => menu.step_mode(1),
                    Row::NewSlots => menu.step_slots(1),
                    Row::NewPassword => {
                        self.mp_menu.cursor = (self.mp_menu.cursor + 1).min(rows - 1)
                    }
                    Row::HostOnline if menu.new_last_man && menu.can_host_last_man => {
                        self.mp_status = "opening The Last Man...".into();
                        let request = last_man::create_request(token);
                        self.mp_connecting =
                            Some(multiplayer::start_online(server, request, account, None));
                    }
                    Row::HostOnline => {
                        let mapguessr = menu.new_guessr;
                        let settings = menu.new_settings();
                        self.mp_status = if mapguessr {
                            "opening a mapguessr lobby..."
                        } else {
                            "opening a lobby on the server..."
                        }
                        .into();
                        let request = online::Request::CreateRoom {
                            token,
                            title: String::new(),
                            mapguessr,
                            settings,
                        };
                        self.mp_connecting =
                            Some(multiplayer::start_online(server, request, account, None));
                    }
                    Row::LastMan => match self.featured_last_man() {
                        Some(last_man::Featured::Watching(room)) => {
                            self.join_last_man_with_watch(room, true)
                        }
                        Some(last_man::Featured::Open { room, .. }) => self.join_last_man(room),
                        _ => {}
                    },
                    Row::Lobby(k) => {
                        let Some(room) = menu.rooms.get(k).cloned() else {
                            return;
                        };
                        if room.players >= room.slots {
                            self.mp_status = tr!(
                                "that lobby is full",
                                "そのロビーは満員です",
                                "это лобби заполнено"
                            )
                            .into();
                        } else if room.locked {
                            // Its password first.
                            menu.joining = Some(room);
                            menu.join_password.clear();
                            menu.cursor = 0;
                            self.mp_status.clear();
                        } else {
                            self.mp_status = format!("joining {}...", room.title);
                            let request = online::Request::JoinRoom {
                                token,
                                room: room.id,
                            };
                            self.mp_connecting =
                                Some(multiplayer::start_online(server, request, account, None));
                        }
                    }
                    Row::CancelJoin => {
                        menu.joining = None;
                        menu.cursor = 0;
                    }
                    Row::JoinPassword | Row::JoinLocked => {
                        let Some(room) = menu.joining.clone() else {
                            return;
                        };
                        if menu.join_password.is_empty() {
                            self.mp_status = tr!(
                                "type the lobby's password",
                                "ロビーのパスワードを入力",
                                "введи пароль лобби"
                            )
                            .into();
                            menu.select(Row::JoinPassword);
                            return;
                        }
                        let password = Some(std::mem::take(&mut menu.join_password));
                        menu.joining = None;
                        menu.cursor = 0;
                        self.mp_status = format!("joining {}...", room.title);
                        let request = online::Request::JoinRoom {
                            token,
                            room: room.id,
                        };
                        self.mp_connecting = Some(multiplayer::start_online(
                            server, request, account, password,
                        ));
                    }
                }
                self.cfg.save();
            }
            _ => {
                let Some(text) = text else { return };
                for ch in text.chars().filter(|c| net::drawable_char(*c)) {
                    match row {
                        Row::User if self.mp_menu.user.len() < 254 && ch.is_ascii_graphic() => {
                            self.mp_menu.user.push(ch)
                        }
                        Row::Password if self.mp_menu.password.chars().count() < 128 => {
                            self.mp_menu.password.push(ch)
                        }
                        Row::Email if self.mp_menu.email.len() < 254 && ch.is_ascii_graphic() => {
                            self.mp_menu.email.push(ch)
                        }
                        Row::Code if self.mp_menu.code.len() < 6 && ch.is_ascii_digit() => {
                            self.mp_menu.code.push(ch)
                        }
                        Row::NewPassword
                            if self.mp_menu.new_password.chars().count() < 32 && ch != ' ' =>
                        {
                            self.mp_menu.new_password.push(ch)
                        }
                        Row::JoinPassword
                            if self.mp_menu.join_password.chars().count() < 32 && ch != ' ' =>
                        {
                            self.mp_menu.join_password.push(ch)
                        }
                        _ => {}
                    }
                }
                self.cfg.save();
            }
        }
    }

    /// A lobby map may have been announced before our library was ready, or the library may have
    /// been refreshed/replaced while in the lobby (shifting or removing indices).
    pub(super) fn find_lobby_map(&mut self) {
        let prev_diff = self
            .mp
            .as_ref()
            .and_then(|s| s.difficulty)
            .and_then(|i| self.library.get(i))
            .filter(|e| !self.select.gone.contains(&e.path))
            .map(|e| e.path.clone());
        self.find_lobby_map_with(prev_diff);
    }

    pub(super) fn find_lobby_map_with(&mut self, prev_diff: Option<PathBuf>) {
        if let Some(event) = self.mp.as_mut().and_then(|room| room.last_man.as_mut()) {
            event.find_next_map(&self.library);
        }
        if let Some(s) = &mut self.mp
            && let Some(m) = &s.map
        {
            let had = s.have_map;
            s.map_entry = find_map(&self.library, m);
            s.have_map = s.map_entry.is_some();
            let old_diff = s.difficulty;
            s.difficulty = match (s.map_entry.filter(|_| m.freestyle), prev_diff) {
                (Some(host), Some(path)) => library::freestyle_choices(&self.library, host)
                    .into_iter()
                    .find(|&i| i != host && self.library[i].path == path),
                _ => None,
            };
            if old_diff.is_some() && s.difficulty.is_none() {
                s.client.send(net::ClientMsg::Difficulty(None));
            }
            if !s.have_map {
                s.ready = false;
            }
            if s.have_map != had {
                s.report_map(Some(m.hash));
            }
        }
    }

    /// Why a guest can't switch a mod: the host picks them all.
    pub(super) fn host_picks_mods_text(&self) -> &'static str {
        if self.lobby_defense().is_some() {
            tr!(
                "in Defense the host picks the mods",
                "ディフェンスではホストがMODを選ぶ",
                "в Обороне моды выбирает хост"
            )
        } else {
            tr!(
                "the host picks the mods for everyone",
                "ホストが全員のMODを選んでいる",
                "моды за всех выбирает хост"
            )
        }
    }

    /// Tells the room the mods we picked ourselves, if it doesn't have them.
    pub(super) fn send_my_mods(&self) {
        let Some(s) = &self.mp else { return };
        let mine = multiplayer::own_lobby_mods(self.cfg.mods, s.map.as_ref());
        if s.me().is_some_and(|p| p.mods != mine) {
            s.client.send(net::ClientMsg::Mods(mine));
        }
    }

    /// As the lobby host: tells the room the match's rate, mods and mod settings as they are now.
    pub(super) fn update_lobby_map(&self) {
        let rate = self.play_speed().0;
        if let Some(s) = &self.mp
            && s.is_host()
            && !s.in_match
            && let Some(mut m) = s.map.clone()
        {
            m.rate = rate;
            // Only the speed's: everyone picks their other mods themselves. In Defense, or when
            // the host took them, all of the host's.
            let mods = self.cfg.mods.lobby(m.defense, m.host_mods);
            m.mods = mods.list();
            (m.multiverse, m.shapeshift) = mod_settings(mods);
            m.seed = lobby_seed(Some(self.cfg.random_seed));
            if Some(&m) != s.map.as_ref() {
                s.client.send(net::ClientMsg::SelectMap(m));
            }
        }
    }

    /// Finishes pending connections and applies messages from the room.
    pub(super) fn poll_multiplayer(&mut self, now: Instant) {
        self.poll_online();
        self.poll_social();
        self.stream_play();
        self.watch_tick();
        if let Some(rx) = &self.mp_connecting {
            match rx.try_recv() {
                Ok(Ok(session)) => {
                    self.mp = Some(session);
                    self.mp_connecting = None;
                    if let Some(rejoin) = &mut self.last_man_rejoin {
                        rejoin.joined(now);
                    }
                    self.mp_status.clear();
                    if self.scene.screen_is::<MpMenu>() {
                        self.scene = Lobby::scene();
                    }
                }
                Ok(Err(e)) => {
                    self.mp_status = e;
                    self.mp_connecting = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.mp_connecting = None,
            }
        }
        self.retry_last_man_rejoin(now);
        if self.mp.is_none() {
            self.guessr = None;
        }
        let Some(s) = &mut self.mp else { return };
        for msg in s.client.poll() {
            self.handle_server_msg(msg);
        }
        self.watch_last_man_when_ready();
        if let Some(s) = &mut self.mp {
            if let Some(event) = &mut s.last_man {
                event.anchor_clock(now);
                event.flush_report(&s.client, now);
            }
            let picking = self.picking_lobby_map && s.is_host() && !s.mapguessr && !s.in_match;
            if picking != s.picking_sent {
                s.picking_sent = picking;
                s.client.send(net::ClientMsg::Picking(picking));
            }
        }
        if let (Some(s), Some(g)) = (&self.mp, &mut self.guessr) {
            g.tick(s, Instant::now());
        }
    }

    pub(super) fn prepare_room_map(
        &mut self,
        map: net::MapInfo,
        event: Option<(u8, taiko_proto::last_man::RoundRules)>,
    ) {
        let Some(s) = &mut self.mp else { return };
        s.contrib.clear();
        s.difficulty_menu = None;
        // Not in a position to play (single-player song, calibration): sit this one out.
        if self.scene.is_play()
            || self.scene.screen().is_some_and(|s| s.loads_song())
            || self
                .scene
                .screen()
                .is_some_and(|s| s.calibration().is_some())
        {
            screens::mp_wait::report_loaded(s, event.map(|(round, _)| round), false);
            return;
        }
        match find_map(&self.library, &map) {
            Some(host) => {
                let i = s
                    .difficulty
                    .filter(|d| {
                        map.freestyle && library::freestyle_choices(&self.library, host).contains(d)
                    })
                    .unwrap_or(host);
                self.stop_audio();
                if event.is_none() {
                    self.call_player_back(audio::Sfx::MatchStart);
                }
                self.picking_lobby_map = false;
                self.preview.show_background_for(&self.library[i]);
                // The host's speed mods, and our own others; in Defense, or when the
                // host took them, the host's all.
                // Not the mods taken out of the game, should a host's older game pick one.
                let mods = if multiplayer::host_picks_mods(&map) {
                    Mods::from_list(&map.mods).playable()
                } else {
                    Mods::from_list(&map.mods)
                        .playable()
                        .shared()
                        .plus(self.cfg.mods.free())
                };
                let rx = self.load_with(i, map.rate, mods);
                let mut waiting = MpWait::scene(rx, i, map.from, map.defense.is_some(), event);
                if let (Some(card), Some(old)) = (
                    waiting.screen_mut::<MpWait>(),
                    self.scene.screen_mut::<MpWait>(),
                ) {
                    card.carry_over(old);
                }
                self.scene = waiting;
            }
            None => screens::mp_wait::report_loaded(s, event.map(|(round, _)| round), false),
        }
    }

    pub(super) fn handle_server_msg(&mut self, msg: net::ServerMsg) {
        use net::ServerMsg;
        let rejoin = matches!(msg, ServerMsg::Disconnected(_))
            .then(|| self.mp.as_ref().and_then(last_man::rejoin_room))
            .flatten();
        match msg {
            ServerMsg::Room {
                players,
                map,
                in_match,
                mapguessr,
                common,
                team,
                locked,
                slots,
            } => {
                let library = &self.library;
                let Some(s) = &mut self.mp else { return };
                s.team = team;
                s.locked = locked;
                s.slots = slots;
                let game_over = s.in_match && !in_match;
                s.players = players;
                // The host gave the mods back to everyone: the ones the host had picked become
                // our own, instead of none.
                let freed = s
                    .map
                    .as_ref()
                    .filter(|old| old.host_mods && old.defense.is_none() && !s.is_host())
                    .filter(|_| {
                        map.as_ref()
                            .is_some_and(|m| !m.host_mods && m.defense.is_none())
                    })
                    .map(|old| Mods::from_list(&old.mods).free());
                if let Some(theirs) = freed {
                    self.cfg.mods = self.cfg.mods.shared().plus(theirs);
                    self.cfg.save();
                    self.select.mods_label = self.cfg.mods.label();
                }
                // The room learns our own mods (on joining, and if it has others).
                let mine = multiplayer::own_lobby_mods(self.cfg.mods, map.as_ref());
                if s.last_man.is_none() && !mapguessr && s.me().is_some_and(|p| p.mods != mine) {
                    s.client.send(net::ClientMsg::Mods(mine));
                }
                s.in_match = in_match;
                s.mapguessr = mapguessr;
                s.common = common;
                if mapguessr {
                    let g = self
                        .guessr
                        .get_or_insert_with(|| mapguessr::Guessr::new(library));
                    if game_over {
                        g.game_over();
                        if self.picking_lobby_map && self.scene.is_select() {
                            self.picking_lobby_map = false;
                            self.scene = Lobby::scene();
                        }
                    }
                    return;
                }
                let hash = map.as_ref().map(|m| m.hash);
                let map_changed = hash != s.reported_map;
                if map_changed {
                    s.reported_map = hash;
                    s.map_entry = map.as_ref().and_then(|m| find_map(library, m));
                    s.have_map = s.map_entry.is_some();
                    s.report_map(hash);
                    s.ready = false;
                }
                if map_changed || !map.as_ref().is_some_and(|m| m.freestyle) {
                    s.difficulty = None;
                    s.difficulty_menu = None;
                }
                s.map = map;
                let call = s.lobby_call();
                let call_now = call.is_some() && call != s.called;
                s.called = call;
                // Dropped from the match (e.g. load timeout) while waiting for it to start.
                let dropped = s.me().is_some_and(|p| p.status == net::Status::Lobby);
                if dropped
                    && s.last_man.is_none()
                    && self
                        .scene
                        .screen_mut::<MpWait>()
                        .is_some_and(|w| w.start.is_none())
                {
                    self.clear_pending_play();
                    self.scene = Lobby::scene();
                    self.toast("the match started without you (map didn't load in time)".into());
                }
                // The old map's set is no use any more: the new one is asked for straight away.
                if map_changed {
                    self.stop_host_transfer();
                }
                if call_now {
                    self.call_player_back(audio::Sfx::LobbyCall);
                }
            }
            ServerMsg::Prepare(map) => self.prepare_room_map(map, None),
            ServerMsg::LastManPrepare {
                round,
                map,
                rules,
                next_map,
                twist,
            } => self.last_man_prepare(round, map, rules, next_map, twist),
            ServerMsg::LastManStart { round, at } => self.last_man_start(round, at),
            ServerMsg::LastManCheer { from, target } => self.last_man_received_cheer(from, target),
            ServerMsg::LastManStop { round } => {
                if let Some(event) = self.mp.as_mut().and_then(|room| room.last_man.as_mut())
                    && round >= event.snapshot.round
                {
                    event.stopped_round = Some(round);
                }
                self.last_man_stop(round);
            }
            ServerMsg::LastManState(snapshot) => self.last_man_state(snapshot),
            ServerMsg::LastManHit {
                round,
                from,
                target,
                amount,
                sequence,
            } => {
                self.last_man_hit(round, from, target, amount, sequence);
            }
            ServerMsg::Start { at } => {
                let Some(s) = &self.mp else { return };
                let when = s.client.local_instant(at);
                if let Some(w) = self.scene.screen_mut::<MpWait>() {
                    w.start = Some(when);
                }
            }
            ServerMsg::MapRequested { from } => self.send_map_to(from),
            ServerMsg::Spectate {
                map,
                at,
                mut players,
            } => {
                let Some(s) = &mut self.mp else { return };
                s.contrib.clear();
                // The players' presses only fit the notes of the difficulty they play: in
                // freestyle, those on the host's.
                if map.freestyle {
                    players.retain(|(id, _)| {
                        s.players
                            .iter()
                            .find(|p| p.id == *id)
                            .is_none_or(|p| p.difficulty.is_none())
                    });
                }
                match find_map(&self.library, &map) {
                    Some(i) => {
                        let start = s.client.local_instant(at);
                        let focus = if s.last_man.is_some() {
                            None
                        } else {
                            players.first().map(|player| player.0)
                        };
                        self.stop_audio();
                        self.preview.show_background_for(&self.library[i]);
                        let mods = Mods::from_list(&map.mods);
                        let rx = self.load_with(i, map.rate, mods);
                        self.scene = Spectate::scene(Box::new(SpectateView {
                            rx,
                            loaded: None,
                            start,
                            from: map.from,
                            rate: map.rate,
                            mods,
                            map: map.clone(),
                            players,
                            games: Vec::new(),
                            focus,
                            pending: std::collections::HashMap::new(),
                            skipped: std::collections::HashSet::new(),
                            skip_done: false,
                            skipped_at: None,
                            zones: Vec::new(),
                            zones_at: None,
                            ended: None,
                            finale: None,
                        }));
                    }
                    None => {
                        s.client.send(net::ClientMsg::Spectate(false));
                        self.toast("you need the map to spectate".into());
                    }
                }
            }
            ServerMsg::Skipped { from, at } => {
                let at = at.and_then(|at| Some(self.mp.as_ref()?.client.local_instant(at)));
                if let Some(Spectate { view: v, .. }) = self.scene.screen_mut::<Spectate>() {
                    v.skipped.insert(from);
                    v.skipped_at = v.skipped_at.max(at);
                    v.follow_skip(self.audio.as_ref(), self.play_offset, Instant::now());
                }
            }
            ServerMsg::Inputs { from, inputs, .. } => {
                if let Some(Spectate { view: v, .. }) = self.scene.screen_mut::<Spectate>() {
                    match v.games.iter_mut().find(|(id, _)| *id == from) {
                        Some((_, g)) => {
                            if let Some((list, _)) = g.replay_mut() {
                                list.extend_from_slice(&inputs);
                            }
                        }
                        None => {
                            v.pending
                                .entry(from)
                                .or_default()
                                .extend_from_slice(&inputs);
                        }
                    }
                }
            }
            ServerMsg::Defense { from, act } => {
                if let Some(s) = &mut self.mp {
                    let c = s.contrib.entry(from).or_default();
                    match act {
                        net::DefenseAct::Buy { .. } => c.0 += 1,
                        net::DefenseAct::TagIn { .. } => c.1 += 1,
                    }
                }
                if self
                    .scene
                    .screen()
                    .is_some_and(|s| s.in_match() && s.holds_game())
                {
                    if let Some(game) = self.play.as_deref_mut() {
                        game.defense_act(from, act);
                    }
                } else if let Some(Spectate { view: v, .. }) = self.scene.screen_mut::<Spectate>() {
                    for (_, g) in v.games.iter_mut() {
                        g.defense_act(from, act);
                    }
                }
            }
            ServerMsg::SkipVotes { votes, of } => {
                if let Some(s) = &mut self.mp {
                    s.skip_votes = Some((votes, of));
                }
            }
            ServerMsg::SkipNow => {
                if let Some(s) = &mut self.mp {
                    s.skip_votes = None;
                }
                if self
                    .scene
                    .screen()
                    .is_some_and(|s| s.in_match() && s.holds_game())
                    && let Some(game) = self.play.as_deref_mut()
                    && game.skip(sound(&self.audio), self.play_offset)
                {
                    self.sfx(audio::Sfx::MatchStart);
                }
            }
            ServerMsg::MapFile(part) => self.receive_map_part(part),
            ServerMsg::Results(r) => {
                if let Some(s) = &mut self.mp {
                    s.results = Some(r);
                }
                if let Some(Spectate { view: v, .. }) = self.scene.screen_mut::<Spectate>() {
                    if v.games.is_empty() {
                        self.stop_audio();
                        self.scene = MpResults::scene();
                    } else {
                        // Watch the rest of it: the view is `SPECTATE_DELAY` behind.
                        v.ended.get_or_insert_with(Instant::now);
                    }
                }
            }
            ServerMsg::Rejected(why) | ServerMsg::Disconnected(why) => {
                let in_mp = self
                    .scene
                    .screen()
                    .is_some_and(|s| s.in_room() || s.spectating());
                self.toast(format!("multiplayer: {why}"));
                self.stop_host_transfer();
                self.auto_fetched = None;
                self.mp = None;
                self.picking_lobby_map = false;
                if in_mp {
                    self.stop_audio();
                    self.mp_status = why;
                    self.scene = MpMenu::scene();
                    self.drop_finished_play();
                    self.clear_pending_play();
                }
                if let Some(room) = rejoin {
                    self.rejoin_last_man(room);
                }
            }
            ServerMsg::GuessRound {
                round,
                rounds,
                hash,
                from,
                seconds,
            } => {
                if let Some(g) = &mut self.guessr {
                    g.start_round(round, rounds, hash, from, seconds);
                }
            }
            ServerMsg::GuessWrong { tries } => {
                if let Some(g) = &mut self.guessr {
                    g.tries = tries;
                }
                self.toast(if tries == 0 {
                    "wrong, and that was your last guess".into()
                } else {
                    format!("wrong! {tries} left")
                });
            }
            ServerMsg::GuessReveal { hash, got, last } => {
                if let Some(g) = &mut self.guessr {
                    g.reveal(&self.library, hash, got, last);
                }
                // Picking a guess: back to the lobby to see the answer.
                if self.picking_lobby_map && self.scene.is_select() {
                    self.picking_lobby_map = false;
                    self.scene = Lobby::scene();
                }
            }
            ServerMsg::Chat { from, text } => {
                let text = if self.cfg.chat_filter {
                    net::censor(&text)
                } else {
                    text
                };
                if from == net::GUESSR_NAME {
                    self.toast(text.clone());
                }
                let viewing = self.in_lobby()
                    || self.event_chat_open()
                    || (self.social.open
                        && self.social.row(true) == social::Row::Lobby
                        && self.social.in_conversation(true));
                if let Some(s) = &mut self.mp {
                    // Our own lines come back from the room too: they were never unread.
                    let mine = s.me().is_some_and(|p| p.name.eq_ignore_ascii_case(&from));
                    if !mine && !viewing {
                        s.chat_unread += 1;
                    }
                    s.chat.push((from, text));
                    if s.chat.len() > 200 {
                        s.chat.remove(0);
                    }
                }
            }
            ServerMsg::Welcome { .. } | ServerMsg::Pong { .. } => {}
        }
    }

    /// Lobby: fetch the map we don't have (by its set ID, else by searching for it).
    pub(super) fn download_lobby_map(&mut self) {
        let Some(m) = self.mp.as_ref().and_then(|s| s.map.clone()) else {
            return;
        };
        if self.mp.as_ref().is_some_and(|s| s.have_map) || self.lobby_lookup.is_busy() {
            return;
        }
        self.fetch_map(m);
    }

    /// Downloads the set a map someone else has comes from (mirrors: by set id, else a search).
    pub(super) fn fetch_map(&mut self, m: net::MapInfo) {
        if self.lobby_lookup.is_busy() {
            return;
        }
        // A taiko.rs custom map comes from the website: one made from an osu! set keeps that
        // set's ID, and the osu! set by it never has the map.
        if online::is_official(&self.cfg.online_server) {
            self.lobby_lookup = Job::spawn(move || download::lobby_set(&m, custom::set_of_map));
            self.toast("looking for the map...".into());
            return;
        }
        match m.set_id {
            Some(id) => self.start_download(download::SetInfo {
                id,
                artist: m.artist.clone(),
                title: m.title.clone(),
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
            }),
            None => {
                self.lobby_lookup = Job::spawn(move || {
                    download::search(
                        &format!("{} {}", m.artist, m.title),
                        download::Category::Any,
                        download::SortKey::Relevance,
                        true,
                        download::SearchFilter::default(),
                        0,
                    )
                    .and_then(|(sets, _)| {
                        sets.into_iter()
                            .find(|s| {
                                s.title.eq_ignore_ascii_case(&m.title)
                                    && s.diffs.iter().any(|d| d.version == m.version)
                            })
                            .ok_or_else(|| "not found on the mirrors".to_string())
                    })
                });
                self.toast("looking for the map on the mirrors...".into());
            }
        }
    }

    /// The local folder holding website custom set `id`, if installed (in `custom_folder`, or on
    /// disk in `custom_dir` even before the server lookup finishes).
    pub(super) fn custom_folder_of(&self, id: u32) -> Option<PathBuf> {
        self.library
            .iter()
            .find_map(|e| {
                let dir = e.path.parent()?;
                (self.select.custom_folder.get(dir) == Some(&id)).then(|| dir.to_path_buf())
            })
            .or_else(|| {
                self.select
                    .custom_folder
                    .iter()
                    .find_map(|(dir, &sid)| (sid == id).then(|| dir.clone()))
            })
            .or_else(|| custom::store::folder_of(&self.custom_dir, id))
    }

    /// Starts downloading the set `lobby_lookup` found for a friend's play or a lobby.
    ///
    /// If the player already has that website custom set locally, it is only updated automatically
    /// when it is an unmodified website install inside `custom_dir` (which keeps the previous
    /// version in `CustomVersions`). Copies in osu!'s Songs folder or sets with local edits may be
    /// unsent mapping work and are never overwritten behind the player's back.
    pub(super) fn finish_lobby_lookup(&mut self, set: download::SetInfo) {
        if set.custom.is_some()
            && let Some(folder) = self.custom_folder_of(set.id)
        {
            if folder.starts_with(&self.custom_dir) && !custom::store::has_local_edits(&folder) {
                self.select.custom_folder.insert(folder.clone(), set.id);
                self.start_custom_update(set, folder);
            } else {
                self.toast(format!(
                    "{} - {}: keeping your local copy (update it from song select if you want the website's version)",
                    set.artist, set.title
                ));
            }
            return;
        }
        self.start_download(set);
    }

    /// Where a lobby map's set folder must be for the host to send it: the Songs folders,
    /// taiko.rs's own custom maps folder or an opened .osz's, never the folder a loose map happens
    /// to be in (any player in the lobby can ask for it).
    pub(crate) fn lobby_send_roots(&self) -> Vec<PathBuf> {
        let mut roots = self.song_dirs.clone();
        roots.push(self.songs_dir.clone());
        roots.push(self.custom_dir.clone());
        roots.push(library::extracted_dir());
        roots
    }

    /// Host: packs the lobby map's set folder and sends it to player `to`, on a thread.
    pub(super) fn send_map_to(&mut self, to: u32) {
        let Some(s) = &self.mp else { return };
        let tx = s.client.bulk_sender();
        let entry = s.map_entry.and_then(|i| self.library.get(i));
        let folder = entry.and_then(|e| e.path.parent().map(|p| p.to_path_buf()));
        // A TJA chart: its file, sent with what it names rather than its whole folder.
        let tja = entry
            .filter(|e| e.is_tja())
            .map(|e| crate::tja_maps::file_of(&e.path));
        // The server says whether TJA charts (their music with them) may go through it.
        let tja_allowed = self.tja_lobby_files;
        let roots = self.lobby_send_roots();
        std::thread::spawn(move || {
            // Stops by itself when the host picks another map.
            let send = |part: net::MapPart| tx.send(net::ClientMsg::MapFile { to, part });
            let error = |why: String| net::MapPart {
                name: String::new(),
                total: 0,
                offset: 0,
                data: String::new(),
                error: Some(why),
            };
            let Some(folder) = folder else {
                send(error("the host doesn't have the map either".into()));
                return;
            };
            let packed = if let Some(file) = tja {
                if tja_allowed {
                    download::pack_tja(&file)
                } else {
                    Err(download::TJA_NOT_PASSED.into())
                }
            } else if download::is_set_folder(&folder, &roots) {
                let name = folder
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                download::pack_folder(&folder).map(|bytes| (name, bytes))
            } else {
                Err("the host's map isn't in a set folder of its own".into())
            };
            match packed {
                Ok((name, bytes)) => {
                    let total = bytes.len() as u64;
                    for (k, chunk) in bytes.chunks(download::PART_BYTES).enumerate() {
                        let part = net::MapPart {
                            name: name.clone(),
                            total,
                            offset: (k * download::PART_BYTES) as u64,
                            data: download::base64_encode(chunk),
                            error: None,
                        };
                        if !send(part) {
                            return;
                        }
                    }
                }
                Err(e) => {
                    send(error(e));
                }
            }
        });
    }

    /// Player: a piece of the lobby map from the host.
    pub(super) fn receive_map_part(&mut self, part: net::MapPart) {
        if !self.host_map_asked && self.host_transfer.is_none() {
            return;
        }
        if let Some(e) = part.error {
            // A TJA chart the server won't pass on: no mirror has it either.
            if e == download::TJA_NOT_PASSED {
                self.stop_host_transfer();
                self.toast(
                    tr!(
                        "the server doesn't pass the host's TJA chart on",
                        "サーバーはホストのTJA譜面を中継しません",
                        "сервер не передаёт TJA-чарт хоста"
                    )
                    .into(),
                );
                return;
            }
            // Fall back to the mirrors.
            self.stop_host_transfer();
            self.toast(format!(
                "the host couldn't send it ({e}); trying the mirrors"
            ));
            self.download_lobby_map();
            return;
        }
        if part.offset == 0 {
            let Some(m) = self.mp.as_ref().and_then(|s| s.map.clone()) else {
                return;
            };
            self.host_map_asked = false;
            if part.total > download::MAX_HOST_MAP {
                self.toast("the host's map is too big; trying the mirrors".into());
                self.download_lobby_map();
                return;
            }
            let set = download::SetInfo {
                id: m.set_id.unwrap_or(0),
                artist: m.artist.clone(),
                title: m.title.clone(),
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
            };
            // A transfer that's still going is given up before starting the new one.
            self.stop_host_transfer();
            let (job, feed) = download::receive(
                set,
                part.name.clone(),
                part.total,
                m.hash,
                self.songs_dir.clone(),
                self.custom_dir.clone(),
                self.tja_dir.clone(),
            );
            let done = job.done.clone();
            self.downloads.push(job);
            self.host_transfer = Some((feed, done));
        }
        let Some((feed, _)) = &self.host_transfer else {
            return;
        };
        match download::base64_decode(&part.data) {
            Some(bytes) => {
                let last = part.offset + bytes.len() as u64 >= part.total;
                if feed.send(Some(bytes)).is_err() || last {
                    self.host_transfer = None;
                }
            }
            None => {
                let _ = feed.send(None);
                self.host_transfer = None;
            }
        }
    }

    /// Player: stops taking the lobby map from the host (the lobby moved on to another map, or
    /// another transfer starts); its unfinished download leaves the list without a word.
    pub(super) fn stop_host_transfer(&mut self) {
        if let Some((feed, done)) = self.host_transfer.take() {
            drop(feed);
            self.downloads.retain(|j| !Arc::ptr_eq(&j.done, &done));
        }
        self.host_map_asked = false;
        self.host_asked_at = None;
    }

    /// A lobby map we don't have comes by itself: from the host, who has it whatever it is, and
    /// from the mirrors if that fails.
    pub(super) fn auto_fetch_lobby_map(&mut self) {
        if let Some(s) = self.mp.as_ref()
            && let Some(event) = s.last_man.as_ref()
        {
            if !s.have_map
                && s.me()
                    .is_some_and(|p| !p.spectator || event.watch_when_ready)
                && let Some(map) = &s.map
                && self.auto_fetched != Some(map.hash)
                && self.lobby_download_status().is_none()
            {
                self.auto_fetched = Some(map.hash);
                self.download_lobby_map();
            }
            return;
        }
        let missing = self
            .mp
            .as_ref()
            .filter(|s| !s.is_host() && !s.have_map)
            .and_then(|s| s.map.as_ref())
            .map(|m| m.hash);
        // Nothing's still being waited for once it's here, or we've left.
        self.host_map_asked &= missing.is_some();
        let busy = self.host_transfer.is_some() || self.lobby_download_status().is_some();
        let waiting = self
            .host_asked_at
            .filter(|_| self.host_map_asked)
            .map(|at| at.elapsed());
        match multiplayer::next_fetch(missing, self.auto_fetched, busy, waiting) {
            multiplayer::Fetch::Nothing => {}
            multiplayer::Fetch::Tried(map) => self.auto_fetched = Some(map),
            multiplayer::Fetch::AskHost(map) => {
                self.auto_fetched = Some(map);
                if let Some(s) = &self.mp {
                    s.client.send(net::ClientMsg::RequestMap);
                    self.host_map_asked = true;
                    self.host_asked_at = Some(Instant::now());
                }
            }
            multiplayer::Fetch::Mirrors => {
                self.host_map_asked = false;
                self.toast("the host isn't answering; trying the mirrors".into());
                self.download_lobby_map();
            }
        }
    }

    /// The lobby map's download progress for the lobby screen: what's going on, and how much of
    /// it is done once that's known.
    pub(super) fn lobby_download_status(&self) -> Option<(String, Option<f32>)> {
        if self.lobby_lookup.is_busy() {
            return Some(("looking it up...".into(), None));
        }
        if self.host_map_asked {
            return Some(("asking the host for the map...".into(), None));
        }
        let m = self.mp.as_ref()?.map.as_ref()?;
        let done = map_download(&self.downloads, m)?;
        Some((download_text(done), done))
    }
}
