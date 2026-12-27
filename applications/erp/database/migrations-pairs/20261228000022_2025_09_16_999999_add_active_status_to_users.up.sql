-- Generated from database/migrations/2025_09_16_999999_add_active_status_to_users.php
ALTER TABLE users ADD COLUMN IF NOT EXISTS active_status BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE users ADD COLUMN IF NOT EXISTS last_seen_at TIMESTAMP(0) WITHOUT TIME ZONE;
