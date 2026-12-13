pub mod multiverse;
pub mod od_override;
pub mod shapeshift;
pub mod tact;

#[cfg(test)]
mod tests {
    #[test]
    fn the_mods_own_modules_draw_nothing() {
        let logic = [
            (
                "multiverse",
                include_str!("../crates/taiko-logic/src/multiverse.rs"),
            ),
            (
                "od_override",
                include_str!("../crates/taiko-logic/src/od_override.rs"),
            ),
            (
                "shapeshift",
                include_str!("../crates/taiko-logic/src/shapeshift.rs"),
            ),
            ("tact", include_str!("../crates/taiko-logic/src/tact.rs")),
            ("stars", include_str!("../crates/taiko-logic/src/stars.rs")),
        ];
        for (name, src) in logic {
            for layer in ["hit", "render", "mobile", "social", "style", "mod_setup"] {
                assert!(
                    !src.contains(&format!("crate::{layer}::")),
                    "{name}.rs names crate::{layer}"
                );
            }
            assert!(!src.contains("Canvas"), "{name}.rs draws");
        }
    }
}
