-- Generated from packages/workdo/Performance/src/Database/Migrations/2025_10_14_100001_create_performance_indicators_table.php
CREATE TABLE IF NOT EXISTS performance_indicators (
    id BIGSERIAL PRIMARY KEY,
    category_id BIGINT,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    measurement_unit VARCHAR(255),
    target_value VARCHAR(50),
    status VARCHAR(255) NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'inactive')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT performance_indicators_category_id_foreign FOREIGN KEY (category_id) REFERENCES performance_indicator_categories(id) ON DELETE CASCADE,
    CONSTRAINT performance_indicators_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT performance_indicators_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS performance_indicators_category_id_index ON performance_indicators (category_id);
CREATE INDEX IF NOT EXISTS performance_indicators_creator_id_index ON performance_indicators (creator_id);
CREATE INDEX IF NOT EXISTS performance_indicators_created_by_index ON performance_indicators (created_by);
