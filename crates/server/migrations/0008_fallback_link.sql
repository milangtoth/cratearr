-- The address a person gave for the yt-dlp fallback, rebuilt from its ids.
-- Only adds, so 0.5.0 still runs on this schema.
ALTER TABLE download_job ADD COLUMN link TEXT;
