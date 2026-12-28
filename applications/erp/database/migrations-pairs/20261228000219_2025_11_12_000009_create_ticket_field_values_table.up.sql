-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_11_12_000009_create_ticket_field_values_table.php
CREATE TABLE IF NOT EXISTS ticket_field_values (
    id BIGSERIAL PRIMARY KEY,
    record_id BIGINT NOT NULL,
    field_id BIGINT NOT NULL,
    value VARCHAR(255) NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT ticket_field_values_field_id_foreign FOREIGN KEY (field_id) REFERENCES ticket_fields(id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS ticket_field_values_record_id_field_id_unique ON ticket_field_values (record_id, field_id);
