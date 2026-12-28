-- Generated from database/migrations/2025_09_17_999999_create_ch_pinned_table.php
CREATE TABLE IF NOT EXISTS `ch_pinned` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `user_id` BIGINT NOT NULL,
    `pinned_id` BIGINT NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `ch_pinned_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `ch_pinned_pinned_id_foreign` FOREIGN KEY (`pinned_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `ch_pinned_user_id_pinned_id_unique` (`user_id`, `pinned_id`)
);
