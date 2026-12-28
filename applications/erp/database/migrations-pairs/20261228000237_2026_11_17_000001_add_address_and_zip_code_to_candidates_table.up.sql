-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2026_11_17_000001_add_address_and_zip_code_to_candidates_table.php
ALTER TABLE candidates ADD COLUMN IF NOT EXISTS address VARCHAR(255);
ALTER TABLE candidates ADD COLUMN IF NOT EXISTS zip_code VARCHAR(20);
