-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_26_102352_create_credit_note_applications_table.php
CREATE TABLE IF NOT EXISTS `credit_note_applications` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `credit_note_id` BIGINT NOT NULL,
    `payment_id` BIGINT NULL,
    `applied_amount` DECIMAL(15, 2) NOT NULL,
    `application_date` DATE NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `credit_note_applications_credit_note_id_foreign` FOREIGN KEY (`credit_note_id`) REFERENCES `credit_notes`(`id`) ON DELETE CASCADE,
    CONSTRAINT `credit_note_applications_payment_id_foreign` FOREIGN KEY (`payment_id`) REFERENCES `customer_payments`(`id`) ON DELETE CASCADE,
    CONSTRAINT `credit_note_applications_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `credit_note_applications_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `credit_note_applications_creator_id_index` (`creator_id`),
    KEY `credit_note_applications_created_by_index` (`created_by`)
);
