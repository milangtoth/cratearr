//! What the public JSON APIs have in common.

use cratearr_core::http::{self, Guard, Retry};
use reqwest::{Client, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{Error, Result};

pub struct Api {
    name: &'static str,
    http: Client,
    base: Url,
    guard: Guard,
    /// Finds an error inside an answer with status 200.
    check: fn(&Value) -> Result<()>,
}

impl Api {
    /// `base` must end with a slash.
    pub fn new(
        name: &'static str,
        http: Client,
        base: Url,
        guard: Guard,
        check: fn(&Value) -> Result<()>,
    ) -> Self {
        Self {
            name,
            http,
            base,
            guard,
            check,
        }
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> Result<T> {
        self.get_with(path, query, &[]).await
    }

    /// Like `get`, with extra request headers.
    pub async fn get_with<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
        headers: &[(&str, &str)],
    ) -> Result<T> {
        self.guard.acquire().await.map_err(|_| {
            Error::Unavailable(format!(
                "{} is paused after errors or for its rate limit",
                self.name
            ))
        })?;
        let result = self.request(path, query, headers).await;
        self.guard
            .record(!matches!(result, Err(Error::Unavailable(_))));
        serde_json::from_value(result?).map_err(|error| self.failed(&error))
    }

    async fn request(
        &self,
        path: &str,
        query: &[(&str, &str)],
        headers: &[(&str, &str)],
    ) -> Result<Value> {
        let mut url = self.base.join(path).map_err(|error| self.failed(&error))?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        // `without_url`: the address can hold an API key, and errors are logged.
        let mut request = self.http.get(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = http::send(request, Retry::Idempotent)
            .await
            .map_err(|error| self.failed(&error.without_url()))?;
        let status = response.status();
        if status == StatusCode::NOT_FOUND {
            return Err(Error::NotFound);
        }
        let body: Value = match response.json().await {
            Ok(body) => body,
            Err(_) if !status.is_success() => return Err(self.failed(&status)),
            Err(error) => return Err(self.failed(&error.without_url())),
        };
        (self.check)(&body)?;
        if !status.is_success() {
            return Err(self.failed(&status));
        }
        Ok(body)
    }

    fn failed(&self, reason: &dyn std::fmt::Display) -> Error {
        Error::Unavailable(format!("{}: {reason}", self.name))
    }
}
