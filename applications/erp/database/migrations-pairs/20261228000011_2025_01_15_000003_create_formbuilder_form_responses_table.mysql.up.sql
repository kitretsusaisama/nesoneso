-- Generated from packages/workdo/FormBuilder/src/Database/Migrations/2025_01_15_000003_create_formbuilder_form_responses_table.php
CREATE TABLE IF NOT EXISTS `form_responses` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `form_id` BIGINT NOT NULL,
    `response_data` JSON NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `form_responses_form_id_foreign` FOREIGN KEY (`form_id`) REFERENCES `forms`(`id`) ON DELETE CASCADE,
    CONSTRAINT `form_responses_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `form_responses_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `form_responses_creator_id_index` (`creator_id`),
    KEY `form_responses_created_by_index` (`created_by`)
);
