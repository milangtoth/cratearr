//! The API end to end, with fake Lidarr, Jellyfin and OIDC servers.

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use cratearr_core::Permission;
use http_body_util::BodyExt;
use openidconnect::{
    Audience, EmptyAdditionalClaims, EndUserEmail, IssuerUrl, Nonce, StandardClaims,
    SubjectIdentifier,
    core::{CoreHmacKey, CoreIdToken, CoreIdTokenClaims, CoreJwsSigningAlgorithm},
};
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration, time::SystemTime};
use tempfile::TempDir;
use tower::ServiceExt;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_partial_json, header as has_header, method, path},
};

use crate::{
    AppState, app,
    catalog::Providers,
    config::{Config, EnvLidarr, EnvNtfy, EnvSettings, FallbackEnv},
};

mod discover;
mod music;
mod requests;

const LIDARR_KEY: &str = "lidarr-secret-key";
const PASSWORD: &str = "correct horse battery";

struct Server {
    dir: TempDir,
    env: EnvSettings,
    fallback: FallbackEnv,
    /// Where the fake metadata providers are
    providers: String,
    state: AppState,
}

struct Answer {
    status: StatusCode,
    body: String,
    location: String,
    cookies: Vec<String>,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("not JSON: {}", self.body))
    }

    /// The first cookie, ready to send back.
    fn cookie(&self) -> String {
        let cookie = self.cookies.first().expect("a cookie was set");
        cookie.split(';').next().unwrap().to_owned()
    }
}

impl Server {
    async fn start(env: EnvSettings) -> Self {
        // Nothing listens there, so no test reaches the internet.
        Self::start_with(env, "http://127.0.0.1:1").await
    }

    async fn start_with(env: EnvSettings, providers: &str) -> Self {
        Self::start_full(env, FallbackEnv::default(), providers).await
    }

    async fn start_full(env: EnvSettings, fallback: FallbackEnv, providers: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let state = Self::state(&dir, &env, &fallback, providers).await;
        Self {
            dir,
            env,
            fallback,
            providers: providers.to_owned(),
            state,
        }
    }

    async fn state(
        dir: &TempDir,
        env: &EnvSettings,
        fallback: &FallbackEnv,
        providers: &str,
    ) -> AppState {
        let config = Config {
            data_dir: dir.path().into(),
            listen: ([127, 0, 0, 1], 0).into(),
            log_json: false,
            trust_proxy: false,
            env: env.clone(),
            fallback: fallback.clone(),
        };
        let url = |name: &str| format!("{providers}/{name}/").parse().unwrap();
        let providers = Providers {
            deezer: url("deezer"),
            itunes: url("itunes"),
            lastfm: url("lastfm"),
            wikidata: url("wikidata"),
        };
        AppState::new(&config, providers).await.unwrap()
    }

    /// A server that is set up. Returns the owner's cookie.
    async fn ready(env: EnvSettings) -> (Self, String) {
        Self::start(env).await.set_up().await
    }

    async fn set_up(self) -> (Self, String) {
        let server = self;
        let owner = json!({"email": "owner@example.com", "password": PASSWORD});
        let answer = server.post("/setup/owner", "", owner).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        let cookie = answer.cookie();
        let answer = server
            .post("/settings/initialize", &cookie, json!({}))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        (server, cookie)
    }

    async fn restart(&mut self) {
        self.state.db.close().await;
        self.state = Self::state(&self.dir, &self.env, &self.fallback, &self.providers).await;
    }

    async fn send(&self, request: Request<Body>) -> Answer {
        let response = app(self.state.clone()).oneshot(request).await.unwrap();
        let headers = response.headers().clone();
        let text = |value: &header::HeaderValue| value.to_str().unwrap().to_owned();
        Answer {
            status: response.status(),
            location: headers.get(header::LOCATION).map(text).unwrap_or_default(),
            cookies: headers
                .get_all(header::SET_COOKIE)
                .iter()
                .map(text)
                .collect(),
            body: {
                let bytes = response.into_body().collect().await.unwrap().to_bytes();
                String::from_utf8(bytes.to_vec()).unwrap()
            },
        }
    }

