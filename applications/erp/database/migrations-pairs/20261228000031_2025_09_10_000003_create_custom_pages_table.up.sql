-- Generated from packages/workdo/LandingPage/src/Database/Migrations/2025_09_10_000003_create_custom_pages_table.php
CREATE TABLE IF NOT EXISTS custom_pages (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    slug VARCHAR(255) NOT NULL,
    content TEXT NOT NULL,
    meta_title VARCHAR(255),
    meta_description TEXT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    is_disabled BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE
);
CREATE UNIQUE INDEX IF NOT EXISTS custom_pages_slug_unique ON custom_pages (slug);
