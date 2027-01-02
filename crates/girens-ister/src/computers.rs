//! The computers that joined a cluster to transcode for it: adding the one
//! the app runs on, and, for who runs the cluster, letting them in.

use girens_model::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::IsterServer;

/// A computer that was added to the cluster.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Computer {
    pub id: String,
    pub name: String,
    /// What it runs on, as it said itself.
    pub platform: Option<String>,
    /// The name of who added it.
    pub added_by_name: Option<String>,
    /// Whether an administrator let it in. Until then it gets no work.
    pub approved: bool,
    /// Whether it is asking the server for work right now.
    pub connected: bool,
    pub last_seen_at: Option<String>,
}

/// A computer that was just added, with the token it is to present.
#[derive(Debug, Clone, Deserialize)]
pub struct Added {
    pub computer: Computer,
    pub token: String,
}

impl IsterServer {
    async fn computers_call(&self, post: bool, path: &str, body: Option<serde_json::Value>) -> Result<String> {
        let url = format!("{}{path}", self.api_url());
        let token = self.access_token(None).await?;
        let request = if post { self.http().post(&url) } else { self.http().get(&url) };
        let request = match body {
            Some(body) => request.json(&body),
            None => request,
        };
        let response = request.bearer_auth(&token).send().await?;
        if !response.status().is_success() {
            return Err(crate::local::refusal(response, url).await);
        }
        Ok(response.text().await?)
    }

    /// Adds a computer to the cluster in the name of who is signed in. That
    /// of an administrator is let in at once.
    pub async fn add_computer(&self, name: &str, platform: &str) -> Result<Added> {
        let body = serde_json::json!({"name": name, "platform": platform});
        let text = self.computers_call(true, "/computers", Some(body)).await?;
        serde_json::from_str(&text)
            .map_err(|source| Error::Decode { url: format!("{}/computers", self.api_url()), source })
    }

    /// The computers of the cluster: all of them for an administrator, one's
    /// own for anybody else.
    pub async fn computers(&self) -> Result<Vec<Computer>> {
        let text = self.computers_call(false, "/computers", None).await?;
        serde_json::from_str(&text)
            .map_err(|source| Error::Decode { url: format!("{}/computers", self.api_url()), source })
    }

    /// Lets a computer in. Administrators only.
    pub async fn approve_computer(&self, id: &str) -> Result<()> {
        self.computers_call(true, &format!("/computers/{id}/approve"), None).await.map(drop)
    }

    /// Takes a computer out of the cluster: one's own, or any as administrator.
    pub async fn remove_computer(&self, id: &str) -> Result<()> {
        self.computers_call(true, &format!("/computers/{id}/delete"), None).await.map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_is_read_as_the_server_writes_it() {
        let text = r#"{"computer":{"addedBy":"u","addedByName":"Ada","approved":false,"connected":true,
            "dateCreated":"2027-01-02T00:00:20Z","id":"c1","lastSeenAt":null,"name":"Desk","platform":"linux"},"token":"t"}"#;
        let added: Added = serde_json::from_str(text).unwrap();
        assert_eq!(added.token, "t");
        assert_eq!(
            added.computer,
            Computer {
                id: "c1".into(),
                name: "Desk".into(),
                platform: Some("linux".into()),
                added_by_name: Some("Ada".into()),
                approved: false,
                connected: true,
                last_seen_at: None,
            }
        );
    }
}
