use std::sync::atomic::{AtomicU64, Ordering};

pub use taiko_logic::od_override::*;

static CURRENT: AtomicU64 = AtomicU64::new(DEFAULT.to_bits());

pub fn set(od: f64) {
    CURRENT.store(clamped(od).to_bits(), Ordering::Relaxed);
}

pub fn get() -> f64 {
    f64::from_bits(CURRENT.load(Ordering::Relaxed))
}
