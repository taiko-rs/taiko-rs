use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::Instant;

use winit::keyboard::{Key, KeyCode, NamedKey};
use winit::window::Window;

use crate::{State, audio, beatmap, config, keys};

// Windows marks IME-consumed keys as Process even after preedit clears.
pub(crate) fn ime_has_key(logical: &Key, preedit: &str) -> bool {
    *logical == Key::Named(NamedKey::Process) || !preedit.is_empty()
}

pub(crate) fn pointer_wake_px(window_h: f32) -> f64 {
    (window_h as f64 * 0.01).max(6.0)
}

pub(crate) struct FastInput {
    // Four 16-bit key IDs (slots 0..4: LK, LD, RD, RK); 0 disables the fast path.
    // Published with Release after `volume` so Acquire readers see a consistent pair.
    packed_keys: AtomicU64,
    volume: AtomicU32,
    audio: RwLock<Option<audio::AudioTrigger>>,
}

impl FastInput {
    pub(crate) fn new(audio: Option<audio::AudioTrigger>) -> Self {
        Self {
            packed_keys: AtomicU64::new(0),
            volume: AtomicU32::new(1.0f32.to_bits()),
            audio: RwLock::new(audio),
        }
    }

    pub(crate) fn sync(&self, state: &State) {
        let audio_matches = {
            let current = self.audio.read().unwrap_or_else(|e| e.into_inner());
            match (&*current, &state.audio) {
                (None, None) => true,
                (Some(trigger), Some(engine)) => trigger.matches(engine),
                _ => false,
            }
        };
        if !audio_matches {
            let mut current = self.audio.write().unwrap_or_else(|e| e.into_inner());
            *current = state.audio.as_ref().map(audio::Engine::trigger);
        }
        match fast_play_state(state) {
            Some((packed, volume)) => {
                self.volume.store(volume.to_bits(), Ordering::Relaxed);
                self.packed_keys.store(packed, Ordering::Release);
            }
            None => {
                self.packed_keys.store(0, Ordering::Release);
            }
        }
    }

    pub(crate) fn is_active_drum_key(&self, code: KeyCode) -> bool {
        let packed = self.packed_keys.load(Ordering::Acquire);
        packed != 0 && drum_slot_in(packed, code).is_some()
    }

    pub(crate) fn try_handle_press(&self, code: KeyCode, repeat: bool) -> Option<bool> {
        let packed = self.packed_keys.load(Ordering::Acquire);
        if packed == 0 {
            return None;
        }
        let slot = drum_slot_in(packed, code)?;
        if repeat {
            return Some(false);
        }
        let audio = self.audio.read().unwrap_or_else(|e| e.into_inner());
        let Some(trigger) = audio.as_ref() else {
            return Some(false);
        };
        let sfx = if slot == 0 || slot == 3 {
            audio::Sfx::Kat
        } else {
            audio::Sfx::Don
        };
        let volume = f32::from_bits(self.volume.load(Ordering::Relaxed));
        trigger.sfx_at(sfx, volume);
        Some(true)
    }
}

fn drum_slot_in(packed: u64, code: KeyCode) -> Option<usize> {
    let id = config::fast_key_id(code)?;
    (0..4).find(|&slot| ((packed >> (slot * 16)) & 0xFFFF) as u16 == id)
}

fn fast_play_state(state: &State) -> Option<(u64, f32)> {
    if !state.scene.plays_song()
        || state.backgrounded
        || !state.focused
        || state.cfg.volumes().1 <= 0.0
        || state.play_input_blocked()
    {
        return None;
    }
    let game = state.play.as_deref()?;
    if !game.accepts_live_hitsound() || state.watching_play(game) {
        return None;
    }
    let mut packed = 0u64;
    for (slot, &code) in state.cfg.keys.iter().enumerate() {
        if code == KeyCode::F9 {
            continue;
        }
        let plain = keys::Chord::plain(code);
        if state.cfg.preset_keys.contains(&plain) {
            continue;
        }
        if let Some(id) = config::fast_key_id(code) {
            packed |= u64::from(id) << (slot * 16);
        }
    }
    if packed == 0 {
        return None;
    }
    let volume = beatmap::control_point_at(&game.map().control_points, game.time()).volume;
    Some((packed, volume))
}

pub(crate) enum TimestampedInput {
    KeyPress {
        code: KeyCode,
        logical: Key,
        repeat: bool,
        text: Option<String>,
        at: Instant,
        hitsound_played: bool,
    },
    KeyRelease {
        code: KeyCode,
        at: Instant,
    },
}

#[derive(Default)]
pub(crate) struct InputQueue {
    events: Mutex<VecDeque<TimestampedInput>>,
    has_pending: AtomicBool,
}

impl InputQueue {
    pub(crate) fn push(&self, event: TimestampedInput) {
        let mut q = self.events.lock().unwrap_or_else(|e| e.into_inner());
        q.push_back(event);
        self.has_pending.store(true, Ordering::Release);
    }

