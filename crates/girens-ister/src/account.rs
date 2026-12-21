//! What a user chose for the account on an Ister server: the languages to
//! hear and read and how video is sent. It goes with the account, to
//! every device. Who may see what plays is in `remote`.

use girens_model::Result;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::queries;
use crate::server::IsterServer;

/// The settings of the account, as the server keeps them. They are sent
/// back whole: the server knows no change of one of them.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// The languages to hear, the most wanted first.
    pub preferred_audio_languages: Vec<String>,
    /// The languages to read; without any, no subtitles by themselves.
    pub preferred_subtitle_languages: Vec<String>,
    pub direct_play: bool,
    pub transcode: bool,
    /// The highest picture to convert to; every one without it.
    pub max_video_height: Option<u32>,
    pub auto_skip_intro: bool,
    /// No subtitles in the language that is spoken already.
    pub hide_subtitles_matching_audio: bool,
}

impl IsterServer {
    pub async fn account_settings(&self) -> Result<Settings> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            user_settings: Settings,
        }
        let answer: Answer = self.query(queries::ACCOUNT_SETTINGS, json!({})).await?;
        Ok(answer.user_settings)
    }

    /// Saves the settings of the account. What is played from now on goes
    /// by them.
    pub async fn set_account_settings(&self, settings: &Settings) -> Result<Settings> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            update_user_settings: Settings,
        }
        let answer: Answer = self
            .query(queries::UPDATE_ACCOUNT_SETTINGS, json!({ "input": settings }))
            .await?;
        let saved = answer.update_user_settings;
        self.settings_changed(&saved);
        Ok(saved)
    }
}
