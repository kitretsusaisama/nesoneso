-- Generated from packages/workdo/LandingPage/src/Database/Migrations/2025_09_09_000002_create_marketplace_settings_table.php
CREATE TABLE IF NOT EXISTS `marketplace_settings` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `title` VARCHAR(255) NOT NULL DEFAULT 'Marketplace',
    `subtitle` TEXT NULL,
    `module` VARCHAR(255) NULL,
    `config_sections` JSON NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL
);
