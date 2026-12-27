-- Generated from database/migrations/2025_09_02_043357_create_email_template_langs_table.php
CREATE TABLE IF NOT EXISTS `email_template_langs` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `parent_id` INT NOT NULL DEFAULT 0,
    `lang` VARCHAR(255) NULL,
    `subject` VARCHAR(255) NULL,
    `content` TEXT NULL,
    `module_name` VARCHAR(255) NULL,
    `variables` JSON NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL
);
