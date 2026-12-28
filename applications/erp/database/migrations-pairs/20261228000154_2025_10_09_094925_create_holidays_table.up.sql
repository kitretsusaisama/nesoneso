-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_09_094925_create_holidays_table.php
CREATE TABLE IF NOT EXISTS holidays (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    start_date DATE NOT NULL,
    end_date DATE NOT NULL,
    holiday_type_id BIGINT,
    description TEXT,
    is_paid BOOLEAN NOT NULL DEFAULT TRUE,
    is_sync_google_calendar BOOLEAN NOT NULL DEFAULT FALSE,
    is_sync_outlook_calendar BOOLEAN NOT NULL DEFAULT FALSE,
    creator_id BIGINT,
    created_by BIGINT NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT holidays_holiday_type_id_foreign FOREIGN KEY (holiday_type_id) REFERENCES holiday_types(id) ON DELETE SET NULL,
    CONSTRAINT holidays_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT holidays_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
