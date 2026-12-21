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

/// An artist of a chart. Last.fm has no usable pictures and no Deezer ids, so
/// the MusicBrainz id, where it has one, is all that identifies it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    pub mbid: Option<String>,
}

/// One entry comes as an object instead of a list, none as an empty string.
fn list(value: &Value) -> Vec<&Value> {
    match value {
        Value::Array(items) => items.iter().collect(),
        Value::Object(_) => vec![value],
        _ => vec![],
    }
}

fn named(artists: &Value) -> Vec<Named> {
    let artists = list(&artists["artist"]);
    let named = artists.into_iter().filter_map(|artist| {
        let name = artist["name"].as_str()?.trim();
        let mbid = artist["mbid"].as_str().filter(|mbid| !mbid.is_empty());
        Some(Named {
            name: name.to_owned(),
            mbid: mbid.map(ToOwned::to_owned),
        })
    });
    named.filter(|artist| !artist.name.is_empty()).collect()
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

    async fn chart(&self, api_key: &str, method: &str, extra: &[(&str, &str)]) -> Result<Value> {
        let mut query = vec![
            ("method", method),
            ("format", "json"),
            ("api_key", api_key),
            ("limit", "100"),
        ];
        query.extend_from_slice(extra);
        self.0.get("", &query).await
    }

    /// What people listen to most, everywhere.
    pub async fn top_artists(&self, api_key: &str) -> Result<Vec<Named>> {
        let body = self.chart(api_key, "chart.gettopartists", &[]).await?;
        Ok(named(&body["artists"]))
    }

    /// The tags people use most.
    pub async fn top_tags(&self, api_key: &str) -> Result<Vec<String>> {
        let body = self.chart(api_key, "chart.gettoptags", &[]).await?;
        let tags = list(&body["tags"]["tag"]);
        let names = tags.into_iter().filter_map(|tag| tag["name"].as_str());
        Ok(names
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect())
    }

    pub async fn tag_artists(&self, api_key: &str, tag: &str) -> Result<Vec<Named>> {
        let body = self
            .chart(api_key, "tag.gettopartists", &[("tag", tag)])
            .await?;
        Ok(named(&body["topartists"]))
    }
}

/// The text ends with a link to Last.fm and a licence note.
fn biography(content: &str) -> String {
    let text = content.split("<a href=").next().unwrap_or_default();
    text.trim().to_owned()
}
