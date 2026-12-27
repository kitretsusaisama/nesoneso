-- Reverse of 20261228000037_2025_09_16_999999_add_active_status_to_users
ALTER TABLE users DROP COLUMN IF EXISTS active_status;
ALTER TABLE users DROP COLUMN IF EXISTS last_seen_at;
