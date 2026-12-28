-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_103800_create_custom_questions_table.php
CREATE TABLE IF NOT EXISTS `custom_questions` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `question` VARCHAR(255) NOT NULL,
    `type` VARCHAR(255) NOT NULL DEFAULT 'text' CHECK (type IN ('text', 'textarea', 'select', 'radio', 'checkbox', 'date', 'number')),
    `options` TEXT NULL,
    `is_required` TINYINT(1) NOT NULL DEFAULT 0,
    `is_active` TINYINT(1) NOT NULL DEFAULT 1,
    `sort_order` INT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `custom_questions_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `custom_questions_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `custom_questions_creator_id_index` (`creator_id`),
    KEY `custom_questions_created_by_index` (`created_by`)
);
