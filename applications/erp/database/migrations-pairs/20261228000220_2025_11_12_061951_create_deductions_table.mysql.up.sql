-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_11_12_061951_create_deductions_table.php
CREATE TABLE IF NOT EXISTS `deductions` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `employee_id` BIGINT NOT NULL,
    `deduction_type_id` BIGINT NOT NULL,
    `type` VARCHAR(255) NOT NULL CHECK (type IN ('fixed', 'percentage')),
    `amount` DECIMAL(10, 2) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `deductions_deduction_type_id_foreign` FOREIGN KEY (`deduction_type_id`) REFERENCES `deduction_types`(`id`) ON DELETE CASCADE,
    CONSTRAINT `deductions_employee_id_foreign` FOREIGN KEY (`employee_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `deductions_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `deductions_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `deductions_creator_id_index` (`creator_id`),
    KEY `deductions_created_by_index` (`created_by`)
);
