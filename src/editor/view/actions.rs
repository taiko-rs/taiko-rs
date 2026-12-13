use super::{Btn, Drag, Field, Keys, Mode, View, fmt_time, parse_time, time_stamp};
use crate::audio::Engine;
use crate::editor::timing;

impl View {
    // ---- actions ----

    pub(super) fn delete_line(&mut self, id: u64) {
        match self.ed.delete_timing(id) {
            Ok(()) => {
                if self.sel_line == Some(id) {
                    self.select_line(None);
                }
                self.mark_stale();
            }
            Err(e) => self.status = e,
        }
    }

    /// Saves, and packs the set into a file in the Exports folder (`custom::export`), on a
    /// thread: the game shows the file when it is written.
    pub(super) fn export(&mut self) {
        if self.export_rx.is_some() || !self.save_for_export() {
            return;
        }
        let Some(folder) = self.ed.path.parent().map(|p| p.to_path_buf()) else {
            return;
        };
        let dir = crate::config::own_dir("Exports")
            .unwrap_or_else(|| folder.parent().unwrap_or(&folder).join("Exports"));
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::custom::export(&folder, &dir));
        });
        self.export_rx = Some(rx);
        self.status = tr!("packing the map...").into();
    }

    /// Saves what changed before the set is packed. False when the save failed (the status
    /// says why): packing then would give people the map without the latest edits.
    /// `chart.dirty` stays set after a save (it means changed since the file was read), so it
    /// can't tell whether the save went through.
    pub(super) fn save_for_export(&mut self) -> bool {
        if !self.ed.chart.dirty && !self.ed.modified() {
            return true;
        }
        match self.save_file() {
            Ok(_) => true,
            Err(e) => {
                self.status = tr!("can't save: {e}"; e);
                false
            }
        }
    }

    /// Saves, noting a rename of the file for the game. The status line when it went through.
    pub(super) fn save_file(&mut self) -> Result<String, String> {
        // What is still being typed counts, as a click elsewhere would have taken it.
        self.commit_typing();
        let was = self.ed.path.clone();
        // In a mapping session: the credits, and the session's other difficulties too.
        let others = match &mut self.collab {
            Some(s) => {
                s.sync.collect(&mut self.ed);
                s.save_with_credits(&mut self.ed)?
            }
            None => 0,
        };
        let kept = self.ed.save()?;
        let file = self
            .ed
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if self.ed.path != was {
            self.renamed = Some((was, self.ed.path.clone()));
            return Ok(tr!("saved as {file}"; file));
        }
        let saved = match kept {
            Some(why) => tr!("saved {} ({why})", self.ed.path.display(); why),
            None => tr!("saved {}", self.ed.path.display()),
        };
        Ok(if others > 0 {
            tr!("{saved} and {others} other difficulties of the session"; saved, others)
        } else {
            saved
        })
    }

    pub(super) fn poll_export(&mut self) {
        let Some(rx) = &self.export_rx else { return };
        let got = match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(tr!("the packing stopped unexpectedly").to_string()),
            Ok(got) => got,
        };
        self.export_rx = None;
        self.status = match got {
            Ok(file) => {
                let name = file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.show = Some(file);
                tr!("exported {name}"; name)
            }
            Err(e) => tr!("can't export: {e}"; e),
        };
    }

    pub(super) fn save(&mut self) {
        self.status = match self.save_file() {
            Ok(said) => {
                self.saves += 1;
                said
            }
            Err(e) => tr!("can't save: {e}"; e),
        };
    }

    /// The lines an edit of `f` reaches: the speed, volume and hitsounds of all the selected lines
    /// (a red line has no speed to set), the rest (time, BPM, meter) of the main one.
    pub(super) fn edit_targets(&self, f: Field) -> Vec<u64> {
        match f {
            Field::Sv | Field::Volume | Field::Sample | Field::Index => self.selected_lines(),
            _ => self.sel_line.into_iter().collect(),
        }
    }

    pub(super) fn change(&mut self, f: Field, dir: f64, keys: Keys) {
        if let Field::S(s) = f {
            return self.svt_step(s, dir, keys);
        }
        if let Field::Fx(cf) = f {
            return self.clip_change(cf, dir, keys);
        }
        if let Field::Key(kf) = f {
            return self.key_step(kf, dir, keys);
        }
        if let Field::Meta(k) = f {
            return self.step_setting(k, dir, keys);
        }
        if matches!(f, Field::FxText | Field::Say(_) | Field::GroupName(_)) {
            return;
        }
        // - / + take a tenth off or add one (Shift: halve, double).
        if f == Field::SvTimes {
            let up = if keys.shift { 2.0 } else { 1.1 };
            return self.multiply_sv(if dir > 0.0 { up } else { 1.0 / up });
        }
        let ids = self.edit_targets(f);
        let k = if keys.shift {
            10.0
        } else if keys.alt {
            0.1
        } else {
            1.0
        };
        let r = self.ed.edit_timings(
            &ids,
            |p| match f {
                Field::Bpm => {
                    if let Some(bpm) = p.bpm() {
                        p.beat_length = 60_000.0 / timing::stepped_bpm(bpm, dir * k).max(1.0);
                    }
                }
                Field::Sv => {
                    if !p.is_red() {
                        let _ = p.set_sv((p.sv() + dir * 0.1 * k).max(0.01));
                    }
                }
                Field::Volume => p.volume = (p.volume + (dir * 5.0 * k) as i32).clamp(0, 100),
                Field::Meter => p.meter = (p.meter + (dir * k.max(1.0)) as i32).max(1),
                Field::Time => p.time += dir * k,
                Field::Sample => p.sample_set = (p.sample_set + dir as i32).rem_euclid(4),
                Field::Index => p.sample_index = (p.sample_index + dir as i32).max(0),
                Field::S(_)
                | Field::Fx(_)
                | Field::Key(_)
                | Field::FxText
                | Field::Meta(_)
                | Field::Say(_)
                | Field::Playhead
                | Field::GroupName(_)
                | Field::SvTimes => {}
            },
            false,
        );
        match r {
            Ok(()) => self.mark_stale(),
            Err(e) => self.status = e,
        }
    }

    /// Applies what is being typed into a field (if anything) and stops typing.
    pub(super) fn commit_typing(&mut self) {
        if let Some((f, text)) = self.typing.take()
            && (f.is_text() || !text.trim().is_empty())
        {
            self.apply_typed(f, &text);
        }
        if let Some((i, text)) = self.n_typing.take()
            && let (Some(id), Ok(v)) = (self.n_sel, text.trim().parse::<f64>())
            && self.ed.set_node_param(id, i, v)
        {
            self.mark_stale();
        }
    }

    /// Copies a map time the way osu! writes it for modding (`01:23:456 - `): pasted in a
    /// session's chat it is a link to that moment.
    pub(super) fn copy_time(&mut self, ms: f64) {
        let stamp = time_stamp(ms);
        self.status = if crate::clipboard::set(&stamp) {
            tr!("copied {stamp}"; stamp)
        } else {
            tr!("can't reach the clipboard").into()
        };
    }

    /// Notes were copied or cut (`n` of them): as osu! does, the first one's time goes on the
    /// clipboard too (`01:23:456 - `), to paste where mappers talk.
    pub(super) fn copied_notes(&mut self, n: usize, first: Option<f64>, verb: &str) {
        self.k_copied = None;
        let Some(first) = first.filter(|_| n > 0) else {
            self.status = format!("{verb} 0");
            return;
        };
        let stamp = time_stamp(first);
        self.copied_stamp = crate::clipboard::set(&stamp).then(|| stamp.clone());
        self.status = match self.copied_stamp {
            Some(_) => tr!("{verb} {n} ({stamp}on the clipboard)"; verb, n, stamp),
            None => format!("{verb} {n}"),
        };
    }

    /// The time an osu! time stamp on the clipboard points at (`01:23:456 - `, or with notes
    /// after it, as mappers paste it), unless it is the one put there when notes were copied:
    /// then Ctrl+V pastes the notes.
    pub(super) fn pasted_stamp(&self) -> Option<f64> {
        let text = crate::clipboard::get()?;
        let line = text.lines().next()?.trim();
        if self.copied_stamp.as_deref().map(str::trim) == Some(line) {
            return None;
        }
        // The stamp has to open the line: a time inside other words isn't one to jump to.
        let head: String = line
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == ':')
            .collect();
        crate::editor::collab::session::first_stamp(&head)
    }

    pub(super) fn apply_typed(&mut self, f: Field, text: &str) {
        if let Field::Say(to) = f {
            return self.say(to, text);
        }
        if f == Field::Playhead {
            match parse_time(text) {
                Some(ms) => {
                    self.ed.time = ms;
                    self.follow(true);
                    self.status = tr!("at {}", fmt_time(ms));
                }
                None => {
                    self.status =
                        tr!("not a time: write it like 1:23.456, 01:23:456 or in ms (83456)").into()
                }
            }
            return;
        }
        if f == Field::FxText {
            return self.layer_text_set(text);
        }
        if let Field::GroupName(g) = f {
            return self.group_renamed(g, text);
        }
        if let Field::Meta(k) = f {
            return self.apply_setting(k, text);
        }
        if let Field::Key(kf) = f {
            match text.trim().parse::<f64>() {
                Ok(v) => self.key_typed(kf, v),
                Err(_) => self.status = tr!("not a number").into(),
            }
            return;
        }
        if let Field::Fx(cf) = f {
            match text.trim().parse::<f64>() {
                Ok(v) => self.clip_set(cf, v),
                Err(_) => self.status = tr!("not a number").into(),
            }
            return;
        }
        if let Field::S(s) = f {
            match text.trim().parse::<f64>() {
                Ok(v) => self.svt_set(s, v),
                Err(_) => self.status = tr!("not a number").into(),
            }
            return;
        }
        if f == Field::SvTimes {
            match text.trim().parse::<f64>() {
                Ok(v) if v.is_finite() && v > 0.0 => self.multiply_sv(v),
                Ok(_) => self.status = tr!("the multiplier has to be above 0").into(),
                Err(_) => self.status = tr!("not a number").into(),
            }
            return;
        }
        let Ok(v) = text.trim().parse::<f64>() else {
            self.status = tr!("not a number").into();
            return;
        };
        let ids = self.edit_targets(f);
        let r = self.ed.edit_timings(
            &ids,
            |p| match f {
                Field::Bpm => {
                    if v > 0.0 && p.is_red() {
                        p.beat_length = 60_000.0 / v;
                    }
                }
                Field::Sv => {
                    let _ = p.set_sv(v);
                }
                Field::Volume => p.volume = v as i32,
                Field::Meter => p.meter = v as i32,
                Field::Time => p.time = v.round(),
                Field::Sample => p.sample_set = (v as i32).clamp(0, 3),
                Field::Index => p.sample_index = (v as i32).max(0),
                Field::S(_)
                | Field::Fx(_)
                | Field::Key(_)
                | Field::FxText
                | Field::Meta(_)
                | Field::Say(_)
                | Field::Playhead
                | Field::GroupName(_)
                | Field::SvTimes => {}
            },
            false,
        );
        match r {
            Ok(()) => self.mark_stale(),
            Err(e) => self.status = e,
        }
    }

    pub fn press(&mut self, b: Btn, keys: Keys, audio: Option<&Engine>) {
        self.land_seek();
        if !matches!(b, Btn::Menu(_)) {
            self.menu = None;
        }
        match b {
            Btn::C(cmd) => self.run(cmd, audio),
            Btn::U(act) => self.press_upload(act),
            Btn::Man(act) => self.press_manual(act, audio),
            Btn::Snap(act) => self.press_snap(act),
            Btn::Menu(i) => self.menu = if self.menu == Some(i) { None } else { Some(i) },
            Btn::Collab(act) => self.press_collab(act),
            Btn::TourNext => {
                let at = self.tour.unwrap_or(0);
                self.tour_goto(at + 1);
            }
            Btn::TourBack => {
                if let Some(at) = self.tour {
                    self.tour_goto(at.saturating_sub(1));
                }
            }
            Btn::TourSkip => self.tour_end(),
            Btn::Line(id) => self.pick_row(id, keys, audio),
            Btn::TwBar => {
                self.drag = Drag::TwScroll;
                self.tw_drag(self.mouse.1);
            }
            Btn::TwFilter(f) => {
                self.tw_filter = f;
                self.tw_scroll = 0;
            }
            Btn::Rs(a) => self.press_resnap(a),
            Btn::Clock => {
                self.commit_typing();
                self.typing = Some((Field::Playhead, fmt_time(self.ed.time)));
                self.typing_fresh = true;
            }
            Btn::CopyTime => self.copy_time(self.ed.time),
            Btn::Resnap => {
                let n = self.ed.resnap_selected();
                self.status = tr!("resnapped {n}"; n);
                self.mark_stale();
            }
            Btn::AddRed => {
                let at = self.ed.time;
                let bpm = timing::active_red(&self.ed.chart.timing, at)
                    .and_then(|p| p.bpm())
                    .unwrap_or(120.0);
                match self.ed.add_red(at, bpm) {
                    Ok(id) => {
                        self.select_line(Some(id));
                        self.mark_stale();
                    }
                    Err(e) => self.status = e,
                }
            }
            Btn::AddGreen => {
                let at = self.ed.time;
                let sv = timing::sv_at(&self.ed.chart.timing, at);
                match self.ed.add_green(at, sv) {
                    Ok(id) => {
                        self.select_line(Some(id));
                        self.mark_stale();
                    }
                    Err(e) => self.status = e,
                }
            }
            Btn::Kiai | Btn::Omit => {
                let ids = self.selected_lines();
                let on = self
                    .sel_line
                    .and_then(|id| self.ed.chart.timing_point(id))
                    .map(|p| {
                        if b == Btn::Kiai {
                            !p.kiai()
                        } else {
                            !p.omits_barline()
                        }
                    });
                if let Some(on) = on {
                    let r = self.ed.edit_timings(
                        &ids,
                        |p| {
                            if b == Btn::Kiai {
                                p.set_kiai(on);
                            } else if p.is_red() {
                                p.set_omit_barline(on);
                            }
                        },
                        false,
                    );
                    if r.is_ok() {
                        self.mark_stale();
                    }
                }
            }
            Btn::Dec(f) => self.change(f, -1.0, keys),
            Btn::Inc(f) => self.change(f, 1.0, keys),
            Btn::Edit(Field::Meta(k)) => self.type_setting(k),
            Btn::Edit(Field::GroupName(g)) => self.rename_group(g),
            Btn::Edit(f) => {
                if self.sel_line.is_some()
                    || matches!(f, Field::S(_) | Field::Key(_))
                    || (matches!(f, Field::Fx(_) | Field::FxText) && self.fx_sel.is_some())
                {
                    let now = match f {
                        Field::FxText => self.layer_text().unwrap_or_default(),
                        _ => String::new(),
                    };
                    self.typing_fresh = f == Field::FxText && !now.is_empty();
                    self.typing = Some((f, now));
                }
            }
            Btn::GPage(p) => {
                self.set_mode(if p < 2 { Mode::Gimmicks } else { Mode::Effects });
                self.g_page = p;
            }
            Btn::GTool(t) => self.g_tool = t,
            Btn::GStep(p, dir) => self.step_param(p, dir as f64, keys.shift),
            Btn::GFlag(f) => self.toggle_flag(f),
            Btn::GApply(t) => self.gimmick_apply(t, false),
            Btn::GPreview => self.gimmick_preview(),
            Btn::GKeep => self.settle_preview(),
            Btn::GCancel => self.gimmick_cancel(),
            Btn::K(a) => self.press_key_action(a),
            Btn::Fx(a) => self.press_fx(a),
            Btn::M(a) => self.press_motion(a),
            Btn::N(a) => self.press_node_action(a, keys.shift),
            Btn::T(a) => self.press_line_action(a),
            Btn::S(a) => self.press_svt(a),
            Btn::GBase => {
                self.ed.reset_base();
                self.status = tr!("base timing is now the current chart").into();
            }
        }
    }
}
