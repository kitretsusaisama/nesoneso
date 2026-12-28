-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_23_105344_create_deals_table.php
CREATE TABLE IF NOT EXISTS deals (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    price NUMERIC(10, 2),
    pipeline_id BIGINT NOT NULL,
    stage_id BIGINT NOT NULL,
    sources JSONB,
    products JSONB,
    notes TEXT,
    labels JSONB,
    status VARCHAR(255) NOT NULL DEFAULT '0',
    "order" INTEGER DEFAULT 0,
    phone VARCHAR(20),
    is_active BOOLEAN NOT NULL DEFAULT FALSE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT deals_stage_id_foreign FOREIGN KEY (stage_id) REFERENCES deal_stages(id) ON DELETE CASCADE,
    CONSTRAINT deals_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT deals_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT deals_pipeline_id_foreign FOREIGN KEY (pipeline_id) REFERENCES pipelines(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS deals_pipeline_id_index ON deals (pipeline_id);
CREATE INDEX IF NOT EXISTS deals_stage_id_index ON deals (stage_id);
CREATE INDEX IF NOT EXISTS deals_creator_id_index ON deals (creator_id);
CREATE INDEX IF NOT EXISTS deals_created_by_index ON deals (created_by);
