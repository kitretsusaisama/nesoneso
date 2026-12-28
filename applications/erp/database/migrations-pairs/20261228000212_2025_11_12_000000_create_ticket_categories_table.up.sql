-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_11_12_000000_create_ticket_categories_table.php
CREATE TABLE IF NOT EXISTS ticket_categories (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    color VARCHAR(255) NOT NULL DEFAULT '#000000',
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT ticket_categories_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT ticket_categories_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ticket_categories_creator_id_index ON ticket_categories (creator_id);
CREATE INDEX IF NOT EXISTS ticket_categories_created_by_index ON ticket_categories (created_by);
