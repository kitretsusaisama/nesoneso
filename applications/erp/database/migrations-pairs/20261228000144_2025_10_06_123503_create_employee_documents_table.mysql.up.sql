-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_06_123503_create_employee_documents_table.php
CREATE TABLE IF NOT EXISTS `employee_documents` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `user_id` BIGINT NOT NULL,
    `document_type_id` BIGINT NOT NULL,
    `file_path` VARCHAR(255) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `employee_documents_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `employees`(`id`) ON DELETE CASCADE,
    CONSTRAINT `employee_documents_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `employee_documents_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `employee_documents_document_type_id_foreign` FOREIGN KEY (`document_type_id`) REFERENCES `employee_document_types`(`id`) ON DELETE CASCADE
);
