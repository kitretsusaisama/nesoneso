-- Generated from packages/workdo/Webhook/src/Database/Migrations/2025_09_19_000002_create_webhooks_table.php
CREATE TABLE IF NOT EXISTS `webhooks` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `method` VARCHAR(255) NOT NULL DEFAULT 'POST' CHECK (method IN ('GET', 'POST')),
    `action` BIGINT NULL,
    `url` VARCHAR(255) NOT NULL,
    `is_active` TINYINT(1) NOT NULL DEFAULT 1,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `webhooks_action_foreign` FOREIGN KEY (`action`) REFERENCES `webhook_modules`(`id`) ON DELETE SET NULL,
    CONSTRAINT `webhooks_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `webhooks_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `webhooks_action_index` (`action`),
    KEY `webhooks_creator_id_index` (`creator_id`),
    KEY `webhooks_created_by_index` (`created_by`)
);
