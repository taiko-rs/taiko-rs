use winit::keyboard::{Key, NamedKey};

// Windows marks IME-consumed keys as Process even after preedit clears.
pub(crate) fn ime_has_key(logical: &Key, preedit: &str) -> bool {
    *logical == Key::Named(NamedKey::Process) || !preedit.is_empty()
}

pub(crate) fn pointer_wake_px(window_h: f32) -> f64 {
    (window_h as f64 * 0.01).max(6.0)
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
