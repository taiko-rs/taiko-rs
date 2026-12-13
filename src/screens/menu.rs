pub(crate) fn update_badge(build: &str) -> String {
    tr!("update {build}  Ctrl+U", "アップデート {build}  Ctrl+U", "обновить {build}  Ctrl+U"; [] [build])
}

pub(crate) fn updating_badge(p: f32) -> String {
    let p = p * 100.0;
    tr!("updating {p:.0}%", "更新中 {p:.0}%", "обновление {p:.0}%"; [] [p])
}

pub(crate) fn restart_update_badge() -> String {
    tr!(
        "restart to update  Ctrl+U",
        "再起動して更新  Ctrl+U",
        "перезапустить  Ctrl+U"
    )
    .into()
}
