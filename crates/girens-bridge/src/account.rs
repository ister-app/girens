//! What the user chose for the account on an Ister server; it goes with
//! the account to every device. A Plex server keeps nothing of the kind
//! here: for it there are no account settings.

use girens_ister::remote;

use crate::error::BridgeError;
use crate::{server, Bridge};

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct AccountSettings {
    /// The languages to hear, the most wanted first (`en`, `nl`).
    pub audio_languages: Vec<String>,
    /// The languages to read; without any, no subtitles by themselves.
    pub subtitle_languages: Vec<String>,
    /// No subtitles in the language that is spoken already.
    pub hide_subtitles_matching_audio: bool,
    /// Go past an intro without asking.
    pub auto_skip_intro: bool,
}

/// Who may see what the user plays.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum VisibleScope {
    Everyone,
    /// The people the user named.
    People,
    Nobody,
}

/// Who may control what the user plays.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum ControlScope {
    Nobody,
    Everyone,
    People,
    /// Whoever may see it.
    WhoeverSees,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct SharePerson {
    pub id: String,
    pub name: String,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct SharingSettings {
    pub visible: VisibleScope,
    pub control: ControlScope,
    /// The ids of the people who may see it, for [`VisibleScope::People`].
    pub visible_to: Vec<String>,
    pub controlled_by: Vec<String>,
    /// The people there are to name.
    pub people: Vec<SharePerson>,
}

fn shown(sharing: remote::Sharing, people: Vec<SharePerson>) -> SharingSettings {
    SharingSettings {
        visible: match sharing.now_playing_scope.as_str() {
            "EVERYONE" => VisibleScope::Everyone,
            "ALLOWLIST" => VisibleScope::People,
            _ => VisibleScope::Nobody,
        },
        control: match sharing.control_scope.as_str() {
            "EVERYONE" => ControlScope::Everyone,
            "ALLOWLIST" => ControlScope::People,
            "SAME_AS_NOW_PLAYING" => ControlScope::WhoeverSees,
            _ => ControlScope::Nobody,
        },
        visible_to: sharing.now_playing_allowed_user_ids,
        controlled_by: sharing.control_allowed_user_ids,
        people,
    }
}

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
impl Bridge {
    /// The settings of the account; nothing for a server that keeps none.
    pub async fn account_settings(&self) -> Result<Option<AccountSettings>, BridgeError> {
        self.on_core(|| async {
            let server = server()?;
            let Some(ister) = server.as_ister().cloned() else {
                return Ok(None);
            };
            let settings =
                girens_core::runtime::run(async move { ister.account_settings().await }).await?;
            Ok(Some(AccountSettings {
                audio_languages: settings.preferred_audio_languages,
                subtitle_languages: settings.preferred_subtitle_languages,
                hide_subtitles_matching_audio: settings.hide_subtitles_matching_audio,
                auto_skip_intro: settings.auto_skip_intro,
            }))
        })
        .await
    }

    /// Saves the settings of the account; what is not shown here stays as
    /// the server has it.
    pub async fn set_account_settings(&self, settings: AccountSettings) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let server = server()?;
            let Some(ister) = server.as_ister().cloned() else {
                return Err(BridgeError::failed("this server keeps no account settings"));
            };
            girens_core::runtime::run(async move {
                let mut kept = ister.account_settings().await?;
                kept.preferred_audio_languages = settings.audio_languages;
                kept.preferred_subtitle_languages = settings.subtitle_languages;
                kept.hide_subtitles_matching_audio = settings.hide_subtitles_matching_audio;
                kept.auto_skip_intro = settings.auto_skip_intro;
                ister.set_account_settings(&kept).await
            })
            .await?;
            Ok(())
        })
        .await
    }

    /// Who may see and control what the user plays; nothing for a server
    /// that has no such thing.
    pub async fn sharing_settings(&self) -> Result<Option<SharingSettings>, BridgeError> {
        self.on_core(|| async {
            let server = server()?;
            let Some(ister) = server.as_ister().cloned() else {
                return Ok(None);
            };
            let (sharing, people) =
                girens_core::runtime::run(async move { ister.sharing().await }).await?;
            let people = people
                .into_iter()
                .map(|person| SharePerson {
                    name: person.name.unwrap_or_else(|| person.id.clone()),
                    id: person.id,
                })
                .collect();
            Ok(Some(shown(sharing, people)))
        })
        .await
    }

    pub async fn set_sharing_settings(&self, settings: SharingSettings) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let server = server()?;
            let Some(ister) = server.as_ister().cloned() else {
                return Err(BridgeError::failed("this server has no sharing"));
            };
            let sharing = remote::Sharing {
                now_playing_scope: match settings.visible {
                    VisibleScope::Everyone => "EVERYONE",
                    VisibleScope::People => "ALLOWLIST",
                    VisibleScope::Nobody => "PRIVATE",
                }
                .into(),
                control_scope: match settings.control {
                    ControlScope::Nobody => "PRIVATE",
                    ControlScope::Everyone => "EVERYONE",
                    ControlScope::People => "ALLOWLIST",
                    ControlScope::WhoeverSees => "SAME_AS_NOW_PLAYING",
                }
                .into(),
                now_playing_allowed_user_ids: settings.visible_to,
                control_allowed_user_ids: settings.controlled_by,
            };
            girens_core::runtime::run(async move { ister.set_sharing(&sharing).await }).await?;
            Ok(())
        })
        .await
    }
}
