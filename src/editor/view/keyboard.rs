use winit::keyboard::KeyCode;

use super::cmd::{self, Cmd};
use super::{Btn, Field, KeyResult, Keys, Modal, Mode, View, parse_time, setup, text_max};
use crate::audio::Engine;

impl View {
    pub fn wants_text(&self) -> bool {
        self.typing.as_ref().is_some_and(|(f, _)| f.is_text())
    }

    pub fn type_text(&mut self, s: &str) {
        let Some(f) = self
            .typing
            .as_ref()
            .map(|(f, _)| *f)
            .filter(|f| f.is_text())
        else {
            return;
        };
        if let Some(e) = self.text_edit() {
            e.insert(s, text_max(f), |_| true);
        }
        self.store_text_edit();
    }

    pub(super) fn text_edit(&mut self) -> Option<&mut crate::text_input::TextInput> {
        let (f, text) = self.typing.as_ref().filter(|(f, _)| f.is_text())?;
        let (f, text) = (*f, text.clone());
        let fresh = std::mem::take(&mut self.typing_fresh);
        let current = matches!(&self.text_edit, Some((ef, e)) if *ef == f && e.text == text);
        if fresh || !current {
            let mut e = crate::text_input::TextInput::new(text);
            if fresh {
                e.select_all();
            }
            self.text_edit = Some((f, e));
        }
        self.text_edit.as_mut().map(|(_, e)| e)
    }

    pub(super) fn store_text_edit(&mut self) {
        if let (Some((f, text)), Some((ef, e))) = (&mut self.typing, &self.text_edit)
            && f == ef
        {
            text.clone_from(&e.text);
        }
    }

    pub(in crate::editor) fn typed(
        &self,
        f: Field,
    ) -> Option<(&str, usize, std::ops::Range<usize>)> {
        let (_, text) = self.typing.as_ref().filter(|(tf, _)| *tf == f)?;
        if self.typing_fresh {
            return Some((text, text.len(), 0..text.len()));
        }
        Some(match &self.text_edit {
            Some((ef, e)) if *ef == f && e.text == *text => (text, e.caret, e.selection()),
            _ => (text, text.len(), text.len()..text.len()),
        })
    }

    pub(in crate::editor) fn typed_line(&self, f: Field) -> Option<String> {
        let (text, caret, _) = self.typed(f)?;
        Some(if caret == text.len() {
            format!("{text}_")
        } else {
            format!("{}|{}", &text[..caret], &text[caret..])
        })
    }

