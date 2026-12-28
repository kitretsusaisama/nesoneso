-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_051756_create_deal_stages_table.php
CREATE TABLE IF NOT EXISTS deal_stages (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    "order" INTEGER,
    pipeline_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT deal_stages_pipeline_id_foreign FOREIGN KEY (pipeline_id) REFERENCES pipelines(id) ON DELETE SET NULL,
    CONSTRAINT deal_stages_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT deal_stages_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS deal_stages_creator_id_index ON deal_stages (creator_id);
CREATE INDEX IF NOT EXISTS deal_stages_created_by_index ON deal_stages (created_by);
