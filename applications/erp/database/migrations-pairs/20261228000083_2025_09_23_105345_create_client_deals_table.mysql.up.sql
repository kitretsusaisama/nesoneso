-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_23_105345_create_client_deals_table.php
CREATE TABLE IF NOT EXISTS `client_deals` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `client_id` BIGINT NOT NULL,
    `deal_id` BIGINT NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `client_deals_client_id_foreign` FOREIGN KEY (`client_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `client_deals_deal_id_foreign` FOREIGN KEY (`deal_id`) REFERENCES `deals`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `client_deals_client_id_deal_id_unique` (`client_id`, `deal_id`),
    KEY `client_deals_client_id_index` (`client_id`),
    KEY `client_deals_deal_id_index` (`deal_id`)
);