    pub(super) fn text_key(&mut self, code: KeyCode, repeat: bool, keys: Keys) -> bool {
        let Some(f) = self
            .typing
            .as_ref()
            .map(|(f, _)| *f)
            .filter(|f| f.is_text())
        else {
            return false;
        };
        let most = text_max(f);
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape | KeyCode::Tab => return false,
            KeyCode::KeyC if keys.ctrl && f == Field::Playhead => return false,
            KeyCode::KeyT if keys.ctrl && matches!(f, Field::Say(_)) => {
                let at = crate::editor::collab::session::stamp(self.ed.time);
                if let Some(e) = self.text_edit() {
                    let sel = e.selection();
                    let kept =
                        e.text[..sel.start].chars().count() + e.text[sel.end..].chars().count();
                    let lead =
                        if e.text[..sel.start].is_empty() || e.text[..sel.start].ends_with(' ') {
                            ""
                        } else {
                            " "
                        };
                    let line = format!("{lead}{at} ");
                    if kept + line.chars().count() <= most {
                        e.insert(&line, most, |_| true);
                    }
                }
            }
            _ => {
                let m = crate::text_input::Modifiers {
                    ctrl: keys.ctrl,
                    shift: keys.shift,
                    alt: keys.alt,
                    super_key: false,
                };
                let rules = crate::text_input::Rules {
                    max: most,
                    secret: false,
                };
                if let Some(e) = self.text_edit() {
                    e.key(code, None, m, repeat, rules, |_| true);
                }
            }
        }
        self.store_text_edit();
        true
    }

    pub fn key(
        &mut self,
        code: KeyCode,
        repeat: bool,
        keys: Keys,
        audio: Option<&Engine>,
    ) -> KeyResult {
        self.land_seek();
        // Commit pending typed input before Ctrl+S so a later Esc cannot discard it.
        if code == KeyCode::KeyS && keys.ctrl && (self.typing.is_some() || self.n_typing.is_some())
        {
            self.commit_typing();
        }
        if let Some((i, text)) = &mut self.n_typing {
            match code {
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    let (i, text) = (*i, std::mem::take(text));
                    self.n_typing = None;
                    if let (Some(id), Ok(v)) = (self.n_sel, text.trim().parse::<f64>())
                        && self.ed.set_node_param(id, i, v)
                    {
                        self.mark_stale();
                    }
                }
                KeyCode::Escape => self.n_typing = None,
                KeyCode::Backspace => {
                    text.pop();
                }
                KeyCode::KeyV if keys.ctrl => text.push_str(&pasted_number()),
                KeyCode::Period | KeyCode::NumpadDecimal => text.push('.'),
                KeyCode::Minus | KeyCode::NumpadSubtract => text.push('-'),
                c => {
                    if let Some(d) = digit(c) {
                        text.push(d);
                    }
                }
            }
            return KeyResult::Handled;
        }
        if self.text_key(code, repeat, keys) {
            return KeyResult::Handled;
        }
        if let Some((f, text)) = &mut self.typing {
            let fresh = std::mem::take(&mut self.typing_fresh);
            match code {
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    let (f, text) = (*f, std::mem::take(text));
                    self.typing = None;
                    self.apply_typed(f, &text);
                }
                KeyCode::Escape => self.typing = None,
                KeyCode::Tab if matches!(f, Field::Meta(_)) => {
                    let (f, text) = (*f, std::mem::take(text));
                    self.typing = None;
                    self.apply_typed(f, &text);
                    if let Field::Meta(k) = f {
                        let next = if k.is_text() {
                            setup::next_text(k, keys.shift, self.names_original())
                        } else {
                            k
                        };
                        self.type_setting(next);
                    }
                }
                KeyCode::KeyC if keys.ctrl && *f == Field::Playhead => {
                    let t = parse_time(text).unwrap_or(self.ed.time);
                    self.copy_time(t);
                    self.typing_fresh = fresh;
                }
                KeyCode::Backspace if keys.ctrl => {
                    let kept = text.trim_end().len();
                    text.truncate(kept);
                    let cut = text.rfind(char::is_whitespace).map_or(0, |i| i + 1);
                    text.truncate(cut);
                }
                KeyCode::Backspace => {
                    text.pop();
                }
                _ if f.is_text() => {}
                KeyCode::KeyV if keys.ctrl => text.push_str(&pasted_number()),
                KeyCode::Period | KeyCode::NumpadDecimal => text.push('.'),
                KeyCode::Minus | KeyCode::NumpadSubtract => text.push('-'),
                c => {
                    if let Some(d) = digit(c) {
                        text.push(d);
                    }
                }
            }
            return KeyResult::Handled;
        }
        if code == KeyCode::Escape {
            if repeat {
                return KeyResult::Handled;
            }
            if self.tour.is_some() {
                self.tour_end();
                return KeyResult::Handled;
            }
            if self.menu.take().is_some()
                || std::mem::take(&mut self.picking_mode)
                || self.n_pick.take().is_some()
                || self.snap_pop.take().is_some()
                || self.svt.drop.take().is_some()
                || self.fx_drop.take().is_some()
                || self.roll_start.take().is_some()
            {
                return KeyResult::Handled;
            }
            if self.modal.take().is_some() {
                return KeyResult::Handled;
            }
            if !self.fx_live.is_empty() {
                self.fx_live.clear();
                self.status = tr!("live recording dropped").into();
                return KeyResult::Handled;
            }
            if self.clip_mode() && self.fx_armed.take().is_some() {
                self.status = tr!("nothing to place").into();
                return KeyResult::Handled;
            }
            if self.sheet {
                self.sheet = false;
                return KeyResult::Handled;
            }
            if self.tw {
                self.tw = false;
                return KeyResult::Handled;
            }
            if matches!(self.mode, Mode::Compose | Mode::Gimmicks) && !self.ed.selection.is_empty()
            {
                self.ed.select_none();
                self.status = tr!("selection cleared").into();
                return KeyResult::Handled;
            }
        }
        if self.tour.is_some() {
            if !repeat {
                match code {
                    KeyCode::Enter
                    | KeyCode::NumpadEnter
                    | KeyCode::ArrowRight
                    | KeyCode::Space => self.press(Btn::TourNext, keys, audio),
                    KeyCode::ArrowLeft => self.press(Btn::TourBack, keys, audio),
                    _ => {}
                }
            }
            return KeyResult::Handled;
        }
        if self.modal == Some(Modal::Manual) {
            let page = self.manual_page();
            match code {
                KeyCode::ArrowDown => self.manual_scroll(1),
                KeyCode::ArrowUp => self.manual_scroll(-1),
                KeyCode::PageDown | KeyCode::Space => self.manual_scroll(page),
                KeyCode::PageUp => self.manual_scroll(-page),
                KeyCode::Home => self.manual_scroll(i32::MIN / 2),
                KeyCode::End => self.manual_scroll(i32::MAX / 2),
                _ => {}
            }
            return KeyResult::Handled;
        }
        if self.modal == Some(Modal::Resnap)
            && !repeat
            && matches!(code, KeyCode::Enter | KeyCode::NumpadEnter)
        {
            self.apply_resnap();
            return KeyResult::Handled;
        }
        if self.modal == Some(Modal::Background)
            && !repeat
            && matches!(code, KeyCode::Enter | KeyCode::NumpadEnter)
        {
            self.run(Cmd::BackgroundUse, audio);
            return KeyResult::Handled;
        }
        if self.modal == Some(Modal::Setup)
            && let Some(cmd @ (Cmd::Undo | Cmd::Redo | Cmd::Save)) = cmd::find(code, keys, repeat)
        {
            self.run(cmd, audio);
            return KeyResult::Handled;
        }
        if self.modal.is_some() {
            return KeyResult::Handled;
        }
        if self.typing.is_none() && self.tw_key(code, keys, audio) {
            return KeyResult::Handled;
        }
        if self.clip_mode()
            && !(keys.ctrl || keys.shift || keys.alt)
            && let Some(d) = digit(code).and_then(|d| d.to_digit(10))
            && d > 0
        {
            if !repeat {
                self.live_key(d as usize - 1);
            }
            return KeyResult::Handled;
        }
        let Some(cmd) = cmd::find(code, keys, repeat) else {
            return KeyResult::Pass;
        };
        self.run(cmd, audio);
        if self.exit {
            return KeyResult::Exit;
        }
        KeyResult::Handled
    }
}

fn pasted_number() -> String {
    let text = crate::clipboard::get().unwrap_or_default();
    text.lines()
        .next()
        .unwrap_or("")
        .chars()
        .filter_map(|c| match c {
            '0'..='9' | '.' | '-' => Some(c),
            ',' => Some('.'),
            _ => None,
        })
        .collect()
}

fn digit(c: KeyCode) -> Option<char> {
    Some(match c {
        KeyCode::Digit0 | KeyCode::Numpad0 => '0',
        KeyCode::Digit1 | KeyCode::Numpad1 => '1',
        KeyCode::Digit2 | KeyCode::Numpad2 => '2',
        KeyCode::Digit3 | KeyCode::Numpad3 => '3',
        KeyCode::Digit4 | KeyCode::Numpad4 => '4',
        KeyCode::Digit5 | KeyCode::Numpad5 => '5',
        KeyCode::Digit6 | KeyCode::Numpad6 => '6',
        KeyCode::Digit7 | KeyCode::Numpad7 => '7',
        KeyCode::Digit8 | KeyCode::Numpad8 => '8',
        KeyCode::Digit9 | KeyCode::Numpad9 => '9',
        _ => return None,
    })
}
