use std::sync::atomic::{AtomicUsize, Ordering};

pub use taiko_logic::tact::*;

static CURRENT: AtomicUsize = AtomicUsize::new(DEFAULT);

pub fn set(i: usize) {
    CURRENT.store(i.min(STEPS.len() - 1), Ordering::Relaxed);
}

pub fn get() -> Step {
    step(CURRENT.load(Ordering::Relaxed))
}
