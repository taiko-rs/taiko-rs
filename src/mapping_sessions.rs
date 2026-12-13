use crate::*;
use editor::collab::connect::{Connecting, HostSet, Ready};
use editor::view::collab::{LeftSession, Relink};
use taiko_proto::mapping::{self, HostCmd, Link, LinkEvent, Mode};

pub(crate) struct MappingJoin {
    link: Link,
    connecting: Connecting,
    server: String,
    token: String,
    pub(crate) rejoin: Option<LeftSession>,
}

impl State {
    pub(crate) fn mapping_ok(&self) -> bool {
        self.mapping_sessions && !self.cfg.online_token.is_empty()
    }

    pub(crate) fn mapping_invited(
        &mut self,
        from: String,
        session: u64,
        title: String,
        mode: Mode,
    ) {
        let what = match mode {
            Mode::Guest => tr!("a guest difficulty", "ゲスト難易度", "гостевую сложность"),
            Mode::Review => tr!("a review", "レビュー", "ревью"),
            Mode::Collab => tr!("a collab", "コラボ", "коллаб"),
        };
        let invite = social::MappingInvite {
            from: from.clone(),
            title: title.clone(),
            mode,
            state: social::InviteState::Open,
        };
        self.social.add_invite(session, invite, discord::unix_now());
        let in_lobby = self.mp.is_some();
        let viewing = self.social.open
            && self.social.in_conversation(in_lobby)
            && matches!(self.social.row(in_lobby), social::Row::Friend(k) if self.social.friends.get(k).is_some_and(|f| social::key(&f.name) == social::key(&from)));
        if !viewing {
            self.social.add_unread(&from, in_lobby);
        }
        if self.cfg.message_sound
            && !self.playing()
            && let Some(a) = &self.audio
        {
            a.sfx_at(audio::Sfx::Message, 1.0);
        }
        self.social.notify(
            tr!("{from} invites you to map", "{from} からマッピングの招待", "{from} зовёт маппить"; [] [from]),
            format!("{what}: {title}"),
            0xC89CF2,
            social::NoteAction::Chat(from),
        );
    }

    pub(crate) fn left_editor(&mut self, view: &mut editor::view::View) {
        if let Some(left) = view.take_left_session() {
            self.left_mapping = Some(left);
        }
    }

    pub(crate) fn rejoin_mapping(&mut self) {
        if !self.mapping_ok() || self.mapping_join.is_some() {
            return;
        }
        let Some(left) = self.left_mapping.take() else {
            return;
        };
        let token = self.cfg.online_token.clone();
        let request = online::Request::JoinMapping {
            token,
            session: left.session,
        };
        let connecting = Connecting::rejoin(left.dir.clone(), left.diff);
        self.start_mapping(request, connecting);
        if let Some(j) = &mut self.mapping_join {
            j.rejoin = Some(left);
        }
        self.toast(
            tr!(
                "back to the mapping session...",
                "マッピングセッションに戻っています...",
                "возвращаюсь в совместный маппинг..."
            )
            .into(),
        );
    }

    pub(crate) fn mapping_closed(&mut self, session: u64) {
        if self
            .left_mapping
            .as_ref()
            .is_some_and(|l| l.session == session)
        {
            self.left_mapping = None;
        }
        if let Some(i) = self.social.invites.get_mut(&session)
            && i.state == social::InviteState::Open
        {
            i.state = social::InviteState::Ended;
        }
    }

    pub(crate) fn answer_mapping_invite(&mut self, session: u64, accept: bool) {
        let Some(invite) = self.social.invites.get_mut(&session) else {
            return;
        };
        if invite.state != social::InviteState::Open {
            return;
        }
        if !accept {
            invite.state = social::InviteState::Declined;
            return;
        }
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
        if let Some(invite) = self.social.invites.get_mut(&session) {
            invite.state = social::InviteState::Joined;
        }
        self.social.close();
        self.join_mapping(session);
    }

    fn start_mapping(&mut self, request: online::Request, connecting: Connecting) {
        let server = self.cfg.online_server.clone();
        let token = self.cfg.online_token.clone();
        self.left_mapping = None;
        self.mapping_join = Some(Box::new(MappingJoin {
            link: Link::start(server.clone(), request),
            connecting,
            server,
            token,
            rejoin: None,
        }));
    }

    pub(crate) fn join_mapping(&mut self, session: u64) {
        if !self.mapping_ok() || self.mapping_join.is_some() {
            return;
        }
        if self
            .left_mapping
            .as_ref()
            .is_some_and(|l| l.session == session)
        {
            self.rejoin_mapping();
            return;
        }
        let token = self.cfg.online_token.clone();
        let connecting =
            Connecting::guest(self.custom_dir.clone()).found_in(self.songs_dir.clone());
        self.start_mapping(online::Request::JoinMapping { token, session }, connecting);
        self.toast(
            tr!(
                "joining the mapping session...",
                "マッピングセッションに参加中...",
                "подключаюсь к совместному маппингу..."
            )
            .into(),
        );
    }

