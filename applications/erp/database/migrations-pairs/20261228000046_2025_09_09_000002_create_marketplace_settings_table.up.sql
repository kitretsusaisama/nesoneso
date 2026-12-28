-- Generated from packages/workdo/LandingPage/src/Database/Migrations/2025_09_09_000002_create_marketplace_settings_table.php
CREATE TABLE IF NOT EXISTS marketplace_settings (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL DEFAULT 'Marketplace',
    subtitle TEXT,
    module VARCHAR(255),
    config_sections JSONB,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE
);
