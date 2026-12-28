-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_095250_create_leads_table.php
CREATE TABLE IF NOT EXISTS leads (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    email VARCHAR(255) NOT NULL,
    subject VARCHAR(255) NOT NULL,
    user_id BIGINT,
    pipeline_id BIGINT,
    stage_id BIGINT,
    sources VARCHAR(255),
    products VARCHAR(255),
    notes TEXT,
    labels VARCHAR(255),
    "order" INTEGER,
    phone VARCHAR(20),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    is_converted INTEGER NOT NULL DEFAULT 0,
    date DATE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT leads_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT leads_stage_id_foreign FOREIGN KEY (stage_id) REFERENCES lead_stages(id) ON DELETE SET NULL,
    CONSTRAINT leads_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT leads_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT leads_pipeline_id_foreign FOREIGN KEY (pipeline_id) REFERENCES pipelines(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS leads_user_id_index ON leads (user_id);
CREATE INDEX IF NOT EXISTS leads_pipeline_id_index ON leads (pipeline_id);
CREATE INDEX IF NOT EXISTS leads_stage_id_index ON leads (stage_id);
CREATE INDEX IF NOT EXISTS leads_creator_id_index ON leads (creator_id);
CREATE INDEX IF NOT EXISTS leads_created_by_index ON leads (created_by);
