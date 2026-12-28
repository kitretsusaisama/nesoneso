-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_09_121614_create_hrm_documents_table.php
CREATE TABLE IF NOT EXISTS `hrm_documents` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `title` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `document_category_id` BIGINT NULL,
    `document` VARCHAR(255) NULL,
    `effective_date` DATE NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approve', 'reject')),
    `uploaded_by` BIGINT NULL,
    `approved_by` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `hrm_documents_document_category_id_foreign` FOREIGN KEY (`document_category_id`) REFERENCES `document_categories`(`id`) ON DELETE SET NULL,
    CONSTRAINT `hrm_documents_uploaded_by_foreign` FOREIGN KEY (`uploaded_by`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `hrm_documents_approved_by_foreign` FOREIGN KEY (`approved_by`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `hrm_documents_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `hrm_documents_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `hrm_documents_creator_id_index` (`creator_id`),
    KEY `hrm_documents_created_by_index` (`created_by`)
);
