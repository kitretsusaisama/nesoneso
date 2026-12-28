-- Generated from database/migrations/2024_02_12_034023_create_notification_template_langs_table.php
CREATE TABLE IF NOT EXISTS `notification_template_langs` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `parent_id` INT NOT NULL DEFAULT 0,
    `lang` VARCHAR(255) NULL,
    `module` VARCHAR(255) NULL,
    `content` TEXT NULL,
    `variables` JSON NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL
);
