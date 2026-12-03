ALTER TABLE events ADD COLUMN IF NOT EXISTS browser_version LowCardinality(String) AFTER browser
