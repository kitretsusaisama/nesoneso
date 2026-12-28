-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_10_120000_create_acknowledgments_table.php
CREATE TABLE IF NOT EXISTS acknowledgments (
    id BIGSERIAL PRIMARY KEY,
    employee_id BIGINT NOT NULL,
    document_id BIGINT,
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'acknowledged')),
    acknowledgment_note TEXT,
    acknowledged_at TIMESTAMP(0) WITHOUT TIME ZONE,
    assigned_by BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT acknowledgments_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT acknowledgments_document_id_foreign FOREIGN KEY (document_id) REFERENCES hrm_documents(id) ON DELETE SET NULL,
    CONSTRAINT acknowledgments_assigned_by_foreign FOREIGN KEY (assigned_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT acknowledgments_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT acknowledgments_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS acknowledgments_creator_id_index ON acknowledgments (creator_id);
CREATE INDEX IF NOT EXISTS acknowledgments_created_by_index ON acknowledgments (created_by);
