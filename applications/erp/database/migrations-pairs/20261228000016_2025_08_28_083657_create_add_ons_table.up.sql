-- Generated from database/migrations/2025_08_28_083657_create_add_ons_table.php
CREATE TABLE IF NOT EXISTS add_ons (
    id BIGSERIAL PRIMARY KEY,
    module VARCHAR(255) NOT NULL,
    name VARCHAR(255) NOT NULL,
    monthly_price NUMERIC(8, 2) NOT NULL,
    yearly_price NUMERIC(8, 2) NOT NULL,
    image VARCHAR(255),
    is_enable BOOLEAN NOT NULL DEFAULT FALSE,
    for_admin BOOLEAN NOT NULL DEFAULT FALSE,
    package_name VARCHAR(255) NOT NULL,
    priority INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE
);