    async fn call(&self, method: Method, path: &str, cookie: &str, body: Value) -> Answer {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        self.send(request).await
    }

    async fn get(&self, path: &str, cookie: &str) -> Answer {
        self.call(Method::GET, path, cookie, Value::Null).await
    }

    async fn post(&self, path: &str, cookie: &str, body: Value) -> Answer {
        self.call(Method::POST, path, cookie, body).await
    }

    async fn local_login(&self, email: &str, password: &str) -> Answer {
        let body = json!({"email": email, "password": password});
        self.post("/auth/local", "", body).await
    }

    /// Creates a local user with these permissions. Returns their id and cookie.
    async fn user(&self, owner: &str, name: &str, permissions: u32) -> (i64, String) {
        let body = json!({"username": name, "password": PASSWORD});
        let id = self.post("/user", owner, body).await.json()["id"]
            .as_i64()
            .unwrap();
        let body = json!({"permissions": permissions});
        let path = format!("/user/{id}/settings/permissions");
        assert_eq!(self.post(&path, owner, body).await.status, StatusCode::OK);
        (id, self.local_login(name, PASSWORD).await.cookie())
    }
}

// Probes --------------------------------------------------------------------

#[tokio::test]
async fn probes_and_public_endpoints_need_no_sign_in() {
    let server = Server::start(EnvSettings::default()).await;
    let probe = |path| server.send(Request::get(path).body(Body::empty()).unwrap());
    assert_eq!(probe("/healthz").await.body, "ok");
    assert!(
        probe("/version")
            .await
            .body
            .contains(crate::routes::VERSION)
    );
    let status = server.get("/status", "").await.json();
    assert_eq!(status["restartRequired"], false);
    let public = server.get("/settings/public", "").await.json();
    assert_eq!(public["initialized"], false);
    assert_eq!(public["ownerCreated"], false);
    assert_eq!(server.get("/nope", "").await.status, StatusCode::NOT_FOUND);
}

// Setup and sessions --------------------------------------------------------

#[tokio::test]
async fn setup_creates_one_owner_and_then_closes() {
    let (server, cookie) = Server::ready(EnvSettings::default()).await;
    let me = server.get("/auth/me", &cookie).await.json();
    assert_eq!(me["id"], 1);
    assert_eq!(me["permissions"], Permission::Admin.bits());
    assert!(me.get("passwordHash").is_none());

    let second = json!({"email": "thief@example.com", "password": PASSWORD});
    let answer = server.post("/setup/owner", "", second).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    let answer = server.post("/settings/initialize", "", json!({})).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);

    let hash: String = sqlx::query_scalar("SELECT password_hash FROM user")
        .fetch_one(&server.state.db)
        .await
        .unwrap();
    assert!(hash.starts_with("$argon2id$"));
}

