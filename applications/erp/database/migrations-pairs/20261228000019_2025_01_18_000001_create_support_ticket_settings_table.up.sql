-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_01_18_000001_create_support_ticket_settings_table.php
CREATE TABLE IF NOT EXISTS support_ticket_settings (
    id BIGSERIAL PRIMARY KEY,
    key VARCHAR(255) NOT NULL,
    value TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT support_ticket_settings_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT support_ticket_settings_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS support_ticket_settings_creator_id_index ON support_ticket_settings (creator_id);
CREATE INDEX IF NOT EXISTS support_ticket_settings_created_by_index ON support_ticket_settings (created_by);
