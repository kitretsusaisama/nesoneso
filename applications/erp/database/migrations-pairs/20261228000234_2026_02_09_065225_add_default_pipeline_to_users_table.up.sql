-- Generated from packages/workdo/Lead/src/Database/Migrations/2026_02_09_065225_add_default_pipeline_to_users_table.php
ALTER TABLE users ADD COLUMN IF NOT EXISTS default_pipeline VARCHAR(255);
