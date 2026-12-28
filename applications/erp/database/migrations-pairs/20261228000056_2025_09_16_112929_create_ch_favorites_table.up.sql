-- Generated from database/migrations/2025_09_16_112929_create_ch_favorites_table.php
CREATE TABLE IF NOT EXISTS ch_favorites (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    favorite_id BIGINT NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE
);