    pub(crate) fn open_mapping(&mut self, prefer: &Path, mode: Mode) {
        if !self.mapping_ok() || self.mapping_join.is_some() {
            return;
        }
        let Some(dir) = prefer.parent() else { return };
        let set = match HostSet::read(dir, Some(prefer)) {
            Ok(set) => set,
            Err(e) => {
                self.toast(tr!("can't start a mapping session: {e}", "マッピングセッションを開始できません: {e}", "не получилось начать совместный маппинг: {e}"; [] [e]));
                return;
            }
        };
        let token = self.cfg.online_token.clone();
        let request = online::Request::OpenMapping {
            token,
            set: set.descriptor(),
            mode,
        };
        self.start_mapping(request, Connecting::host(set, Some(prefer)));
        self.toast(
            tr!(
                "starting the mapping session...",
                "マッピングセッションを開始中...",
                "начинаю совместный маппинг..."
            )
            .into(),
        );
    }

    pub(crate) fn poll_mapping(&mut self) {
        let view = self
            .scene
            .screen_as::<MapEditor>()
            .map(|e| &e.view)
            .filter(|_| self.mapping_ok());
        self.social.can_invite = view.is_some_and(|v| v.hosting());
        let back = view.map(|v| v.invite_back()).unwrap_or_default();
        if self.social.invite_back != back {
            self.social.invite_back = back;
        }
        let Some(j) = &mut self.mapping_join else {
            return;
        };
        let mut failed = None;
        let mut refused = false;
        for u in j.connecting.tick(std::time::Instant::now()) {
            j.link.send(u);
        }
        for ev in j.link.poll() {
            refused |= matches!(ev, LinkEvent::Refused(_));
            match j.connecting.take(ev) {
                Ok(ups) => ups.into_iter().for_each(|u| j.link.send(u)),
                Err(why) => {
                    failed = Some(why);
                    break;
                }
            }
        }
        let ready = match failed {
            Some(why) => Some(Err(why)),
            None => j.connecting.ready(),
        };
        match ready {
            None => {
                let pct = (j.connecting.progress() * 100.0).round() as u32;
                let stage = j.connecting.stage();
                self.toast(tr!("mapping session: {stage}... {pct}%", "マッピングセッション: {stage}... {pct}%", "совместный маппинг: {stage}... {pct}%"; [] [stage, pct]));
            }
            Some(Err(why)) => {
                let rejoin = self.mapping_join.take().and_then(|j| j.rejoin);
                if !refused {
                    self.left_mapping = rejoin;
                }
                self.toast(tr!("couldn't get into the mapping session: {why}", "マッピングセッションに入れませんでした: {why}", "не удалось войти в совместный маппинг: {why}"; [] [why]));
            }
            Some(Ok(r)) => {
                let Some(j) = self.mapping_join.take() else {
                    return;
                };
                self.open_mapping_editor(r, *j);
            }
        }
    }

    fn open_mapping_editor(&mut self, r: Ready, j: MappingJoin) {
        let Some(entry) = self.entry_for(&r.path) else {
            self.toast(
                tr!(
                    "can't open the session's map",
                    "セッションのマップを開けません",
                    "не открыть карту сессии"
                )
                .into(),
            );
            return;
        };
        self.open_editor_at(r.path.clone(), entry);
        let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>() else {
            return;
        };
        let relink = Relink {
            server: j.server,
            token: j.token,
            session: r.session,
            epoch: r.epoch,
            retry_at: None,
        };
        if let Err(e) = view.attach_session(r, j.link, relink) {
            self.toast(tr!("couldn't get into the mapping session: {e}", "マッピングセッションに入れませんでした: {e}", "не удалось войти в совместный маппинг: {e}"; [] [e]));
        }
    }

    pub(crate) fn invite_to_mapping(&mut self, name: String) {
        if let Some(MapEditor { view, .. }) = self.scene.screen_mut::<MapEditor>()
            && view.can_invite(&name)
        {
            view.send_host(HostCmd::Invite(name.clone()));
            self.toast(
                tr!("invited {name}", "{name} を招待しました", "{name} приглашён(а)"; [] [name]),
            );
        }
    }

    pub(crate) fn social_features(&self) -> Vec<String> {
        if self.mapping_sessions {
            vec![mapping::FEATURE.to_string()]
        } else {
            Vec::new()
        }
    }
}
