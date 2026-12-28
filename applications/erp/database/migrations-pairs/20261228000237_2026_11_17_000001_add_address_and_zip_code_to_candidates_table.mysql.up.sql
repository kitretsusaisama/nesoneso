-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2026_11_17_000001_add_address_and_zip_code_to_candidates_table.php
ALTER TABLE `candidates` ADD COLUMN `address` VARCHAR(255) NULL;
ALTER TABLE `candidates` ADD COLUMN `zip_code` VARCHAR(20) NULL;
