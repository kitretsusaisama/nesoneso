-- Generated from database/migrations/2025_09_01_000001_create_plans_table.php
CREATE TABLE IF NOT EXISTS plans (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    number_of_users INTEGER NOT NULL DEFAULT 1,
    status BOOLEAN NOT NULL DEFAULT TRUE,
    free_plan BOOLEAN NOT NULL DEFAULT FALSE,
    modules JSONB,
    package_price_yearly NUMERIC(10, 2) NOT NULL DEFAULT 0,
    package_price_monthly NUMERIC(10, 2) NOT NULL DEFAULT 0,
    storage_limit INTEGER NOT NULL DEFAULT 0,
    trial BOOLEAN NOT NULL DEFAULT FALSE,
    trial_days INTEGER NOT NULL DEFAULT 0,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT plans_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS plans_created_by_index ON plans (created_by);
