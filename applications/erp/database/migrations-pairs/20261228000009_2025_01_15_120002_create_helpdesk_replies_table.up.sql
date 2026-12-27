-- Generated from database/migrations/2025_01_15_120002_create_helpdesk_replies_table.php
CREATE TABLE IF NOT EXISTS helpdesk_replies (
    id BIGSERIAL PRIMARY KEY,
    ticket_id BIGINT NOT NULL,
    message TEXT NOT NULL,
    attachments JSONB,
    is_internal BOOLEAN NOT NULL DEFAULT FALSE,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT helpdesk_replies_ticket_id_foreign FOREIGN KEY (ticket_id) REFERENCES helpdesk_tickets(id) ON DELETE CASCADE,
    CONSTRAINT helpdesk_replies_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS helpdesk_replies_ticket_id_index ON helpdesk_replies (ticket_id);
CREATE INDEX IF NOT EXISTS helpdesk_replies_created_by_index ON helpdesk_replies (created_by);
