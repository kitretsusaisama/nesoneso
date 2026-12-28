-- Generated from packages/workdo/Training/src/Database/Migrations/2025_10_13_064207_create_trainers_table.php
CREATE TABLE IF NOT EXISTS trainers (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    contact VARCHAR(20) NOT NULL,
    email VARCHAR(255) NOT NULL,
    experience VARCHAR(255) NOT NULL,
    branch_id BIGINT,
    department_id BIGINT,
    expertise TEXT,
    qualification TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT trainers_branch_id_foreign FOREIGN KEY (branch_id) REFERENCES branches(id) ON DELETE SET NULL,
    CONSTRAINT trainers_department_id_foreign FOREIGN KEY (department_id) REFERENCES departments(id) ON DELETE SET NULL,
    CONSTRAINT trainers_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT trainers_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS trainers_creator_id_index ON trainers (creator_id);
CREATE INDEX IF NOT EXISTS trainers_created_by_index ON trainers (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS trainers_email_unique ON trainers (email);
