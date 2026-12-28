-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_01_18_000002_create_support_ticket_custom_pages_table.php
CREATE TABLE IF NOT EXISTS support_ticket_custom_pages (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    slug VARCHAR(255) NOT NULL,
    enable_page_footer VARCHAR(255) NOT NULL DEFAULT 'on',
    contents TEXT NOT NULL,
    description TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT support_ticket_custom_pages_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT support_ticket_custom_pages_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS support_ticket_custom_pages_creator_id_index ON support_ticket_custom_pages (creator_id);
CREATE INDEX IF NOT EXISTS support_ticket_custom_pages_created_by_index ON support_ticket_custom_pages (created_by);
