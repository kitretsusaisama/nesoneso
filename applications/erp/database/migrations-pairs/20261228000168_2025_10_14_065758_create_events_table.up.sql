-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_14_065758_create_events_table.php
CREATE TABLE IF NOT EXISTS events (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    event_type_id BIGINT,
    start_date DATE,
    end_date DATE,
    location VARCHAR(255),
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'reject')),
    description TEXT,
    color VARCHAR(255),
    approved_by BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT events_event_type_id_foreign FOREIGN KEY (event_type_id) REFERENCES event_types(id) ON DELETE SET NULL,
    CONSTRAINT events_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT events_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT events_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS events_creator_id_index ON events (creator_id);
CREATE INDEX IF NOT EXISTS events_created_by_index ON events (created_by);
