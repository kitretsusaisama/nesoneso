-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_26_102350_create_customer_payments_table.php
CREATE TABLE IF NOT EXISTS `customer_payments` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `payment_number` VARCHAR(50) NOT NULL,
    `payment_date` DATE NOT NULL,
    `customer_id` BIGINT NOT NULL,
    `bank_account_id` BIGINT NOT NULL,
    `reference_number` VARCHAR(100) NULL,
    `payment_amount` DECIMAL(15, 2) NOT NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'cleared', 'cancelled')),
    `notes` TEXT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `customer_payments_customer_id_foreign` FOREIGN KEY (`customer_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `customer_payments_bank_account_id_foreign` FOREIGN KEY (`bank_account_id`) REFERENCES `bank_accounts`(`id`) ON DELETE CASCADE,
    CONSTRAINT `customer_payments_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `customer_payments_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `customer_payments_creator_id_index` (`creator_id`),
    KEY `customer_payments_created_by_index` (`created_by`)
);
