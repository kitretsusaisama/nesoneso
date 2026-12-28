-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_06_093852_create_awards_table.php
CREATE TABLE IF NOT EXISTS awards (
    id BIGSERIAL PRIMARY KEY,
    employee_id BIGINT NOT NULL,
    award_type_id BIGINT NOT NULL,
    award_date VARCHAR(255) NOT NULL,
    description VARCHAR(255),
    certificate VARCHAR(255),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT awards_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT awards_award_type_id_foreign FOREIGN KEY (award_type_id) REFERENCES award_types(id) ON DELETE CASCADE,
    CONSTRAINT awards_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT awards_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS awards_creator_id_index ON awards (creator_id);
CREATE INDEX IF NOT EXISTS awards_created_by_index ON awards (created_by);
