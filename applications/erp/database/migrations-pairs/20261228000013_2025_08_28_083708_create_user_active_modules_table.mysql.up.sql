-- Generated from database/migrations/2025_08_28_083708_create_user_active_modules_table.php
CREATE TABLE IF NOT EXISTS `user_active_modules` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `user_id` BIGINT NULL,
    `module` VARCHAR(255) NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `user_active_modules_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `user_active_modules_user_id_index` (`user_id`)
);
