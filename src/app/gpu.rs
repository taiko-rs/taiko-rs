#[allow(unused_imports)]
use crate::*;

pub fn graphics_backends(api: &str) -> wgpu::Backends {
    match api {
        "vulkan" => wgpu::Backends::VULKAN,
        "dx12" => wgpu::Backends::DX12,
        "gl" => wgpu::Backends::GL,
        "metal" => wgpu::Backends::METAL,
        _ => auto_backends(),
    }
}

#[cfg(windows)]
pub(super) fn auto_backends() -> wgpu::Backends {
    // DXGI lists the cards without touching their Vulkan drivers.
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let cards = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12))
        .iter()
        .filter(|a| a.get_info().device_type != wgpu::DeviceType::Cpu)
        .count();
    if cards > 0 {
        return wgpu::Backends::DX12;
    }
    eprintln!("graphics: no DX12 graphics card: wgpu's choice");
    wgpu::Backends::all()
}

#[cfg(not(windows))]
pub(super) fn auto_backends() -> wgpu::Backends {
    wgpu::Backends::all()
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn startup_crash_fallback(api: &str) -> Option<&'static str> {
    match api {
        "auto" | "dx12" => Some("vulkan"),
        "vulkan" => Some("gl"),
        _ => None,
    }
}

pub(crate) mod gpu_start {
    const FILE: &str = "gpu-start";
    pub const FRAMES: u32 = 180;

    fn path() -> Option<std::path::PathBuf> {
        crate::config::data_dir().map(|d| d.join(FILE))
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn failed_last_time() -> bool {
        path().is_some_and(|p| p.exists())
    }

    pub fn starting() {
        if let Some(p) = path() {
            let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
            let _ = std::fs::write(
                p,
                "the graphics are starting; this goes once they're going\n",
            );
        }
    }

    pub fn going() {
        if let Some(p) = path() {
            let _ = std::fs::remove_file(p);
        }
    }

    const HOOK_FILE: &str = "vulkan-hook-crash";

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn hook_crashed() {
        if let Some(d) = crate::config::data_dir() {
            let _ = std::fs::write(
                d.join(HOOK_FILE),
                "a hook crashed the game drawing with Vulkan; the next start takes DX12\n",
            );
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn hook_crashed_last_time() -> bool {
        crate::config::data_dir().is_some_and(|d| std::fs::remove_file(d.join(HOOK_FILE)).is_ok())
    }
}

pub(super) const DRAWING_HOOKS: [(&str, &str); 4] = [
    ("graphics-hook64.dll", "OBS's game capture"),
    ("gameoverlayrenderer64.dll", "the Steam overlay"),
    ("discordhook64.dll", "the Discord overlay"),
    ("rtsshooks64.dll", "RivaTuner (RTSS)"),
];

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn drawing_hook(frames: &str) -> Option<(&'static str, &'static str)> {
    let frames = frames.to_ascii_lowercase();
    frames.split_whitespace().find_map(|f| {
        DRAWING_HOOKS
            .iter()
            .find(|(dll, _)| f.split('+').next() == Some(dll))
            .copied()
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn drawing_hook_advice(who: &str, dll: &str, to_dx12: bool, vulkan: bool) -> String {
    let mut out = format!(
        "It crashed inside {who} ({dll}), which hooks into the game's drawing, not in the game's own code."
    );
    if to_dx12 {
        out.push_str(
            " The next start draws with DX12 instead of Vulkan, which usually gets along with it.",
        );
    } else if vulkan {
        out.push_str(" Picking DX12 in Settings > Video > Renderer may avoid it.");
    }
    if dll == "graphics-hook64.dll" {
        out.push_str(" If it happens again, capture the game in OBS with Window Capture instead of Game Capture.");
    } else {
        out.push_str(" If it happens again, turning that overlay off avoids it.");
    }
    out
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) static VULKAN_ON_AUTO: AtomicBool = AtomicBool::new(false);
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) static VULKAN: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
mod drawing_hook_tests {
    use super::*;

    #[test]
    fn finds_obs_game_capture_in_the_frames() {
        let frames = "frames: taiko-rs.exe+0x7b154f KERNELBASE.dll+0x10f4e3 dxcore.dll+0x26d72 d3d11.dll+0xd2f7 graphics-hook64.dll+0x9b45 taiko-rs.exe+0xa1ee83";
        assert_eq!(
            drawing_hook(frames),
            Some(("graphics-hook64.dll", "OBS's game capture"))
        );
        assert_eq!(
            drawing_hook("frames: GameOverlayRenderer64.dll+0x10 taiko-rs.exe+0x1").map(|h| h.1),
            Some("the Steam overlay")
        );
        assert_eq!(
            drawing_hook("frames: taiko-rs.exe+0x1 nvoglv64.dll+0x2"),
            None
        );
        assert_eq!(drawing_hook("frames: not-graphics-hook64.dll+0x2"), None);
    }

    #[test]
    fn advice_says_what_happens_next() {
        let a = drawing_hook_advice("OBS's game capture", "graphics-hook64.dll", true, true);
        assert!(a.contains("DX12 instead of Vulkan") && a.contains("Window Capture"));
        let b = drawing_hook_advice(
            "the Steam overlay",
            "gameoverlayrenderer64.dll",
            false,
            true,
        );
        assert!(b.contains("Settings > Video > Renderer") && b.contains("overlay off"));
        assert!(
            !drawing_hook_advice(
                "the Steam overlay",
                "gameoverlayrenderer64.dll",
                false,
                false
            )
            .contains("DX12")
        );
    }

    #[test]
    fn startup_crash_fallback_steps_to_gl_and_stops() {
        assert_eq!(startup_crash_fallback("auto"), Some("vulkan"));
        assert_eq!(startup_crash_fallback("dx12"), Some("vulkan"));
        assert_eq!(startup_crash_fallback("vulkan"), Some("gl"));
        assert_eq!(startup_crash_fallback("gl"), None);
        assert_eq!(startup_crash_fallback("metal"), None);
        assert_eq!(startup_crash_fallback(""), None);

        let mut api = "auto";
        let mut chain = Vec::new();
        while let Some(next) = startup_crash_fallback(api) {
            chain.push(next);
            api = next;
        }
        assert_eq!(chain, vec!["vulkan", "gl"]);
    }
}