    pub(crate) fn drain_into(&self, state: &mut State, window: Option<&Window>) {
        if !self.has_pending.load(Ordering::Acquire) {
            return;
        }
        let pending: Vec<TimestampedInput> = {
            let mut q = self.events.lock().unwrap_or_else(|e| e.into_inner());
            self.has_pending.store(false, Ordering::Release);
            if q.is_empty() {
                return;
            }
            q.drain(..).collect()
        };
        for event in pending {
            match event {
                TimestampedInput::KeyPress {
                    code,
                    logical,
                    repeat,
                    text,
                    at,
                    hitsound_played,
                } => audio::with_hitsound_played(hitsound_played, || {
                    state.press_from_window(code, &logical, repeat, text.as_deref(), at, window);
                }),
                TimestampedInput::KeyRelease { code, at } => {
                    state.key_released_at(code, at);
                }
            }
        }
    }
}

#[cfg(test)]
mod ime_key_tests {
    use super::*;

    #[test]
    fn keys_go_to_the_input_method_while_a_word_is_composed() {
        let enter = Key::Named(NamedKey::Enter);
        let tab = Key::Named(NamedKey::Tab);
        assert!(!ime_has_key(&enter, ""));
        assert!(!ime_has_key(&tab, ""));
        assert!(ime_has_key(&enter, "にほ"));
        assert!(ime_has_key(&tab, "にほ"));
        assert!(ime_has_key(&Key::Named(NamedKey::Process), ""));
    }
}

#[cfg(test)]
mod pointer_wake_tests {
    use super::*;

    #[test]
    fn a_hidden_pointer_needs_more_than_a_twitch_to_show() {
        let wake = pointer_wake_px(1080.0);
        assert!(wake > 3.0f64.hypot(3.0));
        assert!(wake < 20.0);
        assert!(pointer_wake_px(2160.0) > wake);
        assert!(pointer_wake_px(300.0) >= 6.0);
    }
}

#[cfg(test)]
mod fast_input_tests {
    use std::sync::mpsc::Receiver;
    use std::time::Duration;

    use super::*;
    use crate::mods::{Mod, Mods};

    fn mods_with(m: Mod) -> Mods {
        let mut mods = Mods::NONE;
        mods.toggle(m);
        mods
    }

    fn active_play_with_audio() -> (State, FastInput, Receiver<audio::Cmd>) {
        let mut s = crate::settings_tests::in_a_song(false);
        s.play.as_deref_mut().unwrap().set_record(true);
        s.focused = true;
        s.cfg.master_volume = 1.0;
        s.cfg.fx_volume = 1.0;
        let engine = audio::Engine::silent_for_tests(48_000);
        let rx = engine.commands_for_tests();
        let fast = FastInput::new(Some(engine.trigger()));
        s.audio = Some(engine);
        fast.sync(&s);
        (s, fast, rx)
    }

    fn drain_sfx(rx: &Receiver<audio::Cmd>) -> Vec<(audio::Sfx, f32)> {
        let mut out = Vec::new();
        while let Ok(cmd) = rx.try_recv() {
            if let audio::Cmd::Sfx(sfx, vol) = cmd {
                out.push((sfx, vol));
            }
        }
        out
    }

    #[test]
    fn active_drum_hit_fires_lockfree_once_without_double_trigger() {
        let (mut s, fast, rx) = active_play_with_audio();
        let queue = InputQueue::default();
        let at = Instant::now();

        let lk = s.cfg.keys[0];
        let ld = s.cfg.keys[1];
        let rd = s.cfg.keys[2];
        let rk = s.cfg.keys[3];

        for (code, expected) in [
            (lk, audio::Sfx::Kat),
            (ld, audio::Sfx::Don),
            (rd, audio::Sfx::Don),
            (rk, audio::Sfx::Kat),
        ] {
            let played = fast.try_handle_press(code, false);
            assert_eq!(played, Some(true));
            let immediate = drain_sfx(&rx);
            assert_eq!(immediate.len(), 1);
            assert_eq!(immediate[0].0, expected);

            queue.push(TimestampedInput::KeyPress {
                code,
                logical: Key::Character("a".into()),
                repeat: false,
                text: Some("a".into()),
                at,
                hitsound_played: true,
            });
            queue.drain_into(&mut s, None);

            assert!(
                drain_sfx(&rx).is_empty(),
                "draining a fast-path hit must not double-play the hitsound"
            );
        }
        assert_eq!(s.game().unwrap().inputs().len(), 4);
    }

    #[test]
    fn repeat_and_non_drum_keys_do_not_fire_lockfree_hitsound() {
        let (s, fast, rx) = active_play_with_audio();
        let drum = s.cfg.keys[1];

        assert_eq!(fast.try_handle_press(drum, true), Some(false));
        assert!(drain_sfx(&rx).is_empty());

        assert_eq!(fast.try_handle_press(KeyCode::Escape, false), None);
        assert_eq!(fast.try_handle_press(KeyCode::Space, false), None);
        assert!(drain_sfx(&rx).is_empty());
    }

