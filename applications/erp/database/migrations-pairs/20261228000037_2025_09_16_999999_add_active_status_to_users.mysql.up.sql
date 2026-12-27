-- Generated from database/migrations/2025_09_16_999999_add_active_status_to_users.php
ALTER TABLE `users` ADD COLUMN `active_status` TINYINT(1) NOT NULL DEFAULT 0;
ALTER TABLE `users` ADD COLUMN `last_seen_at` TIMESTAMP NULL;
