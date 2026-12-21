-- M1: users, sessions and settings (docs/04-data-model.md §2).

CREATE TABLE user (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,  -- id 1 is the owner; ids are never reused
  email            TEXT COLLATE NOCASE,                -- name for local sign-in; never used to match accounts
  username         TEXT,                               -- display name
  password_hash    TEXT,                               -- argon2id; NULL = no local sign-in
  user_type        INTEGER NOT NULL,                   -- Seerr UserType, plus 6 = OIDC
  permissions      INTEGER NOT NULL DEFAULT 0,
  jellyfin_user_id TEXT,
  jellyfin_username TEXT,
  oidc_issuer      TEXT,
  oidc_subject     TEXT,
  locale           TEXT NOT NULL DEFAULT '',
  discover_region  TEXT NOT NULL DEFAULT '',
  created_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ')),
  updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ'))
) STRICT;
CREATE UNIQUE INDEX user_email    ON user(email)            WHERE email IS NOT NULL;
CREATE UNIQUE INDEX user_jellyfin ON user(jellyfin_user_id) WHERE jellyfin_user_id IS NOT NULL;
CREATE UNIQUE INDEX user_oidc     ON user(oidc_issuer, oidc_subject) WHERE oidc_subject IS NOT NULL;

CREATE TABLE session (
  id         TEXT PRIMARY KEY,   -- HMAC of the cookie's token, so a backup holds no usable session
  user_id    INTEGER NOT NULL REFERENCES user(id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL,   -- unix seconds
  created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX session_user    ON session(user_id);
CREATE INDEX session_expires ON session(expires_at);

CREATE TABLE settings (
  section    TEXT PRIMARY KEY,   -- main | login | lidarr | internal
  value      TEXT NOT NULL,      -- JSON; values from environment variables are never stored
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ'))
) STRICT;
