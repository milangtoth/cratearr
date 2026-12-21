//! MusicBrainz ids by exact Deezer or Apple Music id, from Wikidata.
//! Only for requests: the query service is too slow to browse with.

use cratearr_core::http::Guard;
use reqwest::{Client, Url};
use serde_json::Value;

use crate::{MusicId, Result, api::Api, is_uuid};

pub const URL: &str = "https://query.wikidata.org/";

pub struct Wikidata(Api);

impl Wikidata {
    pub fn new(http: Client, base: Url) -> Self {
        Self(Api::new("Wikidata", http, base, Guard::new(5, 1.0), |_| {
            Ok(())
        }))
    }

    pub async fn artist(&self, id: &MusicId) -> Result<Vec<String>> {
        match id {
            MusicId::Mbid(mbid) => Ok(vec![mbid.clone()]),
            MusicId::Deezer(id) => self.ask("P2722", *id, "P434").await,
            MusicId::Apple(id) => self.ask("P2850", *id, "P434").await,
        }
    }

    /// Release groups
    pub async fn album(&self, id: &MusicId) -> Result<Vec<String>> {
        match id {
            MusicId::Mbid(mbid) => Ok(vec![mbid.clone()]),
            MusicId::Deezer(id) => self.ask("P2723", *id, "P436").await,
            MusicId::Apple(id) => self.ask("P2281", *id, "P436").await,
        }
    }

    async fn ask(&self, property: &str, id: u64, wanted: &str) -> Result<Vec<String>> {
        let query = format!(
            "SELECT DISTINCT ?mbid WHERE {{ ?item wdt:{property} \"{id}\"; wdt:{wanted} ?mbid. }}"
        );
        let query = [("query", query.as_str()), ("format", "json")];
        let answer: Value = self.0.get("sparql", &query).await?;
        let rows = answer["results"]["bindings"].as_array();
        let mbids = rows.into_iter().flatten();
        Ok(mbids
            .filter_map(|row| row["mbid"]["value"].as_str())
            .filter(|mbid| is_uuid(mbid))
            .map(str::to_ascii_lowercase)
            .collect())
    }
}
