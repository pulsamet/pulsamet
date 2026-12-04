ALTER TABLE events ADD COLUMN IF NOT EXISTS from_server Bool DEFAULT false AFTER props
