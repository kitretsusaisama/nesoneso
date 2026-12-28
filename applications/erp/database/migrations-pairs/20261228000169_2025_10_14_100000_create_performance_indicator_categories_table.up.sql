-- Generated from packages/workdo/Performance/src/Database/Migrations/2025_10_14_100000_create_performance_indicator_categories_table.php
CREATE TABLE IF NOT EXISTS performance_indicator_categories (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    status VARCHAR(255) NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'inactive')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT performance_indicator_categories_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT performance_indicator_categories_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS performance_indicator_categories_creator_id_index ON performance_indicator_categories (creator_id);
CREATE INDEX IF NOT EXISTS performance_indicator_categories_created_by_index ON performance_indicator_categories (created_by);
