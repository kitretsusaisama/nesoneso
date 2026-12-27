-- Generated from database/migrations/0001_01_01_000000_create_users_table.php
CREATE TABLE IF NOT EXISTS users (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    slug VARCHAR(255),
    email VARCHAR(255) NOT NULL,
    mobile_no VARCHAR(255),
    email_verified_at TIMESTAMP(0) WITHOUT TIME ZONE,
    password VARCHAR(255),
    remember_token VARCHAR(100),
    type VARCHAR(255) NOT NULL DEFAULT 'company',
    avatar VARCHAR(255) NOT NULL DEFAULT 'avatar.png',
    lang VARCHAR(191) NOT NULL DEFAULT 'en',
    active_plan INTEGER NOT NULL DEFAULT 0,
    plan_expire_date DATE,
    trial_expire_date VARCHAR(255),
    is_trial_done VARCHAR(255) NOT NULL DEFAULT '0',
    total_user INTEGER NOT NULL DEFAULT 0,
    storage_limit DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    is_disable INTEGER NOT NULL DEFAULT 0,
    is_enable_login INTEGER NOT NULL DEFAULT 1,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT users_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT users_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS users_creator_id_index ON users (creator_id);
CREATE INDEX IF NOT EXISTS users_created_by_index ON users (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS users_slug_unique ON users (slug);
CREATE TABLE IF NOT EXISTS password_reset_tokens (
    email VARCHAR(255) PRIMARY KEY,
    token VARCHAR(255) NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE
);
CREATE TABLE IF NOT EXISTS sessions (
    id VARCHAR(255) PRIMARY KEY,
    user_id BIGINT,
    ip_address VARCHAR(45),
    user_agent TEXT,
    payload TEXT NOT NULL,
    last_activity INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_user_id_index ON sessions (user_id);
CREATE INDEX IF NOT EXISTS sessions_last_activity_index ON sessions (last_activity);
