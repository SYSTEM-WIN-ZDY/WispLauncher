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
            mctier_drain_signals,
            mctier_send_signal,
            mctier_send_media_state,
            mctier_media_peers,
            mctier_send_file,
            mctier_incoming_files,
            mctier_accept_file,
            mctier_take_file,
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

#[tauri::command]
pub async fn mctier_drain_signals() -> Result<Vec<theseus::mctier::SignalFrame>>
{
    Ok(theseus::mctier::drain_signals().await)
}

#[tauri::command]
pub async fn mctier_send_signal(
    to: String,
    kind: String,
    session: String,
    payload: String,
) -> Result<()> {
    Ok(theseus::mctier::send_rtc_signal(to, kind, session, payload)
        .await
        .map_err(theseus::Error::from)?)
}

#[tauri::command]
pub async fn mctier_send_media_state(
    kind: String,
    enabled: bool,
) -> Result<()> {
    Ok(theseus::mctier::send_media_state(kind, enabled)
        .await
        .map_err(theseus::Error::from)?)
}

#[tauri::command]
pub async fn mctier_media_peers() -> Result<Vec<theseus::mctier::MediaPeer>> {
    Ok(theseus::mctier::media_peers().await)
}

#[tauri::command]
pub async fn mctier_send_file(name: String, bytes: Vec<u8>) -> Result<String> {
    Ok(theseus::mctier::send_file(name, bytes)
        .await
        .map_err(theseus::Error::from)?)
}

#[tauri::command]
pub async fn mctier_incoming_files()
-> Result<Vec<theseus::mctier::IncomingFile>> {
    Ok(theseus::mctier::incoming_files().await)
}

#[tauri::command]
pub async fn mctier_accept_file(id: String, accepted: bool) -> Result<()> {
    Ok(theseus::mctier::accept_file(id, accepted)
        .await
        .map_err(theseus::Error::from)?)
}

#[tauri::command]
pub async fn mctier_take_file(id: String) -> Result<Vec<u8>> {
    Ok(theseus::mctier::take_completed_file(&id)
        .await
        .map_err(theseus::Error::from)?)
}
