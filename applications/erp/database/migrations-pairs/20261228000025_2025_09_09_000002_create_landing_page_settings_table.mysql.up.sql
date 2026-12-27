-- Generated from packages/workdo/LandingPage/src/Database/Migrations/2025_09_09_000002_create_landing_page_settings_table.php
CREATE TABLE IF NOT EXISTS `landing_page_settings` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `company_name` VARCHAR(255) NULL,
    `contact_email` VARCHAR(255) NULL,
    `contact_phone` VARCHAR(255) NULL,
    `contact_address` TEXT NULL,
    `config_sections` JSON NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL
);
