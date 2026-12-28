-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_095252_create_user_leads_table.php
CREATE TABLE IF NOT EXISTS `user_leads` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `user_id` BIGINT NOT NULL,
    `lead_id` BIGINT NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `user_leads_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `user_leads_lead_id_foreign` FOREIGN KEY (`lead_id`) REFERENCES `leads`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `user_leads_user_id_lead_id_unique` (`user_id`, `lead_id`),
    KEY `user_leads_user_id_index` (`user_id`),
    KEY `user_leads_lead_id_index` (`lead_id`)
);
