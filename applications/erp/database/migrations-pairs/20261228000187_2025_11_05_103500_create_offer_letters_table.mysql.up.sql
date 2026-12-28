-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_103500_create_offer_letters_table.php
CREATE TABLE IF NOT EXISTS `offer_letters` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `lang` VARCHAR(10) NOT NULL,
    `content` TEXT NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `offer_letters_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `offer_letters_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `offer_letters_creator_id_index` (`creator_id`),
    KEY `offer_letters_created_by_index` (`created_by`)
);
