-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_11_12_062109_create_loans_table.php
CREATE TABLE IF NOT EXISTS `loans` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `title` VARCHAR(255) NOT NULL,
    `employee_id` BIGINT NOT NULL,
    `loan_type_id` BIGINT NOT NULL,
    `type` VARCHAR(255) NOT NULL CHECK (type IN ('fixed', 'percentage')),
    `amount` DECIMAL(10, 2) NOT NULL,
    `start_date` DATE NOT NULL,
    `end_date` DATE NOT NULL,
    `reason` TEXT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `loans_loan_type_id_foreign` FOREIGN KEY (`loan_type_id`) REFERENCES `loan_types`(`id`) ON DELETE CASCADE,
    CONSTRAINT `loans_employee_id_foreign` FOREIGN KEY (`employee_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `loans_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `loans_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `loans_creator_id_index` (`creator_id`),
    KEY `loans_created_by_index` (`created_by`)
);
