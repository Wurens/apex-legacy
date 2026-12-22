use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

// Keep the final consent prompt outside the webview and use only values verified in Rust.
pub fn confirm(
    app: &AppHandle,
    language: &str,
    version: &str,
    preview: bool,
    hash: &str,
    packed: bool,
) -> bool {
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    let (label, warning, bundle, install, cancel) = if language == "en" {
        (" (pre-release)",
         "The installer matches the SHA-256 published by Wurens/apex-legacy on GitHub. This does not verify the publisher's identity. Apex Legacy will close when setup starts.",
         "The public build excludes game videos. Bundled intros will first be copied to your library.",
         "Run installer", "Cancel")
    } else {
        (" (предварительная версия)",
         "SHA-256 установщика совпадает с данными Wurens/apex-legacy на GitHub. Эта проверка не подтверждает личность издателя. При запуске установщика Apex Legacy закроется.",
         "В публичной сборке нет игровых роликов. Перед запуском установщика встроенные заставки будут сохранены в библиотеку.",
         "Запустить установщик", "Отмена")
    };
    let label = if preview { label } else { "" };
    let bundle = if packed {
        format!("\n\n{bundle}")
    } else {
        String::new()
    };
    app.dialog()
        .message(format!(
            "Apex Legacy {version}{label}\n\n{warning}{bundle}\n\nSHA-256\n{hash}"
        ))
        .title("Apex Legacy")
        .parent(&window)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            install.into(),
            cancel.into(),
        ))
        .blocking_show()
}
