use crate::api::Result;

pub fn init<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("mctier")
        .invoke_handler(tauri::generate_handler![
            mctier_get_state,
            mctier_connect,
            mctier_disconnect,
            mctier_request_players,
            mctier_send_chat,
            mctier_get_easytier_state,
            mctier_start_easytier,
            mctier_stop_easytier,
            mctier_download_easytier,
        ])
        .build()
}

#[tauri::command]
pub async fn mctier_get_state() -> Result<theseus::mctier::RoomSnapshot> {
    Ok(theseus::mctier::snapshot().await)
}

#[tauri::command]
pub async fn mctier_connect(config: theseus::mctier::RoomConfig) -> Result<()> {
    let version = env!("CARGO_PKG_VERSION").to_string();
    Ok(theseus::mctier::connect(config, version)
        .await
        .map_err(theseus::Error::from)?)
}

#[tauri::command]
pub async fn mctier_disconnect() -> Result<()> {
    theseus::mctier::disconnect().await;
    Ok(())
}

#[tauri::command]
pub async fn mctier_request_players() -> Result<()> {
    Ok(theseus::mctier::request_players()
        .await
        .map_err(theseus::Error::from)?)
}

#[tauri::command]
pub async fn mctier_send_chat(content: String) -> Result<()> {
    Ok(theseus::mctier::send_chat(&content)
        .await
        .map_err(theseus::Error::from)?)
}

#[tauri::command]
pub async fn mctier_get_easytier_state()
-> Result<theseus::easytier::EasyTierState> {
    Ok(theseus::easytier::get_state().await)
}

#[tauri::command]
pub async fn mctier_start_easytier(
    network_name: String,
    network_secret: String,
    nodes: Vec<String>,
) -> Result<()> {
    Ok(
        theseus::easytier::start_network(network_name, network_secret, nodes)
            .await
            .map_err(theseus::Error::from)?,
    )
}

#[tauri::command]
pub async fn mctier_stop_easytier() -> Result<()> {
    theseus::easytier::stop_network().await;
    Ok(())
}

#[tauri::command]
pub async fn mctier_download_easytier(version: String) -> Result<()> {
    theseus::easytier::download_binary(&version)
        .await
        .map_err(theseus::Error::from)?;
    Ok(())
}
