-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_103700_create_job_locations_table.php
CREATE TABLE IF NOT EXISTS job_locations (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    remote_work BOOLEAN NOT NULL DEFAULT FALSE,
    address TEXT,
    city VARCHAR(255),
    state VARCHAR(255),
    country VARCHAR(255),
    postal_code VARCHAR(255),
    status BOOLEAN NOT NULL DEFAULT FALSE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT job_locations_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT job_locations_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS job_locations_creator_id_index ON job_locations (creator_id);
CREATE INDEX IF NOT EXISTS job_locations_created_by_index ON job_locations (created_by);
