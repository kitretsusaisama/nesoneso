-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_07_093544_create_terminations_table.php
CREATE TABLE IF NOT EXISTS `terminations` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `employee_id` BIGINT NOT NULL,
    `termination_type_id` BIGINT NULL,
    `notice_date` DATE NULL,
    `termination_date` DATE NULL,
    `reason` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `document` VARCHAR(255) NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    `approved_by` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `terminations_employee_id_foreign` FOREIGN KEY (`employee_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `terminations_termination_type_id_foreign` FOREIGN KEY (`termination_type_id`) REFERENCES `termination_types`(`id`) ON DELETE SET NULL,
    CONSTRAINT `terminations_approved_by_foreign` FOREIGN KEY (`approved_by`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `terminations_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `terminations_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `terminations_creator_id_index` (`creator_id`),
    KEY `terminations_created_by_index` (`created_by`)
);
