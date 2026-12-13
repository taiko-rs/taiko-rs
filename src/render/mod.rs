mod atlas;
mod background;
mod blur;
mod canvas;
mod gpu;
mod pass;
mod shader;
mod shape;
mod text;
mod theme;

#[cfg(test)]
mod tests;

#[cfg(all(test, feature = "gpu-tests"))]
#[path = "../regression/font_gpu.rs"]
mod font_gpu;

#[allow(unused_imports)]
pub use atlas::{
    Atlas, CARD_ASPECT, CARD_CELL, CARD_SLOTS, Font, PATH_PICTURE_PREFIX, PICTURE_CELL,
    PICTURE_SLOTS, PerSprite, SkinLayout, path_picture_key,
};
#[allow(unused_imports)]
pub use background::BgImage;
#[allow(unused_imports)]
pub use blur::ROUTES_BLUR;
#[allow(unused_imports)]
pub use canvas::{Canvas, HitBox};
#[allow(unused_imports)]
pub use gpu::{PresentChoice, Renderer};
#[allow(unused_imports)]
pub use shape::{
    GROUND_SHADE, OVERTIME_FRAMES, SHADE_ACROSS, SHADE_EASED, SPRITES, Shape, Space, Sprite,
    UI_SPACE_HEIGHT, VIRTUAL_HEIGHT, is_circle, quad_pad_px, rotate_shapes, shape_pixels,
    ui_space_height,
};
#[allow(unused_imports)]
pub use text::{TextSizes, shown_text_size};
#[allow(unused_imports)]
pub use theme::{
    ACCENTS, DEFAULT_ACCENT, Glide, Theme, accent, accent_name, animations, approach,
    art_pixel_size, clear_colour, edit_frame_theme, frame_now, legacy_menu, parse_accent,
    pixel_size, progress, rgba, rotate_hue, set_art_grid, set_frame_theme, set_frame_time,
    set_text_bias, set_text_grid, snap_art_delta, snap_art_position, snap_to_grid, theme, themed,
};

#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use atlas::picture_texture_bytes_after;
#[allow(unused_imports)]
pub(crate) use gpu::{dx12_needs_surface_recreate, swapchain_frame_latency};
#[allow(unused_imports)]
pub(crate) use shape::{SPRITE_BASE, foldable_ground, trim_sprites};

#[cfg(all(test, feature = "gpu-tests"))]
use atlas::{CARD_SIDE, card_texture, make_font_texture, upload_font_glyphs, write_card};
#[cfg(all(test, feature = "gpu-tests"))]
use gpu::Globals;
#[cfg(all(test, feature = "gpu-tests"))]
use shader::{BG_UNIFORM_FLOATS, bg_shader, shape_shader};
#[cfg(all(test, feature = "gpu-tests"))]
use shape::SHAPE_VERTICES;
