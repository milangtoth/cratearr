//! Last.fm: an artist's biography and tags. Optional, because it needs an API key.

use cratearr_core::http::Guard;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Error, MusicId, Result, api::Api};

pub const URL: &str = "https://ws.audioscrobbler.com/2.0/";

pub struct LastFm(Api);

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    pub overview: String,
    pub genres: Vec<String>,
}

fn check(body: &Value) -> Result<()> {
    match body["error"].as_u64() {
        None => Ok(()),
        // "The artist you supplied could not be found"
        Some(6) => Err(Error::NotFound),
        Some(code) => Err(Error::Unavailable(format!("Last.fm: error {code}"))),
    }
}

impl LastFm {
    pub fn new(http: Client, base: Url) -> Self {
        Self(Api::new("Last.fm", http, base, Guard::new(5, 5.0), check))
    }

    /// Asks by MusicBrainz id if there is one, else by name.
    pub async fn about(&self, api_key: &str, id: &MusicId, name: &str) -> Result<About> {
        let artist = match id {
            MusicId::Mbid(mbid) => ("mbid", mbid.as_str()),
            _ => ("artist", name),
        };
        let query = [
            ("method", "artist.getinfo"),
            ("format", "json"),
            ("api_key", api_key),
            artist,
        ];
        let body: Value = self.0.get("", &query).await?;
        let artist = &body["artist"];
        // One tag comes as an object instead of a list.
        let tags = match &artist["tags"]["tag"] {
            Value::Array(tags) => tags.clone(),
            tag => vec![tag.clone()],
        };
        let names = tags.iter().filter_map(|tag| tag["name"].as_str());
        Ok(About {
            overview: biography(artist["bio"]["content"].as_str().unwrap_or_default()),
            genres: names.map(ToOwned::to_owned).collect(),
        })
    }
}

/// The text ends with a link to Last.fm and a licence note.
fn biography(content: &str) -> String {
    let text = content.split("<a href=").next().unwrap_or_default();
    text.trim().to_owned()
}
