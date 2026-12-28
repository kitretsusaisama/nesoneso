-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_11_12_000007_create_knowledge_base_categories_table.php
CREATE TABLE IF NOT EXISTS knowledge_base_categories (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT knowledge_base_categories_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT knowledge_base_categories_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS knowledge_base_categories_creator_id_index ON knowledge_base_categories (creator_id);
CREATE INDEX IF NOT EXISTS knowledge_base_categories_created_by_index ON knowledge_base_categories (created_by);
