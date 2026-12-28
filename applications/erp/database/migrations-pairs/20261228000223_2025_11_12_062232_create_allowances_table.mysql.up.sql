-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_11_12_062232_create_allowances_table.php
CREATE TABLE IF NOT EXISTS `allowances` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `employee_id` BIGINT NOT NULL,
    `allowance_type_id` BIGINT NOT NULL,
    `type` VARCHAR(255) NOT NULL CHECK (type IN ('fixed', 'percentage')),
    `amount` DECIMAL(10, 2) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `allowances_allowance_type_id_foreign` FOREIGN KEY (`allowance_type_id`) REFERENCES `allowance_types`(`id`) ON DELETE CASCADE,
    CONSTRAINT `allowances_employee_id_foreign` FOREIGN KEY (`employee_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `allowances_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `allowances_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `allowances_creator_id_index` (`creator_id`),
    KEY `allowances_created_by_index` (`created_by`)
);
