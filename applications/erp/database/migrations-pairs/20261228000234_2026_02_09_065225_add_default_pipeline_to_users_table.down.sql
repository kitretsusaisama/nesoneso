-- Reverse of 20261228000234_2026_02_09_065225_add_default_pipeline_to_users_table
ALTER TABLE users DROP COLUMN IF EXISTS default_pipeline;
