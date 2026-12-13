/// Reads a whole file (`None` if it can't be read).
pub type ReadFile = fn(&std::path::Path) -> Option<Vec<u8>>;

pub mod autoplay;
pub mod beatmap;
pub mod branch;
pub mod calibrate;
pub mod clock;
pub mod defense;
pub mod difficulty;
pub mod fingerprint;
pub mod font;
pub mod genres;
pub mod library;
pub mod mods;
pub mod multiverse;
pub mod od_override;
pub mod pp;
pub mod scores;
pub mod shapeshift;
pub mod sim;
pub mod stars;
pub mod tact;
pub mod tja;
pub mod tko;

#[cfg(test)]
mod tests {
    const ENGINE: [&str; 9] = [
        "wgpu",
        "winit",
        "cpal",
        "ureq",
        "symphonia",
        "image",
        "rustls",
        "arboard",
        "taiko-rs",
    ];

    #[test]
    fn the_logic_needs_no_window_gpu_sound_or_network() {
        let manifest = include_str!("../Cargo.toml");
        for line in manifest.lines().map(str::trim) {
            let name = line.split(['=', ' ', '.']).next().unwrap_or("");
            assert!(
                !ENGINE.contains(&name),
                "taiko-logic depends on {name}: {line}"
            );
        }
    }
}
