-- Generated from database/migrations/2024_01_15_000000_create_notifications_table.php
CREATE TABLE IF NOT EXISTS notifications (
    id BIGSERIAL PRIMARY KEY,
    module VARCHAR(255),
    type VARCHAR(188),
    action VARCHAR(255),
    status VARCHAR(255),
    permissions VARCHAR(255),
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE
);
