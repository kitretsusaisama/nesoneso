-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_11_12_000008_create_ticket_fields_table.php
CREATE TABLE IF NOT EXISTS ticket_fields (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255),
    type VARCHAR(255) NOT NULL DEFAULT 'text',
    placeholder VARCHAR(255),
    width VARCHAR(255) NOT NULL DEFAULT '6',
    "order" INTEGER NOT NULL DEFAULT 0,
    status INTEGER NOT NULL DEFAULT 1,
    is_required BOOLEAN NOT NULL DEFAULT '1',
    custom_id INTEGER,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT ticket_fields_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT ticket_fields_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ticket_fields_creator_id_index ON ticket_fields (creator_id);
CREATE INDEX IF NOT EXISTS ticket_fields_created_by_index ON ticket_fields (created_by);
