-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_09_121614_create_hrm_documents_table.php
CREATE TABLE IF NOT EXISTS hrm_documents (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    description TEXT,
    document_category_id BIGINT,
    document VARCHAR(255),
    effective_date DATE,
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approve', 'reject')),
    uploaded_by BIGINT,
    approved_by BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT hrm_documents_document_category_id_foreign FOREIGN KEY (document_category_id) REFERENCES document_categories(id) ON DELETE SET NULL,
    CONSTRAINT hrm_documents_uploaded_by_foreign FOREIGN KEY (uploaded_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT hrm_documents_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT hrm_documents_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT hrm_documents_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS hrm_documents_creator_id_index ON hrm_documents (creator_id);
CREATE INDEX IF NOT EXISTS hrm_documents_created_by_index ON hrm_documents (created_by);
