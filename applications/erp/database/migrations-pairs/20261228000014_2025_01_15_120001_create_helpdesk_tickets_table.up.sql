-- Generated from database/migrations/2025_01_15_120001_create_helpdesk_tickets_table.php
CREATE TABLE IF NOT EXISTS helpdesk_tickets (
    id BIGSERIAL PRIMARY KEY,
    ticket_id VARCHAR(255) NOT NULL,
    title VARCHAR(255) NOT NULL,
    description TEXT NOT NULL,
    status VARCHAR(255) NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'in_progress', 'resolved', 'closed')),
    priority VARCHAR(255) NOT NULL DEFAULT 'medium' CHECK (priority IN ('low', 'medium', 'high', 'urgent')),
    category_id BIGINT,
    created_by BIGINT,
    resolved_at TIMESTAMP(0) WITHOUT TIME ZONE,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT helpdesk_tickets_category_id_foreign FOREIGN KEY (category_id) REFERENCES helpdesk_categories(id) ON DELETE SET NULL,
    CONSTRAINT helpdesk_tickets_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS helpdesk_tickets_category_id_index ON helpdesk_tickets (category_id);
CREATE INDEX IF NOT EXISTS helpdesk_tickets_created_by_index ON helpdesk_tickets (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS helpdesk_tickets_ticket_id_unique ON helpdesk_tickets (ticket_id);
