//! Finding a server and signing in to it: with a name and a password, or
//! with a code that is approved on a device that is signed in already
//! (Quick Connect).

use girens_model::http::Method;
use serde::Deserialize;
use serde_json::json;
use url::Url;

use girens_model::{Error, Result};

use crate::client::{self, ClientInfo};

/// The oldest server this was written for.
const OLDEST: u32 = 10;

/// What a server tells anyone about itself.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Found {
    /// What tells this server from others.
    pub id: String,
    #[serde(default)]
    pub server_name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    product_name: Option<String>,
    /// The address it was found at, with its scheme.
    #[serde(skip)]
    pub url: String,
}

/// Someone who signed in: what to connect with from then on.
#[derive(Debug, Clone)]
pub struct SignedIn {
    pub token: String,
    pub user_id: String,
    pub user_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Answer {
    access_token: String,
    user: AnswerUser,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AnswerUser {
    id: String,
    #[serde(default)]
    name: String,
}

impl From<Answer> for SignedIn {
    fn from(answer: Answer) -> Self {
        SignedIn {
            token: answer.access_token,
            user_id: answer.user.id,
            user_name: answer.user.name,
        }
    }
}

/// A code that waits to be approved.
#[derive(Debug, Clone)]
pub struct QuickConnect {
    /// What the user types on the other device.
    pub code: String,
    secret: String,
    base: Url,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct QuickState {
    #[serde(default)]
    authenticated: bool,
    #[serde(default)]
    secret: String,
    #[serde(default)]
    code: String,
}

/// Finds the Jellyfin server at `address`, as the user typed it.
pub async fn discover(http: &girens_model::http::Client, client: &ClientInfo, address: &str) -> Result<Found> {
    let base = client::base_url(address)?;
    let request = client::request(http, client, None, Method::GET, &base, "/System/Info/Public");
    let mut found: Found = client::send(request).await.map_err(|err| match err {
        // Something answers there, but not as a Jellyfin server does.
        Error::Decode { .. } | Error::Status { .. } => {
            Error::Server("there is no Jellyfin server at this address".into())
        }
        err => err,
    })?;
    if let Some(product) = &found.product_name {
        if !product.to_ascii_lowercase().contains("jellyfin") {
            return Err(Error::Server("there is no Jellyfin server at this address".into()));
        }
    }
    let major = found
        .version
        .as_deref()
        .and_then(|version| version.split('.').next())
        .and_then(|major| major.parse::<u32>().ok());
    if major.is_some_and(|major| major < OLDEST) {
        return Err(Error::Server("this Jellyfin server is too old".into()));
    }
    found.url = base.as_str().trim_end_matches('/').to_owned();
    Ok(found)
}

/// Signs in with a name and a password. [`Error::Unauthorized`] means the
/// server does not know that pair.
pub async fn sign_in(
    http: &girens_model::http::Client,
    client: &ClientInfo,
    url: &str,
    name: &str,
    password: &str,
) -> Result<SignedIn> {
    let base = client::base_url(url)?;
    let request = client::request(http, client, None, Method::POST, &base, "/Users/AuthenticateByName")
        .json(&json!({ "Username": name, "Pw": password }));
    let answer: Answer = client::send(request).await?;
    Ok(answer.into())
}

/// Whether the server lets people sign in with a code.
pub async fn quick_connect_enabled(http: &girens_model::http::Client, client: &ClientInfo, url: &str) -> bool {
    let Ok(base) = client::base_url(url) else {
        return false;
    };
    let request = client::request(http, client, None, Method::GET, &base, "/QuickConnect/Enabled");
    client::send::<bool>(request).await.unwrap_or(false)
}

impl QuickConnect {
    /// Asks the server for a code to show.
    pub async fn start(http: &girens_model::http::Client, client: &ClientInfo, url: &str) -> Result<Self> {
        let base = client::base_url(url)?;
        let request =
            client::request(http, client, None, Method::POST, &base, "/QuickConnect/Initiate");
        let state: QuickState = client::send(request).await?;
        Ok(QuickConnect {
            code: state.code,
            secret: state.secret,
            base,
        })
    }

    /// Signs in when the code was approved; `None` while it waits for that.
    /// An error means the code is no longer good: start again.
    pub async fn check(&self, http: &girens_model::http::Client, client: &ClientInfo) -> Result<Option<SignedIn>> {
        let path = format!(
            "/QuickConnect/Connect?secret={}",
            url::form_urlencoded::byte_serialize(self.secret.as_bytes()).collect::<String>()
        );
        let request = client::request(http, client, None, Method::GET, &self.base, &path);
        let state: QuickState = client::send(request).await?;
        if !state.authenticated {
            return Ok(None);
        }
        let request = client::request(
            http,
            client,
            None,
            Method::POST,
            &self.base,
            "/Users/AuthenticateWithQuickConnect",
        )
        .json(&json!({ "Secret": self.secret }));
        let answer: Answer = client::send(request).await?;
        Ok(Some(answer.into()))
    }
}

/// Ends the session of `token` on the server.
pub async fn sign_out(http: &girens_model::http::Client, client: &ClientInfo, url: &str, token: &str) -> Result<()> {
    let base = client::base_url(url)?;
    let request =
        client::request(http, client, Some(token), Method::POST, &base, "/Sessions/Logout");
    client::send::<serde::de::IgnoredAny>(request).await.map(drop)
}