    #[test]
    fn blocked_states_disable_lockfree_hitsound() {
        let (mut s, fast, rx) = active_play_with_audio();
        let drum = s.cfg.keys[1];

        s.play.as_deref_mut().unwrap().set_paused(Some(0));
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), None);
        s.play.as_deref_mut().unwrap().set_paused(None);
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), Some(true));
        drain_sfx(&rx);

        s.social.open = true;
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), None);
        s.social.open = false;

        s.mod_select = Some(0);
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), None);
        s.mod_select = None;

        s.quit_asked = true;
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), None);
        s.quit_asked = false;

        s.play
            .as_deref_mut()
            .unwrap()
            .set_mods(mods_with(Mod::Relax));
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), None);

        s.play
            .as_deref_mut()
            .unwrap()
            .set_mods(mods_with(Mod::Autoplay));
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), None);

        s.play
            .as_deref_mut()
            .unwrap()
            .set_mods(mods_with(Mod::Alternate));
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), None);
        s.play.as_deref_mut().unwrap().set_mods(Mods::NONE);

        s.play.as_deref_mut().unwrap().set_mute_hits(true);
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), None);
        s.play.as_deref_mut().unwrap().set_mute_hits(false);

        s.cfg.fx_volume = 0.0;
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), None);
        s.cfg.fx_volume = 1.0;

        s.scene = crate::SongSelect::scene();
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), None);

        s.open_editor_home();
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), None);

        assert!(drain_sfx(&rx).is_empty());
    }

    #[test]
    fn queued_events_drain_in_fifo_timestamp_order() {
        let (mut s, fast, rx) = active_play_with_audio();
        let queue = InputQueue::default();
        let base = Instant::now();
        let t1 = base + Duration::from_millis(10);
        let t2 = base + Duration::from_millis(25);
        let t3 = base + Duration::from_millis(40);

        let keys = [s.cfg.keys[0], s.cfg.keys[1], s.cfg.keys[3]];
        for (code, at) in [(keys[0], t1), (keys[1], t2), (keys[2], t3)] {
            let played = fast.try_handle_press(code, false).unwrap();
            queue.push(TimestampedInput::KeyPress {
                code,
                logical: Key::Character("x".into()),
                repeat: false,
                text: Some("x".into()),
                at,
                hitsound_played: played,
            });
            queue.push(TimestampedInput::KeyRelease {
                code,
                at: at + Duration::from_millis(5),
            });
        }
        assert_eq!(drain_sfx(&rx).len(), 3);

        queue.drain_into(&mut s, None);
        assert!(drain_sfx(&rx).is_empty());

        let inputs = s.game().unwrap().inputs();
        assert_eq!(inputs.len(), 3);
        assert_eq!(inputs[0].1, 0);
        assert_eq!(inputs[1].1, 1);
        assert_eq!(inputs[2].1, 3);
        assert!(inputs[0].0 < inputs[1].0);
        assert!(inputs[1].0 < inputs[2].0);
    }

    #[test]
    fn recreating_audio_engine_updates_fast_input_trigger() {
        let (mut s, fast, old_rx) = active_play_with_audio();
        let queue = InputQueue::default();
        let drum = s.cfg.keys[1];

        let new_engine = audio::Engine::silent_for_tests(48_000);
        let new_rx = new_engine.commands_for_tests();
        s.audio = Some(new_engine);
        fast.sync(&s);

        assert_eq!(fast.try_handle_press(drum, false), Some(true));
        assert!(
            drain_sfx(&old_rx).is_empty(),
            "hitsound must not go to the replaced audio engine"
        );
        let sent = drain_sfx(&new_rx);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0, audio::Sfx::Don);

        queue.push(TimestampedInput::KeyPress {
            code: drum,
            logical: Key::Character("f".into()),
            repeat: false,
            text: Some("f".into()),
            at: Instant::now(),
            hitsound_played: true,
        });
        queue.drain_into(&mut s, None);
        assert!(drain_sfx(&new_rx).is_empty());

        s.audio = None;
        fast.sync(&s);
        assert_eq!(fast.try_handle_press(drum, false), Some(false));
    }

    #[test]
    fn big_note_finisher_plays_finish_layer_without_doubling_base_hit() {
        use crate::game::Audio as _;

        let (s, _, rx) = active_play_with_audio();
        let suppressed = audio::sound_without_hits(&s.audio).expect("audio engine");

        suppressed.sfx_at(crate::game::Sound::Don, 0.8);
        suppressed.sfx_at(crate::game::Sound::Kat, 0.8);
        assert!(drain_sfx(&rx).is_empty());

        suppressed.sfx_at(crate::game::Sound::BigDon, 0.75);
        suppressed.sfx_at(crate::game::Sound::BigKat, 0.5);
        suppressed.sfx_at(crate::game::Sound::ComboBreak, 1.0);
        let got = drain_sfx(&rx);
        assert_eq!(
            got,
            vec![
                (audio::Sfx::Finish, 0.75),
                (audio::Sfx::Finish, 0.5),
                (audio::Sfx::ComboBreak, 1.0),
            ]
        );

        let custom = audio::hitsound_set(
            48_000,
            audio::Custom {
                finish: Some(vec![0.25, -0.25]),
                ..Default::default()
            },
        );
        assert_eq!(&*custom[audio::Sfx::Finish as usize], &[0.25, -0.25]);
    }
}
