-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_08_070200_create_complaints_table.php
CREATE TABLE IF NOT EXISTS `complaints` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `employee_id` BIGINT NOT NULL,
    `against_employee_id` BIGINT NULL,
    `complaint_type_id` BIGINT NULL,
    `subject` VARCHAR(255) NOT NULL,
    `description` TEXT NOT NULL,
    `complaint_date` DATE NOT NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'in review', 'assigned', 'in progress', 'resolved')),
    `document` VARCHAR(255) NULL,
    `resolved_by` BIGINT NULL,
    `resolution_date` DATE NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `complaints_employee_id_foreign` FOREIGN KEY (`employee_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `complaints_against_employee_id_foreign` FOREIGN KEY (`against_employee_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `complaints_complaint_type_id_foreign` FOREIGN KEY (`complaint_type_id`) REFERENCES `complaint_types`(`id`) ON DELETE SET NULL,
    CONSTRAINT `complaints_resolved_by_foreign` FOREIGN KEY (`resolved_by`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `complaints_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `complaints_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE
);
