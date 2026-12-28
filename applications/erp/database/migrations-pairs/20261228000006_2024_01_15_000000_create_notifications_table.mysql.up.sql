-- Generated from database/migrations/2024_01_15_000000_create_notifications_table.php
CREATE TABLE IF NOT EXISTS `notifications` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `module` VARCHAR(255) NULL,
    `type` VARCHAR(188) NULL,
    `action` VARCHAR(255) NULL,
    `status` VARCHAR(255) NULL,
    `permissions` VARCHAR(255) NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL
);
