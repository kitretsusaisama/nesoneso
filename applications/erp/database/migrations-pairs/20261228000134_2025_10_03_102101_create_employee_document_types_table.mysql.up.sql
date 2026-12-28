-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_03_102101_create_employee_document_types_table.php
CREATE TABLE IF NOT EXISTS `employee_document_types` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `document_name` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `is_required` TINYINT(1) NOT NULL DEFAULT 0,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `employee_document_types_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `employee_document_types_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `employee_document_types_creator_id_index` (`creator_id`),
    KEY `employee_document_types_created_by_index` (`created_by`)
);
