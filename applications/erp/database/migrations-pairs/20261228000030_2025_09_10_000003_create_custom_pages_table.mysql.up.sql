-- Generated from packages/workdo/LandingPage/src/Database/Migrations/2025_09_10_000003_create_custom_pages_table.php
CREATE TABLE IF NOT EXISTS `custom_pages` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `title` VARCHAR(255) NOT NULL,
    `slug` VARCHAR(255) NOT NULL,
    `content` TEXT NOT NULL,
    `meta_title` VARCHAR(255) NULL,
    `meta_description` TEXT NULL,
    `is_active` TINYINT(1) NOT NULL DEFAULT 1,
    `is_disabled` TINYINT(1) NOT NULL DEFAULT 0,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    UNIQUE KEY `custom_pages_slug_unique` (`slug`)
);
