-- Generated from database/migrations/2025_09_09_072036_create_login_histories_table.php
CREATE TABLE IF NOT EXISTS login_histories (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT,
    ip VARCHAR(45) NOT NULL,
    date DATE NOT NULL,
    details JSONB NOT NULL,
    type VARCHAR(50) NOT NULL DEFAULT 'login',
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT login_histories_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT login_histories_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS login_histories_user_id_index ON login_histories (user_id);
CREATE INDEX IF NOT EXISTS login_histories_created_by_index ON login_histories (created_by);
