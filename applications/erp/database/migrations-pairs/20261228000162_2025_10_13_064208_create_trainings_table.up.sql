-- Generated from packages/workdo/Training/src/Database/Migrations/2025_10_13_064208_create_trainings_table.php
CREATE TABLE IF NOT EXISTS trainings (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    description TEXT,
    training_type_id BIGINT,
    trainer_id BIGINT,
    branch_id BIGINT,
    department_id BIGINT,
    start_date DATE NOT NULL,
    end_date DATE NOT NULL,
    location VARCHAR(255),
    max_participants INTEGER,
    cost NUMERIC(10, 2),
    status VARCHAR(255) NOT NULL DEFAULT 'scheduled' CHECK (status IN ('scheduled', 'ongoing', 'completed', 'cancelled')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT trainings_training_type_id_foreign FOREIGN KEY (training_type_id) REFERENCES training_types(id) ON DELETE SET NULL,
    CONSTRAINT trainings_trainer_id_foreign FOREIGN KEY (trainer_id) REFERENCES trainers(id) ON DELETE SET NULL,
    CONSTRAINT trainings_branch_id_foreign FOREIGN KEY (branch_id) REFERENCES branches(id) ON DELETE SET NULL,
    CONSTRAINT trainings_department_id_foreign FOREIGN KEY (department_id) REFERENCES departments(id) ON DELETE SET NULL,
    CONSTRAINT trainings_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT trainings_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS trainings_creator_id_index ON trainings (creator_id);
CREATE INDEX IF NOT EXISTS trainings_created_by_index ON trainings (created_by);
