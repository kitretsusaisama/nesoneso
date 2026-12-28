-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_15_000000_create_projects_table.php
CREATE TABLE IF NOT EXISTS projects (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    budget NUMERIC(10, 2),
    start_date DATE,
    end_date DATE,
    status VARCHAR(255) NOT NULL DEFAULT 'Ongoing' CHECK (status IN ('Ongoing', 'Onhold', 'Finished')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT projects_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT projects_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS projects_creator_id_index ON projects (creator_id);
CREATE INDEX IF NOT EXISTS projects_created_by_index ON projects (created_by);
