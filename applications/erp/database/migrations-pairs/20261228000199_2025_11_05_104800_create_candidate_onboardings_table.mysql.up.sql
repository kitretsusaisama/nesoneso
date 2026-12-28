-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104800_create_candidate_onboardings_table.php
CREATE TABLE IF NOT EXISTS `candidate_onboardings` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `start_date` DATE NOT NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'Pending' CHECK (status IN ('Pending', 'In Progress', 'Completed')),
    `candidate_id` BIGINT NOT NULL,
    `checklist_id` BIGINT NOT NULL,
    `buddy_employee_id` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `candidate_onboardings_candidate_id_foreign` FOREIGN KEY (`candidate_id`) REFERENCES `candidates`(`id`) ON DELETE CASCADE,
    CONSTRAINT `candidate_onboardings_checklist_id_foreign` FOREIGN KEY (`checklist_id`) REFERENCES `onboarding_checklists`(`id`) ON DELETE CASCADE,
    CONSTRAINT `candidate_onboardings_buddy_employee_id_foreign` FOREIGN KEY (`buddy_employee_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `candidate_onboardings_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `candidate_onboardings_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `candidate_onboardings_candidate_id_index` (`candidate_id`),
    KEY `candidate_onboardings_checklist_id_index` (`checklist_id`),
    KEY `candidate_onboardings_buddy_employee_id_index` (`buddy_employee_id`),
    KEY `candidate_onboardings_creator_id_index` (`creator_id`),
    KEY `candidate_onboardings_created_by_index` (`created_by`)
);
