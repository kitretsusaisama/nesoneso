-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_26_102351_create_customer_payment_allocations_table.php
CREATE TABLE IF NOT EXISTS `customer_payment_allocations` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `payment_id` BIGINT NOT NULL,
    `invoice_id` BIGINT NOT NULL,
    `allocated_amount` DECIMAL(15, 2) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `customer_payment_allocations_payment_id_foreign` FOREIGN KEY (`payment_id`) REFERENCES `customer_payments`(`id`) ON DELETE CASCADE,
    CONSTRAINT `customer_payment_allocations_invoice_id_foreign` FOREIGN KEY (`invoice_id`) REFERENCES `sales_invoices`(`id`) ON DELETE CASCADE,
    CONSTRAINT `customer_payment_allocations_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `customer_payment_allocations_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `customer_payment_allocations_creator_id_index` (`creator_id`),
    KEY `customer_payment_allocations_created_by_index` (`created_by`)
);
