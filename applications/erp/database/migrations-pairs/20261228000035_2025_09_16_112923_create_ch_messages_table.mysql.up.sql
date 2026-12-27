-- Generated from database/migrations/2025_09_16_112923_create_ch_messages_table.php
CREATE TABLE IF NOT EXISTS `ch_messages` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `from_id` BIGINT NOT NULL,
    `to_id` BIGINT NOT NULL,
    `body` VARCHAR(5000) NULL,
    `attachment` VARCHAR(255) NULL,
    `seen` TINYINT(1) NOT NULL DEFAULT 0,
    `deleted_by_sender` TINYINT(1) NOT NULL DEFAULT 0,
    `deleted_by_receiver` TINYINT(1) NOT NULL DEFAULT 0,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL
);