#[tokio::test]
async fn sessions_survive_a_restart_and_end_on_sign_out() {
    let (mut server, cookie) = Server::ready(EnvSettings::default()).await;
    server.restart().await;
    assert_eq!(server.get("/auth/me", &cookie).await.status, StatusCode::OK);

    let stored: String = sqlx::query_scalar("SELECT id FROM session")
        .fetch_one(&server.state.db)
        .await
        .unwrap();
    assert!(
        !cookie.contains(&stored),
        "the database must not hold the token"
    );

    server.post("/auth/logout", &cookie, json!({})).await;
    let answer = server.get("/auth/me", &cookie).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn old_sessions_expire_and_used_ones_are_renewed() {
    let (server, cookie) = Server::ready(EnvSettings::default()).await;
    let expire_in = async |seconds: i64| {
        sqlx::query("UPDATE session SET expires_at = unixepoch() + ?")
            .bind(seconds)
            .execute(&server.state.db)
            .await
            .unwrap();
        server.get("/auth/me", &cookie).await
    };
    let renewed = expire_in(60).await;
    assert_eq!(renewed.status, StatusCode::OK);
    assert_eq!(renewed.cookie(), cookie);
    assert!(server.get("/auth/me", &cookie).await.cookies.is_empty());
    assert_eq!(expire_in(-1).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn cookies_are_protected() {
    let (server, _) = Server::ready(EnvSettings::default()).await;
    let login = |proto: &'static str| {
        let body = json!({"email": "OWNER@example.com", "password": PASSWORD});
        let request = Request::post("/api/v1/auth/local")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-forwarded-proto", proto)
            .body(Body::from(body.to_string()));
        server.send(request.unwrap())
    };
    let http = login("http").await.cookies.remove(0);
    assert!(http.contains("HttpOnly") && http.contains("SameSite=Lax"));
    assert!(!http.contains("Secure"));
    assert!(login("https").await.cookies[0].contains("Secure"));
}

#[tokio::test]
async fn writes_from_other_sites_are_blocked() {
    let (server, cookie) = Server::ready(EnvSettings::default()).await;
    let logout = |name: &'static str, value: &'static str| {
        let request = Request::post("/api/v1/auth/logout")
            .header(header::HOST, "music.example.com")
            .header(header::COOKIE, &cookie)
            .header(name, value)
            .body(Body::empty());
        server.send(request.unwrap())
    };
    for (name, value) in [
        ("sec-fetch-site", "cross-site"),
        ("sec-fetch-site", "same-site"),
        ("origin", "https://evil.example.com"),
        ("origin", "null"),
    ] {
        assert_eq!(
            logout(name, value).await.status,
            StatusCode::FORBIDDEN,
            "{value}"
        );
    }
    let answer = logout("origin", "https://music.example.com").await;
    assert_eq!(answer.status, StatusCode::OK);
}

#[tokio::test]
async fn api_key_acts_as_the_owner_or_a_chosen_user() {
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    let (id, _) = server.user(&owner, "ann", 0).await;
    let key = server.get("/settings/main", &owner).await.json()["apiKey"]
        .as_str()
        .unwrap()
        .to_owned();
    let me = |key: &str, user: &str| {
        let request = Request::get("/api/v1/auth/me")
            .header("x-api-key", key)
            .header("x-api-user", user)
            .body(Body::empty());
        server.send(request.unwrap())
    };
    assert_eq!(me(&key, "1").await.json()["id"], 1);
    assert_eq!(me(&key, &id.to_string()).await.json()["id"], id);
    assert_eq!(me(&key, "999").await.status, StatusCode::FORBIDDEN);
    assert_eq!(me("wrong", "1").await.status, StatusCode::FORBIDDEN);
    assert_eq!(me("", "1").await.status, StatusCode::FORBIDDEN);
}

// Password sign-in ----------------------------------------------------------

#[tokio::test]
async fn password_sign_in_gives_nothing_away_and_is_limited() {
    let (server, _) = Server::ready(EnvSettings::default()).await;
    let wrong = server.local_login("owner@example.com", "wrong").await;
    let unknown = server.local_login("nobody@example.com", "wrong").await;
    assert_eq!(wrong.status, StatusCode::FORBIDDEN);
    assert_eq!(wrong.body, unknown.body);

    let mut last = wrong.status;
    for _ in 0..10 {
        last = server
            .local_login("owner@example.com", "wrong")
            .await
            .status;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn owner_can_sign_in_with_a_password_even_when_it_is_off() {
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    server.user(&owner, "ann", 0).await;
    server
        .post("/settings/main", &owner, json!({"localLogin": false}))
        .await;
    let status = server.local_login("ann", PASSWORD).await.status;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let status = server
        .local_login("owner@example.com", PASSWORD)
        .await
        .status;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn changing_a_password_needs_the_old_one_and_ends_other_sessions() {
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    let change = |current: &str| {
        let body = json!({"currentPassword": current, "newPassword": "another password"});
        server.post("/user/1/settings/password", &owner, body)
    };
    assert_eq!(change("wrong").await.status, StatusCode::FORBIDDEN);
    let changed = change(PASSWORD).await;
    assert_eq!(changed.status, StatusCode::NO_CONTENT);
    assert_eq!(
        server.get("/auth/me", &owner).await.status,
        StatusCode::FORBIDDEN
    );
    let status = server.get("/auth/me", &changed.cookie()).await.status;
    assert_eq!(status, StatusCode::OK);
}

// Users and permissions -----------------------------------------------------

#[tokio::test]
async fn settings_and_users_are_closed_to_others() {
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    let (_, manager) = server
        .user(&owner, "max", Permission::ManageUsers.bits())
        .await;
    let (_, user) = server.user(&owner, "ann", Permission::Request.bits()).await;
    let settings = [
        (Method::GET, "/settings/main"),
        (Method::POST, "/settings/main"),
        (Method::POST, "/settings/main/regenerate"),
        (Method::GET, "/settings/login"),
        (Method::POST, "/settings/login"),
        (Method::POST, "/settings/login/test"),
        (Method::GET, "/settings/lidarr"),
        (Method::POST, "/settings/lidarr"),
        (Method::POST, "/settings/lidarr/test"),
        (Method::PUT, "/settings/lidarr/1"),
        (Method::DELETE, "/settings/lidarr/1"),
        (Method::POST, "/settings/initialize"),
    ];
    for (method, path) in settings {
        for cookie in ["", &user, &manager] {
            let answer = server.call(method.clone(), path, cookie, json!({})).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {path}");
        }
    }
    for path in [
        "/user",
        "/user/1/settings/main",
        "/user/1/settings/permissions",
    ] {
        let status = server.get(path, &user).await.status;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
    let public = server.get("/user/1", &user).await.body;
    assert!(!public.contains("example.com"), "{public}");
    assert_eq!(
        server.get("/user", &manager).await.json()["pageInfo"]["results"],
        3
    );
}

#[tokio::test]
async fn only_the_owner_controls_admins() {
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    let admin = Permission::Admin.bits();
    let (admin_id, admin_cookie) = server.user(&owner, "adam", admin).await;
    let (other_id, _) = server.user(&owner, "eve", admin).await;
    let (user_id, _) = server.user(&owner, "ann", 0).await;

    let grant = async |id: i64, permissions: u32| {
        let path = format!("/user/{id}/settings/permissions");
        let body = json!({"permissions": permissions});
        server.post(&path, &admin_cookie, body).await.status
    };
    assert_eq!(grant(user_id, admin).await, StatusCode::FORBIDDEN);
    assert_eq!(grant(other_id, 0).await, StatusCode::FORBIDDEN);
    assert_eq!(
        grant(admin_id, 0).await,
        StatusCode::FORBIDDEN,
        "own permissions"
    );
    assert_eq!(grant(1, 0).await, StatusCode::FORBIDDEN);
    assert_eq!(
        grant(user_id, Permission::Request.bits()).await,
        StatusCode::OK
    );

    // All or nothing
    let body = json!({"ids": [user_id, other_id], "permissions": 0});
    let answer = server.call(Method::PUT, "/user", &admin_cookie, body).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    let unchanged = server.get(&format!("/user/{user_id}"), &owner).await.json();
    assert_eq!(unchanged["permissions"], Permission::Request.bits());

    let steal = json!({"newPassword": "taken over"});
    let answer = server
        .post("/user/1/settings/password", &admin_cookie, steal)
        .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);

    let delete = async |id: i64, cookie: &str| {
        let path = format!("/user/{id}");
        let answer = server
            .call(Method::DELETE, &path, cookie, Value::Null)
            .await;
        answer.status
    };
    assert_eq!(delete(other_id, &admin_cookie).await, StatusCode::FORBIDDEN);
    assert_eq!(delete(1, &owner).await, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(delete(admin_id, &owner).await, StatusCode::OK);
    let status = server.get("/auth/me", &admin_cookie).await.status;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "deleting a user ends their sessions"
    );
}

#[tokio::test]
async fn users_can_be_searched_sorted_and_not_duplicated() {
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    for name in ["ann", "bob", "Bea"] {
        server.user(&owner, name, 0).await;
    }
    let names = async |query: &str| {
        let list = server.get(&format!("/user?{query}"), &owner).await.json();
        let users = list["results"].as_array().unwrap().clone();
        let names: Vec<_> = users
            .iter()
            .map(|user| user["displayName"].clone())
            .collect();
        json!(names)
    };
    let sorted = names("sort=displayname&sortDirection=desc").await;
    assert_eq!(sorted, json!(["owner", "bob", "Bea", "ann"]));
    assert_eq!(names("q=B&sort=created").await, json!(["bob", "Bea"]));
    assert_eq!(names("take=1&skip=1").await, json!(["ann"]));

    let twice = json!({"email": "ANN", "password": PASSWORD});
    assert_eq!(
        server.post("/user", &owner, twice).await.status,
        StatusCode::CONFLICT
    );
}

// Settings and Lidarr -------------------------------------------------------

async fn fake_lidarr() -> MockServer {
    let server = MockServer::start().await;
    let answers = [
        (
            "system/status",
            json!({"appName": "Lidarr", "version": "3.1.6"}),
        ),
        ("qualityprofile", json!([{"id": 1, "name": "Lossless"}])),
        ("metadataprofile", json!([{"id": 2, "name": "Standard"}])),
        ("rootfolder", json!([{"id": 3, "path": "/music"}])),
        ("tag", json!([])),
    ];
    for (name, body) in answers {
        Mock::given(path(format!("/api/v1/{name}")))
            .and(has_header("X-Api-Key", LIDARR_KEY))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&server)
            .await;
    }
    Mock::given(path("/api/v1/system/status"))
        .respond_with(ResponseTemplate::new(401))
        .with_priority(10)
        .mount(&server)
        .await;
    server
}

fn lidarr_form(lidarr: &MockServer, key: &str) -> Value {
    json!({
        "name": "Main", "hostname": lidarr.address().ip().to_string(),
        "port": lidarr.address().port(), "apiKey": key, "isDefault": true,
        "activeDirectory": "/music",
    })
}

#[tokio::test]
async fn lidarr_key_is_used_but_never_returned() {
    let lidarr = fake_lidarr().await;
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    let mut form = lidarr_form(&lidarr, LIDARR_KEY);

    let test = server
        .post("/settings/lidarr/test", &owner, form.clone())
        .await;
    assert_eq!(test.json()["version"], "3.1.6");
    assert_eq!(test.json()["profiles"][0]["name"], "Lossless");
    assert_eq!(test.json()["metadataProfiles"][0]["name"], "Standard");
    let wrong = lidarr_form(&lidarr, "wrong");
    let wrong = server.post("/settings/lidarr/test", &owner, wrong).await;
    assert_eq!(wrong.status, StatusCode::BAD_REQUEST);
    assert!(wrong.body.contains("API key"));

    let saved = server.post("/settings/lidarr", &owner, form.clone()).await;
    assert_eq!(saved.status, StatusCode::CREATED);
    let id = saved.json()["id"].clone();

    // Editing without typing the key again keeps it
    form["apiKey"] = json!("");
    form["name"] = json!("Renamed");
    let edited = server
        .call(
            Method::PUT,
            &format!("/settings/lidarr/{id}"),
            &owner,
            form.clone(),
        )
        .await;
    assert_eq!(edited.json()["name"], "Renamed");
    form["id"] = id;
    let again = server
        .post("/settings/lidarr/test", &owner, form.clone())
        .await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);

    // but not for another address, which could be someone's trap
    form["hostname"] = json!("evil.example.com");
    let moved = server.post("/settings/lidarr/test", &owner, form).await;
    assert_eq!(moved.status, StatusCode::BAD_REQUEST);

    let list = server.get("/settings/lidarr", &owner).await;
    let public = server.get("/settings/public", "").await;
    for answer in [&test, &saved, &edited, &again, &list, &public] {
        assert!(!answer.body.contains(LIDARR_KEY), "{}", answer.body);
    }
}

#[tokio::test]
async fn environment_wins_locks_the_field_and_is_not_stored() {
    let lidarr = fake_lidarr().await;
    let env = EnvSettings {
        application_url: Some("https://music.example.com".into()),
        jellyfin_url: Some("http://jellyfin:8096".into()),
        lidarr: Some(EnvLidarr {
            url: lidarr.uri().parse().unwrap(),
            api_key: LIDARR_KEY.into(),
        }),
        ..EnvSettings::default()
    };
    let (mut server, owner) = Server::ready(env).await;

    let main = server.get("/settings/main", &owner).await.json();
    assert_eq!(main["applicationUrl"], "https://music.example.com");
    assert_eq!(main["locked"], json!(["applicationUrl"]));
    let change = json!({"applicationUrl": "https://other.example.com"});
    let status = server.post("/settings/main", &owner, change).await.status;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let change = json!({"jellyfinUrl": "http://evil"});
    let status = server.post("/settings/login", &owner, change).await.status;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let list = server.get("/settings/lidarr", &owner).await;
    assert_eq!(list.json()[0]["locked"], true);
    let mut form = list.json()[0].clone();
    let test = server
        .post("/settings/lidarr/test", &owner, form.clone())
        .await;
    assert_eq!(test.json()["version"], "3.1.6", "{}", test.body);
    // Its options can still be changed, its address cannot
    form["activeDirectory"] = json!("/music");
    let saved = server
        .call(Method::PUT, "/settings/lidarr/0", &owner, form.clone())
        .await;
    assert_eq!(saved.json()["activeDirectory"], "/music", "{}", saved.body);
    form["hostname"] = json!("evil");
    let moved = server
        .call(Method::PUT, "/settings/lidarr/0", &owner, form)
        .await;
    assert_eq!(moved.status, StatusCode::BAD_REQUEST);
    for answer in [&list, &test, &saved] {
        assert!(!answer.body.contains(LIDARR_KEY));
    }

    server
        .post("/settings/main", &owner, json!({"locale": "da"}))
        .await;
    let stored: Vec<String> = sqlx::query_scalar("SELECT value FROM settings")
        .fetch_all(&server.state.db)
        .await
        .unwrap();
    let stored = stored.join("\n");
    assert!(stored.contains("\"da\""));
    for secret in [LIDARR_KEY, "music.example.com", "jellyfin:8096"] {
        assert!(!stored.contains(secret), "{secret} was stored");
    }

    server.env = EnvSettings::default();
    server.restart().await;
    let list = server.get("/settings/lidarr", &owner).await.json();
    assert_eq!(list, json!([]));
}

#[tokio::test]
async fn invalid_settings_are_refused() {
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    let admin = Permission::Admin.bits();
    for body in [
        json!({"defaultPermissions": admin}),
        json!({"applicationUrl": "javascript:alert(1)"}),
        json!({"hideAvailable": "maybe"}),
    ] {
        let answer = server.post("/settings/main", &owner, body.clone()).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{body}");
    }
    for hostname in ["", "a/b", "user@host", "a b"] {
        let body = json!({"name": "x", "hostname": hostname, "port": 8686, "apiKey": "k"});
        let answer = server.post("/settings/lidarr", &owner, body).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{hostname:?}");
    }
}

// Jellyfin ------------------------------------------------------------------

async fn fake_jellyfin() -> MockServer {
    let server = MockServer::start().await;
    let login = json!({"User": {"Id": "abc", "Name": "Ann"}, "AccessToken": "jf-token"});
    Mock::given(path("/Users/AuthenticateByName"))
        .and(body_partial_json(
            json!({"Username": "ann", "Pw": "secret"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(login))
        .mount(&server)
        .await;
    Mock::given(path("/Users/AuthenticateByName"))
        .respond_with(ResponseTemplate::new(401))
        .with_priority(10)
        .mount(&server)
        .await;
    Mock::given(path("/Sessions/Logout"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    server
}

fn jellyfin_env(url: String) -> EnvSettings {
    EnvSettings {
        jellyfin_url: Some(url),
        ..EnvSettings::default()
    }
}

#[tokio::test]
async fn jellyfin_users_can_sign_in() {
    let jellyfin = fake_jellyfin().await;
    let (server, owner) = Server::ready(jellyfin_env(jellyfin.uri())).await;
    let login = |password: &str| {
        let body = json!({"username": "ann", "password": password});
        server.post("/auth/jellyfin", "", body)
    };
    let wrong = login("wrong").await;
    assert_eq!(wrong.status, StatusCode::FORBIDDEN);
    assert_eq!(wrong.json()["message"], "INVALID_CREDENTIALS");

    server
        .post("/settings/main", &owner, json!({"newPlexLogin": false}))
        .await;
    assert_eq!(
        login("secret").await.json()["message"],
        "NEW_USERS_DISABLED"
    );
    server
        .post("/settings/main", &owner, json!({"newPlexLogin": true}))
        .await;

    let first = login("secret").await.json();
    assert_eq!(first["displayName"], "Ann");
    assert_eq!(first["permissions"], Permission::Request.bits());
    assert_eq!(login("secret").await.json()["id"], first["id"]);

    // The session at Jellyfin is closed again
    let closed = async || {
        let requests = jellyfin.received_requests().await.unwrap();
        requests.iter().any(|request| {
            let auth = request.headers.get("authorization");
            request.url.path() == "/Sessions/Logout"
                && auth.is_some_and(|value| value.to_str().unwrap().contains("jf-token"))
        })
    };
    for _ in 0..50 {
        if closed().await {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(closed().await);
}

#[tokio::test]
async fn jellyfin_cannot_make_the_first_user_and_may_be_down() {
    let jellyfin = fake_jellyfin().await;
    let server = Server::start(jellyfin_env(jellyfin.uri())).await;
    let body = json!({"username": "ann", "password": "secret"});
    let answer = server.post("/auth/jellyfin", "", body.clone()).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    assert!(!server.state.has_owner().await.unwrap());

    // Port 1 refuses connections
    let (server, _) = Server::ready(jellyfin_env("http://127.0.0.1:1".into())).await;
    let answer = server.post("/auth/jellyfin", "", body).await;
    assert_eq!(answer.json()["message"], "CONNECTION_ERROR");
    let status = server
        .local_login("owner@example.com", PASSWORD)
        .await
        .status;
    assert_eq!(status, StatusCode::OK);
}

// OIDC ----------------------------------------------------------------------

async fn fake_oidc() -> (MockServer, EnvSettings) {
    let server = MockServer::start().await;
    let issuer = server.uri();
    let discovery = json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "jwks_uri": format!("{issuer}/keys"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["HS256"],
    });
    for (name, body) in [
        ("/.well-known/openid-configuration", discovery),
        ("/keys", json!({"keys": []})),
    ] {
        Mock::given(path(name))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&server)
            .await;
    }
    let env = EnvSettings {
        application_url: Some("https://music.example.com".into()),
        oidc: Some(crate::config::EnvOidc {
            issuer_url: issuer,
            client_id: "cratearr".into(),
            client_secret: "oidc-secret".into(),
        }),
        ..EnvSettings::default()
    };
    (server, env)
}

fn id_token(issuer: &str, subject: &str, nonce: &str, secret: &str) -> String {
    let now = SystemTime::now();
    let claims = CoreIdTokenClaims::new(
        IssuerUrl::new(issuer.into()).unwrap(),
        vec![Audience::new("cratearr".into())],
        (now + Duration::from_secs(60)).into(),
        now.into(),
        StandardClaims::new(SubjectIdentifier::new(subject.into()))
            .set_email(Some(EndUserEmail::new("owner@example.com".into())))
            .set_email_verified(Some(true)),
        EmptyAdditionalClaims {},
    )
    .set_nonce(Some(Nonce::new(nonce.into())));
    let key = CoreHmacKey::new(secret);
    let algorithm = CoreJwsSigningAlgorithm::HmacSha256;
    CoreIdToken::new(claims, &key, algorithm, None, None)
        .unwrap()
        .to_string()
}

/// Starts a sign-in and prepares the provider's answer. Returns the callback
/// path and the state cookie.
async fn start_oidc(
    server: &Server,
    provider: &MockServer,
    token: impl Fn(&str) -> String,
) -> (String, String) {
    let answer = server.get("/auth/oidc/login", "").await;
    let url: reqwest::Url = answer.location.parse().expect("a redirect to the provider");
    let query: HashMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(query["code_challenge_method"], "S256");
    assert_eq!(
        query["redirect_uri"],
        "https://music.example.com/api/v1/auth/oidc/callback"
    );
    let body = json!({
        "access_token": "at", "token_type": "Bearer", "id_token": token(&query["nonce"]),
    });
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .up_to_n_times(1)
        .mount(provider)
        .await;
    let callback = format!("/auth/oidc/callback?code=c&state={}", query["state"]);
    (callback, answer.cookie())
}

#[tokio::test]
async fn oidc_users_can_sign_in_but_do_not_take_over_accounts() {
    let (provider, env) = fake_oidc().await;
    let (server, _) = Server::ready(env).await;
    let good = |nonce: &str| id_token(&provider.uri(), "sub-1", nonce, "oidc-secret");

    let mut ids = Vec::new();
    for _ in 0..2 {
        let (callback, cookie) = start_oidc(&server, &provider, good).await;
        let answer = server.get(&callback, &cookie).await;
        assert_eq!(answer.location, "/");
        let me = server.get("/auth/me", &answer.cookie()).await.json();
        // The provider claims the owner's email address
        assert_ne!(me["id"], 1);
        assert_eq!(me["email"], Value::Null);
        ids.push(me["id"].clone());

        // The same callback does not work twice
        let answer = server.get(&callback, &cookie).await;
        assert_eq!(answer.location, "/login?error=oidc");
    }
    assert_eq!(ids[0], ids[1]);
}

#[tokio::test]
async fn oidc_sign_in_belongs_to_one_browser() {
    let (provider, env) = fake_oidc().await;
    let (server, _) = Server::ready(env).await;
    let issuer = provider.uri();
    let refused = async |callback: &str, cookie: &str| {
        let answer = server.get(callback, cookie).await;
        assert_eq!(answer.location, "/login?error=oidc");
        assert!(answer.cookies.is_empty());
    };

    let good = |nonce: &str| id_token(&issuer, "sub-1", nonce, "oidc-secret");
    let (callback, cookie) = start_oidc(&server, &provider, good).await;
    refused(&callback, "").await; // another browser
    refused(&callback, &cookie.replace('=', "=x")).await;
}

#[tokio::test]
async fn oidc_rejects_forged_tokens() {
    let (provider, env) = fake_oidc().await;
    let (server, _) = Server::ready(env).await;
    let issuer = provider.uri();
    type Forge<'a> = Box<dyn Fn(&str) -> String + 'a>;
    let forged: [Forge; 3] = [
        Box::new(|_| id_token(&issuer, "sub-1", "other-nonce", "oidc-secret")),
        Box::new(|nonce| id_token(&issuer, "sub-1", nonce, "other-secret")),
        Box::new(|nonce| id_token("https://evil.example.com", "sub-1", nonce, "oidc-secret")),
    ];
    for token in forged {
        let (callback, cookie) = start_oidc(&server, &provider, token).await;
        let answer = server.get(&callback, &cookie).await;
        assert_eq!(answer.location, "/login?error=oidc");
        assert!(answer.cookies.is_empty());
    }
}

#[tokio::test]
async fn oidc_needs_the_application_url() {
    let (provider, mut env) = fake_oidc().await;
    let issuer = provider.uri();
    env.application_url = None;
    env.oidc = None;
    let (server, owner) = Server::ready(env).await;
    let form = json!({
        "oidcIssuerUrl": issuer, "oidcClientId": "cratearr", "oidcClientSecret": "oidc-secret",
    });
    let answer = server.post("/settings/login", &owner, form.clone()).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);

    let url = json!({"applicationUrl": "https://music.example.com"});
    server.post("/settings/main", &owner, url).await;
    let saved = server.post("/settings/login", &owner, form.clone()).await;
    assert_eq!(saved.json()["oidcClientSecretSet"], true);
    assert!(!saved.body.contains("oidc-secret"));
    let public = server.get("/settings/public", "").await.json();
    assert_eq!(public["oidcLogin"], true);

    // Saving again without the secret keeps it, but not for a new issuer
    let mut again = form;
    again["oidcClientSecret"] = json!("");
    let status = server
        .post("/settings/login", &owner, again.clone())
        .await
        .status;
    assert_eq!(status, StatusCode::OK);
    again["oidcIssuerUrl"] = json!("https://evil.example.com");
    let status = server.post("/settings/login", &owner, again).await.status;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
