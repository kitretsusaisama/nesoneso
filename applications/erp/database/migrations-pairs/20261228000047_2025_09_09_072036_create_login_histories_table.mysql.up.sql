-- Generated from database/migrations/2025_09_09_072036_create_login_histories_table.php
CREATE TABLE IF NOT EXISTS `login_histories` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `user_id` BIGINT NULL,
    `ip` VARCHAR(45) NOT NULL,
    `date` DATE NOT NULL,
    `details` JSON NOT NULL,
    `type` VARCHAR(50) NOT NULL DEFAULT 'login',
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `login_histories_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `login_histories_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `login_histories_user_id_index` (`user_id`),
    KEY `login_histories_created_by_index` (`created_by`)
);
