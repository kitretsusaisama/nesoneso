-- Generated from packages/workdo/Goal/src/Database/Migrations/2025_11_25_044459_create_goal_categories_table.php
CREATE TABLE IF NOT EXISTS goal_categories (
    id BIGSERIAL PRIMARY KEY,
    category_name VARCHAR(255) NOT NULL,
    category_code VARCHAR(255) NOT NULL,
    description TEXT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT goal_categories_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT goal_categories_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS goal_categories_creator_id_index ON goal_categories (creator_id);
CREATE INDEX IF NOT EXISTS goal_categories_created_by_index ON goal_categories (created_by);
