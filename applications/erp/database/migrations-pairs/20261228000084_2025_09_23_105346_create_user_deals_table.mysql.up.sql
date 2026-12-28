-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_23_105346_create_user_deals_table.php
CREATE TABLE IF NOT EXISTS `user_deals` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `user_id` BIGINT NOT NULL,
    `deal_id` BIGINT NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `user_deals_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `user_deals_deal_id_foreign` FOREIGN KEY (`deal_id`) REFERENCES `deals`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `user_deals_user_id_deal_id_unique` (`user_id`, `deal_id`),
    KEY `user_deals_user_id_index` (`user_id`),
    KEY `user_deals_deal_id_index` (`deal_id`)
);
