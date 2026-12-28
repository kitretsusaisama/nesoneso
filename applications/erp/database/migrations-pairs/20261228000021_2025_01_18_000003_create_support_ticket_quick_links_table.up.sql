-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_01_18_000003_create_support_ticket_quick_links_table.php
CREATE TABLE IF NOT EXISTS support_ticket_quick_links (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    icon VARCHAR(255) NOT NULL,
    link VARCHAR(255) NOT NULL,
    "order" INTEGER NOT NULL DEFAULT 0,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT support_ticket_quick_links_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT support_ticket_quick_links_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS support_ticket_quick_links_creator_id_index ON support_ticket_quick_links (creator_id);
CREATE INDEX IF NOT EXISTS support_ticket_quick_links_created_by_index ON support_ticket_quick_links (created_by);
