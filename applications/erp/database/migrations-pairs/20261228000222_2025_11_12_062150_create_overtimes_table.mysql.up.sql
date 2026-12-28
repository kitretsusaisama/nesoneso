-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_11_12_062150_create_overtimes_table.php
CREATE TABLE IF NOT EXISTS `overtimes` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `title` VARCHAR(255) NOT NULL,
    `employee_id` BIGINT NOT NULL,
    `total_days` INT NOT NULL,
    `hours` DECIMAL(8, 2) NOT NULL,
    `rate` DECIMAL(10, 2) NOT NULL,
    `start_date` DATE NOT NULL,
    `end_date` DATE NOT NULL,
    `notes` TEXT NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'expired')),
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `overtimes_employee_id_foreign` FOREIGN KEY (`employee_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `overtimes_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `overtimes_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `overtimes_creator_id_index` (`creator_id`),
    KEY `overtimes_created_by_index` (`created_by`)
);
