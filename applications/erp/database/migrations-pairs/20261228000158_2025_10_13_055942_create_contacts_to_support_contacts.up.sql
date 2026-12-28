-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_10_13_055942_create_contacts_to_support_contacts.php
CREATE TABLE IF NOT EXISTS support_contacts (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255),
    first_name VARCHAR(255) NOT NULL,
    last_name VARCHAR(255) NOT NULL,
    email VARCHAR(255) NOT NULL,
    subject VARCHAR(255) NOT NULL,
    message TEXT NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT support_contacts_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT support_contacts_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS support_contacts_creator_id_index ON support_contacts (creator_id);
CREATE INDEX IF NOT EXISTS support_contacts_created_by_index ON support_contacts (created_by);
