-- Generated from database/migrations/2025_09_16_112929_create_ch_favorites_table.php
CREATE TABLE IF NOT EXISTS `ch_favorites` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `user_id` BIGINT NOT NULL,
    `favorite_id` BIGINT NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL
);
