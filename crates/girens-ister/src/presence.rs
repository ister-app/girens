//! Whether the file of an item is still there.

use girens_model::http::{header, StatusCode};
use girens_model::model::Part;
use girens_model::{Error, Result};

use crate::IsterServer;

impl IsterServer {
    /// Whether the server says that the file `part` is gone. The lists of a
    /// stream do not tell: they are kept, and handed out without the file.
    pub async fn file_is_gone(&self, part: &Part) -> Result<bool> {
        let Some((node, file)) = part.key.rsplit_once("/hls/") else {
            return Ok(false);
        };
        let token = self.access_token(None).await?;
        let answer = self
            .http()
            .head(format!("{node}/mediaFile/{file}/download"))
            .bearer_auth(&token)
            .send()
            .await
            .map_err(Error::from)?;
        // Of a file that is not there it says nothing but that; a server that
        // does not know the question, or the file, tells so in words.
        Ok(answer.status() == StatusCode::NOT_FOUND && !answer.headers().contains_key(header::CONTENT_TYPE))
    }
}
