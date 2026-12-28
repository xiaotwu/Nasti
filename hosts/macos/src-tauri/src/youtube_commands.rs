//! The interface's command for the Google account and its playlists (`nasti-account`).
use crate::host_messages::HostError;
use crate::models::{YoutubeReply, YoutubeRequest};
pub(crate) use nasti_account::YoutubeServices;
use tauri::{AppHandle, Manager, State};

pub(crate) struct YoutubeService(pub Result<YoutubeServices, String>);

#[tauri::command]
pub(crate) async fn youtube_playlist_action(
    app: AppHandle,
    args: YoutubeRequest,
    service: State<'_, YoutubeService>,
    media: State<'_, crate::catalog_commands::MediaServices>,
) -> Result<YoutubeReply, HostError> {
    let youtube = service.0.as_ref().map_err(Clone::clone)?;
    if matches!(args, YoutubeRequest::Status) {
        let (status, warm) = youtube.status_at_start().await;
        if warm {
            tauri::async_runtime::spawn(async move {
                if let Ok(youtube) = &app.state::<YoutubeService>().0 {
                    youtube.warm().await;
                }
            });
        }
        return Ok(YoutubeReply::Status(status));
    }
    youtube.run(args, &media.library).await.map_err(HostError::from)
}
