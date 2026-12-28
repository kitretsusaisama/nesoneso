-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_26_035056_create_client_permissions_table.php
CREATE TABLE IF NOT EXISTS `client_permissions` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `client_id` BIGINT NOT NULL,
    `deal_id` BIGINT NOT NULL,
    `permissions` JSON NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `client_permissions_client_id_foreign` FOREIGN KEY (`client_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `client_permissions_deal_id_foreign` FOREIGN KEY (`deal_id`) REFERENCES `deals`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `client_permissions_client_id_deal_id_unique` (`client_id`, `deal_id`),
    KEY `client_permissions_client_id_index` (`client_id`),
    KEY `client_permissions_deal_id_index` (`deal_id`)
);
