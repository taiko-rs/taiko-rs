use std::sync::RwLock;

pub use taiko_logic::shapeshift::*;

static CURRENT: RwLock<Option<Config>> = RwLock::new(None);

pub fn set(c: Config) {
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = Some(c);
}

pub fn get() -> Config {
    CURRENT
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .unwrap_or_default()
}
