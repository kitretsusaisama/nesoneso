-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_051759_create_labels_table.php
CREATE TABLE IF NOT EXISTS labels (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    color VARCHAR(7) NOT NULL DEFAULT '#FF6B6B',
    pipeline_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT labels_pipeline_id_foreign FOREIGN KEY (pipeline_id) REFERENCES pipelines(id) ON DELETE SET NULL,
    CONSTRAINT labels_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT labels_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS labels_creator_id_index ON labels (creator_id);
CREATE INDEX IF NOT EXISTS labels_created_by_index ON labels (created_by);
