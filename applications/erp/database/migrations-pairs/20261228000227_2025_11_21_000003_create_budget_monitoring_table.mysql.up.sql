-- Generated from packages/workdo/BudgetPlanner/src/Database/Migrations/2025_11_21_000003_create_budget_monitoring_table.php
CREATE TABLE IF NOT EXISTS `budget_monitorings` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `budget_id` BIGINT NOT NULL,
    `monitoring_date` DATE NOT NULL,
    `total_allocated` DECIMAL(15, 2) NOT NULL,
    `total_spent` DECIMAL(15, 2) NOT NULL,
    `total_remaining` DECIMAL(15, 2) NOT NULL,
    `variance_amount` DECIMAL(15, 2) NOT NULL,
    `variance_percentage` DECIMAL(5, 2) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `budget_monitorings_budget_id_foreign` FOREIGN KEY (`budget_id`) REFERENCES `budgets`(`id`) ON DELETE CASCADE,
    CONSTRAINT `budget_monitorings_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `budget_monitorings_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `budget_monitorings_creator_id_index` (`creator_id`),
    KEY `budget_monitorings_created_by_index` (`created_by`)
);
