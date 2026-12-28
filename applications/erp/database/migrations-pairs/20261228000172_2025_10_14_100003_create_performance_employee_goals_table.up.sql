-- Generated from packages/workdo/Performance/src/Database/Migrations/2025_10_14_100003_create_performance_employee_goals_table.php
CREATE TABLE IF NOT EXISTS performance_employee_goals (
    id BIGSERIAL PRIMARY KEY,
    employee_id BIGINT,
    goal_type_id BIGINT,
    title VARCHAR(255) NOT NULL,
    description TEXT NOT NULL,
    start_date DATE NOT NULL,
    end_date DATE NOT NULL,
    target VARCHAR(50) NOT NULL,
    progress NUMERIC(10, 2) NOT NULL DEFAULT 0,
    status VARCHAR(255) NOT NULL DEFAULT 'not_started' CHECK (status IN ('not_started', 'in_progress', 'completed', 'overdue')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT performance_employee_goals_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT performance_employee_goals_goal_type_id_foreign FOREIGN KEY (goal_type_id) REFERENCES performance_goal_types(id) ON DELETE SET NULL,
    CONSTRAINT performance_employee_goals_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT performance_employee_goals_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS performance_employee_goals_employee_id_index ON performance_employee_goals (employee_id);
CREATE INDEX IF NOT EXISTS performance_employee_goals_goal_type_id_index ON performance_employee_goals (goal_type_id);
CREATE INDEX IF NOT EXISTS performance_employee_goals_creator_id_index ON performance_employee_goals (creator_id);
CREATE INDEX IF NOT EXISTS performance_employee_goals_created_by_index ON performance_employee_goals (created_by);
