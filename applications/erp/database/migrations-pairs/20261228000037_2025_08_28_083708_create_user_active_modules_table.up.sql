-- Generated from database/migrations/2025_08_28_083708_create_user_active_modules_table.php
CREATE TABLE IF NOT EXISTS user_active_modules (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT,
    module VARCHAR(255) NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT user_active_modules_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS user_active_modules_user_id_index ON user_active_modules (user_id);
