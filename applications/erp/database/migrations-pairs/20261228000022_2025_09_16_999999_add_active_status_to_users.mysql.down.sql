-- Reverse of 20261228000022_2025_09_16_999999_add_active_status_to_users
ALTER TABLE `users` DROP COLUMN `active_status`;
ALTER TABLE `users` DROP COLUMN `last_seen_at`;
