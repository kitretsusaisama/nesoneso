-- Generated from database/migrations/0001_01_01_000000_create_users_table.php
CREATE TABLE IF NOT EXISTS `users` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `slug` VARCHAR(255) NULL,
    `email` VARCHAR(255) NOT NULL,
    `mobile_no` VARCHAR(255) NULL,
    `email_verified_at` TIMESTAMP NULL,
    `password` VARCHAR(255) NULL,
    `remember_token` VARCHAR(100) NULL,
    `type` VARCHAR(255) NOT NULL DEFAULT 'company',
    `avatar` VARCHAR(255) NOT NULL DEFAULT 'avatar.png',
    `lang` VARCHAR(191) NOT NULL DEFAULT 'en',
    `active_plan` INT NOT NULL DEFAULT 0,
    `plan_expire_date` DATE NULL,
    `trial_expire_date` VARCHAR(255) NULL,
    `is_trial_done` VARCHAR(255) NOT NULL DEFAULT '0',
    `total_user` INT NOT NULL DEFAULT 0,
    `storage_limit` DOUBLE NOT NULL DEFAULT 0.0,
    `is_disable` INT NOT NULL DEFAULT 0,
    `is_enable_login` INT NOT NULL DEFAULT 1,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `users_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `users_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `users_slug_unique` (`slug`),
    KEY `users_creator_id_index` (`creator_id`),
    KEY `users_created_by_index` (`created_by`)
);
CREATE TABLE IF NOT EXISTS `password_reset_tokens` (
    `email` VARCHAR(255) PRIMARY KEY,
    `token` VARCHAR(255) NOT NULL,
    `created_at` TIMESTAMP NULL
);
CREATE TABLE IF NOT EXISTS `sessions` (
    `id` VARCHAR(255) PRIMARY KEY,
    `user_id` BIGINT NULL,
    `ip_address` VARCHAR(45) NULL,
    `user_agent` TEXT NULL,
    `payload` TEXT NOT NULL,
    `last_activity` INT NOT NULL,
    KEY `sessions_user_id_index` (`user_id`),
    KEY `sessions_last_activity_index` (`last_activity`)
);
