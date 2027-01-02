//! A server that runs alone on someone's own computer: setting it up, and the
//! settings its administrator chooses in the app rather than in files.
//!
//! Such a server has no provider beside it and signs people in itself, so
//! its first account is made here instead of at a provider.

use girens_model::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::auth::Tokens;
use crate::IsterServer;

/// The administrator a fresh server is set up with.
#[derive(Debug, Clone, Default)]
pub struct Setup {
    pub username: String,
    pub password: String,
    /// The name others see; the user name when empty.
    pub name: String,
    /// What the app that started the server told it to ask for, so that
    /// nothing else on the computer sets the server up first.
    pub secret: Option<String>,
}

/// What the administrator of a server on their own computer chooses.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// What the apps show as the name of the server.
    pub name: Option<String>,
    /// Whether other devices in the house may reach the server.
    pub on_network: bool,
    /// Where those devices reach it, like `http://192.168.1.5:8080`.
    pub address: Option<String>,
    /// The API read access token of themoviedb.org.
    pub tmdb_api_key: Option<String>,
    pub libraries: Vec<Library>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Library {
    pub name: String,
    /// `MOVIE`, `SHOW`, `MUSIC`, `BOOK`, `PODCAST`, `COMIC`, `GAME` or `PHOTO`.
    #[serde(rename = "type")]
    pub kind: String,
    /// The folders on the computer of the server that hold what is in it.
    pub folders: Vec<String>,
}

#[derive(Deserialize)]
struct Refusal {
    message: String,
}

/// What the server says is wrong, in its own words, when it says so; those
/// words are written for the person who asked.
pub(crate) async fn refusal(response: girens_model::http::Response, url: String) -> Error {
    let status = response.status();
    match response.text().await.ok().and_then(|text| serde_json::from_str::<Refusal>(&text).ok()) {
        Some(refusal) if !refusal.message.is_empty() => Error::Server(refusal.message),
        _ => Error::Status { status, url },
    }
}

/// Whether the server at `api_url` still waits for its first account.
pub async fn setup_needed(http: &girens_model::http::Client, api_url: &str) -> Result<bool> {
    #[derive(Deserialize)]
    struct Answer {
        needed: bool,
    }
    let url = format!("{api_url}/setup");
    let response = http.get(&url).send().await?;
    if !response.status().is_success() {
        return Err(Error::Status { status: response.status(), url });
    }
    let text = response.text().await?;
    let answer: Answer = serde_json::from_str(&text).map_err(|source| Error::Decode { url, source })?;
    Ok(answer.needed)
}

/// Makes the administrator of a fresh server and signs them in.
pub async fn set_up(http: &girens_model::http::Client, api_url: &str, setup: &Setup) -> Result<Tokens> {
    #[derive(Deserialize)]
    struct Answer {
        tokens: serde_json::Value,
    }
    let url = format!("{api_url}/setup");
    let name = Some(setup.name.trim()).filter(|name| !name.is_empty());
    let body = json!({
        "username": setup.username,
        "password": setup.password,
        "name": name,
        "secret": setup.secret,
        "clientId": crate::auth::CLIENT_ID,
    });
    let response = http.post(&url).json(&body).send().await?;
    if !response.status().is_success() {
        return Err(refusal(response, url).await);
    }
    let text = response.text().await?;
    let answer: Answer =
        serde_json::from_str(&text).map_err(|source| Error::Decode { url: url.clone(), source })?;
    Tokens::from_answer(answer.tokens).map_err(|source| Error::Decode { url, source })
}

impl IsterServer {
    /// The settings of a server that runs alone. Its administrator only.
    pub async fn local_settings(&self) -> Result<Settings> {
        let url = format!("{}/standalone/settings", self.api_url());
        let token = self.access_token(None).await?;
        let response = self.http().get(&url).bearer_auth(&token).send().await?;
        if !response.status().is_success() {
            return Err(refusal(response, url).await);
        }
        let text = response.text().await?;
        serde_json::from_str(&text).map_err(|source| Error::Decode { url, source })
    }

    /// Saves the settings; the server then starts anew with them, which
    /// takes a few seconds in which it does not answer. Whether it does.
    pub async fn save_local_settings(&self, settings: &Settings) -> Result<bool> {
        #[derive(Deserialize)]
        struct Answer {
            restarting: bool,
        }
        let url = format!("{}/standalone/settings", self.api_url());
        let token = self.access_token(None).await?;
        let response = self.http().post(&url).bearer_auth(&token).json(settings).send().await?;
        if !response.status().is_success() {
            return Err(refusal(response, url).await);
        }
        let text = response.text().await?;
        let answer: Answer = serde_json::from_str(&text).map_err(|source| Error::Decode { url, source })?;
        Ok(answer.restarting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_written_as_the_server_reads_them() {
        let settings = Settings {
            name: Some("Home".into()),
            on_network: true,
            address: None,
            tmdb_api_key: None,
            libraries: vec![Library { name: "Films".into(), kind: "MOVIE".into(), folders: vec!["/films".into()] }],
        };
        let written = serde_json::to_value(&settings).unwrap();
        assert_eq!(written["onNetwork"], true);
        assert_eq!(written["libraries"][0]["type"], "MOVIE");
        assert_eq!(serde_json::from_value::<Settings>(written).unwrap(), settings);
        // A server that is older or newer says less or more.
        assert_eq!(serde_json::from_str::<Settings>(r#"{"later": 1}"#).unwrap(), Settings::default());
    }
}
