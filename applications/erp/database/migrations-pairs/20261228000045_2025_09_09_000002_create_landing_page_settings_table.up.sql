-- Generated from packages/workdo/LandingPage/src/Database/Migrations/2025_09_09_000002_create_landing_page_settings_table.php
CREATE TABLE IF NOT EXISTS landing_page_settings (
    id BIGSERIAL PRIMARY KEY,
    company_name VARCHAR(255),
    contact_email VARCHAR(255),
    contact_phone VARCHAR(255),
    contact_address TEXT,
    config_sections JSONB,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE
);
