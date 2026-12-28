-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2026_08_13_163548_convert_interviewer_ids_to_interviewer_id.php
ALTER TABLE `interview_feedbacks` ADD COLUMN `interviewer_id` BIGINT NULL;
