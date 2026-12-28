-- Generated from packages/workdo/BudgetPlanner/src/Database/Migrations/2025_11_21_000002_create_budget_allocations_table.php
CREATE TABLE IF NOT EXISTS `budget_allocations` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `budget_id` BIGINT NOT NULL,
    `account_id` BIGINT NOT NULL,
    `allocated_amount` DECIMAL(15, 2) NOT NULL,
    `spent_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `remaining_amount` DECIMAL(15, 2) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `budget_allocations_budget_id_foreign` FOREIGN KEY (`budget_id`) REFERENCES `budgets`(`id`) ON DELETE CASCADE,
    CONSTRAINT `budget_allocations_account_id_foreign` FOREIGN KEY (`account_id`) REFERENCES `chart_of_accounts`(`id`) ON DELETE CASCADE,
    CONSTRAINT `budget_allocations_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `budget_allocations_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `budget_allocations_creator_id_index` (`creator_id`),
    KEY `budget_allocations_created_by_index` (`created_by`)
);
