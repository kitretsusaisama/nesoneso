-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_26_035057_create_deal_tasks_table.php
CREATE TABLE IF NOT EXISTS deal_tasks (
    id BIGSERIAL PRIMARY KEY,
    deal_id BIGINT NOT NULL,
    name VARCHAR(255) NOT NULL,
    date DATE NOT NULL,
    priority VARCHAR(255) NOT NULL,
    status VARCHAR(255) NOT NULL,
    created_by BIGINT,
    creator_id BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT deal_tasks_deal_id_foreign FOREIGN KEY (deal_id) REFERENCES deals(id) ON DELETE CASCADE,
    CONSTRAINT deal_tasks_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id),
    CONSTRAINT deal_tasks_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS deal_tasks_deal_id_index ON deal_tasks (deal_id);
CREATE INDEX IF NOT EXISTS deal_tasks_created_by_index ON deal_tasks (created_by);
CREATE INDEX IF NOT EXISTS deal_tasks_creator_id_index ON deal_tasks (creator_id);
