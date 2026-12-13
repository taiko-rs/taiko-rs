use super::screen::{Frame, Key, Screen};
use crate::*;

pub(crate) struct CalibrateDone {
    pub(crate) estimate: calibrate::Estimate,
    pub(crate) back: Scene,
}

impl CalibrateDone {
    pub(crate) fn scene(estimate: calibrate::Estimate, back: Scene) -> Scene {
        Scene::new(CalibrateDone { estimate, back })
    }

    pub(crate) fn leave(self, state: &mut State, apply: bool) {
        state.stop_audio();
        let CalibrateDone { estimate, back } = self;
        if apply {
            state.cfg.vsync_tune_ms = estimate.suggested_offset.clamp(-200.0, 200.0);
            state.cfg.save();
            state.toast(tr!("vsync compensation fine tune set to {:+.0} ms", "垂直同期の補正の微調整を{:+.0} msにしました", "точная компенсация vsync: {:+.0} мс"; [state.cfg.vsync_tune_ms] []));
        }
        state.scene = back;
    }

    fn take(&mut self) -> CalibrateDone {
        CalibrateDone {
            estimate: self.estimate,
            back: std::mem::replace(&mut self.back, SongSelect::scene()),
        }
    }
}

impl Screen for CalibrateDone {
    #[cfg(test)]
    fn name(&self) -> &'static str {
        "CalibrateDone"
    }

    fn activity(&self) -> &'static str {
        "calibration"
    }

    fn presence(&self, _state: &State) -> Option<(String, String)> {
        Some({
            (
                tr!("Calibrating", "調整中", "Калибровка").into(),
                String::new(),
            )
        })
    }

    fn background_dim(&self) -> Option<f32> {
        Some(0.0)
    }

    fn top_bar(&self) -> bool {
        true
    }

    fn calibrating(&self) -> bool {
        true
    }

    fn key(&mut self, state: &mut State, key: Key) {
        let Key {
            code,
            repeat,
            window,
            ..
        } = key;
        if repeat {
            return;
        }
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter => self.take().leave(state, true),
            KeyCode::Escape => self.take().leave(state, false),
            KeyCode::KeyR => {
                state.scene = self.take().back;
                state.start_calibration_as(true);
            }
            KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                let step = if code == KeyCode::ArrowRight {
                    5.0
                } else {
                    -5.0
                };
                let (lo, hi) = calibrate::BPM_RANGE;
                state.cfg.calibration_bpm = (state.cfg.calibration_bpm + step).clamp(lo, hi);
                state.cfg.save();
            }
            KeyCode::F11 => state.toggle_fullscreen(window),
            KeyCode::F12 => state.screenshot_due = true,
            KeyCode::KeyQ if state.modifiers_ctrl => state.ask_quit(),
            _ => {}
        }
    }

    fn draw(&mut self, state: &mut State, canvas: &mut Canvas, _frame: &Frame) -> Option<Scene> {
        calibrate::draw_vsync_result(
            canvas,
            &self.estimate,
            state.cfg.vsync_tune_ms,
            state.cfg.calibration_bpm,
        );
        None
    }
}
