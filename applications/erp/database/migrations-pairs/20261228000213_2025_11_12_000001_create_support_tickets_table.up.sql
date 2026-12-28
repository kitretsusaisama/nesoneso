-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_11_12_000001_create_support_tickets_table.php
CREATE TABLE IF NOT EXISTS tickets (
    id BIGSERIAL PRIMARY KEY,
    ticket_id VARCHAR(100) NOT NULL,
    name VARCHAR(255) NOT NULL,
    email VARCHAR(255) NOT NULL,
    user_id BIGINT,
    account_type VARCHAR(255) NOT NULL,
    category BIGINT,
    subject VARCHAR(255) NOT NULL,
    status VARCHAR(255) NOT NULL,
    description TEXT,
    attachments TEXT,
    note TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT tickets_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT tickets_category_foreign FOREIGN KEY (category) REFERENCES ticket_categories(id) ON DELETE SET NULL,
    CONSTRAINT tickets_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT tickets_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS tickets_user_id_index ON tickets (user_id);
CREATE INDEX IF NOT EXISTS tickets_category_index ON tickets (category);
CREATE INDEX IF NOT EXISTS tickets_creator_id_index ON tickets (creator_id);
CREATE INDEX IF NOT EXISTS tickets_created_by_index ON tickets (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS tickets_ticket_id_unique ON tickets (ticket_id);
