-- M6: Discover. Only adds, so 0.5.0 still runs on this schema.

-- When an album became available (4 or 5), as `YYYY-MM-DDTHH:MM:SSZ`, for
-- "Recently added". NULL until it is known.
ALTER TABLE media ADD COLUMN available_at TEXT;
CREATE INDEX media_available ON media(available_at) WHERE available_at IS NOT NULL;

-- Whatever sets the status, a row that turns available is stamped, and it is
-- stamped again when it comes back after it was deleted. The first scan of a
-- library overwrites the stamp with the dates Lidarr knows.
CREATE TRIGGER media_became_available AFTER UPDATE OF status ON media
WHEN new.media_type = 'album' AND new.status IN (4, 5) AND old.status NOT IN (4, 5)
BEGIN
  UPDATE media SET available_at = strftime('%Y-%m-%dT%H:%M:%SZ') WHERE id = new.id;
END;

-- The sliders of the Discover page. Built-in rows are kept by `type`, which
-- code defines, so sliders that a later version adds appear without a reset.
CREATE TABLE discover_slider (
  id          INTEGER PRIMARY KEY,
  type        INTEGER NOT NULL,
  title       TEXT,                     -- custom sliders only
  data        TEXT,                     -- custom sliders only
  enabled     INTEGER NOT NULL DEFAULT 1,
  position    INTEGER NOT NULL,
  is_built_in INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE UNIQUE INDEX discover_slider_built_in ON discover_slider(type) WHERE is_built_in = 1;

-- Set by the scan that gave the available albums of a server their dates. The
-- cursor row alone does not tell: the polling of recent changes creates it too.
ALTER TABLE sync_cursor ADD COLUMN library_dated INTEGER NOT NULL DEFAULT 0;
