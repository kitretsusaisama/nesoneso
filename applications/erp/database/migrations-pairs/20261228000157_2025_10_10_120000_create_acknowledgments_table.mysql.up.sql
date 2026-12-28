-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_10_120000_create_acknowledgments_table.php
CREATE TABLE IF NOT EXISTS `acknowledgments` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `employee_id` BIGINT NOT NULL,
    `document_id` BIGINT NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'acknowledged')),
    `acknowledgment_note` TEXT NULL,
    `acknowledged_at` TIMESTAMP NULL,
    `assigned_by` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `acknowledgments_employee_id_foreign` FOREIGN KEY (`employee_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `acknowledgments_document_id_foreign` FOREIGN KEY (`document_id`) REFERENCES `hrm_documents`(`id`) ON DELETE SET NULL,
    CONSTRAINT `acknowledgments_assigned_by_foreign` FOREIGN KEY (`assigned_by`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `acknowledgments_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `acknowledgments_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `acknowledgments_creator_id_index` (`creator_id`),
    KEY `acknowledgments_created_by_index` (`created_by`)
);
