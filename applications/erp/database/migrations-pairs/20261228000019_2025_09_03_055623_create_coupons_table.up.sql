-- Generated from database/migrations/2025_09_03_055623_create_coupons_table.php
CREATE TABLE IF NOT EXISTS coupons (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    code VARCHAR(255) NOT NULL,
    discount NUMERIC(10, 2) NOT NULL,
    "limit" INTEGER,
    type VARCHAR(255) NOT NULL CHECK (type IN ('percentage', 'flat', 'fixed')),
    minimum_spend NUMERIC(10, 2),
    maximum_spend NUMERIC(10, 2),
    limit_per_user INTEGER,
    expiry_date TIMESTAMP(0) WITHOUT TIME ZONE,
    included_module JSONB,
    excluded_module JSONB,
    status BOOLEAN NOT NULL DEFAULT TRUE,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT coupons_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS coupons_created_by_index ON coupons (created_by);
CREATE INDEX IF NOT EXISTS coupons_status_expiry_date_index ON coupons (status, expiry_date);
CREATE INDEX IF NOT EXISTS coupons_code_index ON coupons (code);
CREATE UNIQUE INDEX IF NOT EXISTS coupons_code_unique ON coupons (code);
