-- Generated from packages/workdo/Performance/src/Database/Migrations/2025_10_14_100007_create_performance_employee_reviews_table.php
CREATE TABLE IF NOT EXISTS performance_employee_reviews (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT,
    reviewer_id BIGINT,
    review_cycle_id BIGINT,
    review_date DATE NOT NULL,
    completion_date DATE,
    rating VARCHAR(255),
    pros TEXT,
    cons TEXT,
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'in_progress', 'completed', 'cancelled')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT performance_employee_reviews_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT performance_employee_reviews_reviewer_id_foreign FOREIGN KEY (reviewer_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT performance_employee_reviews_review_cycle_id_foreign FOREIGN KEY (review_cycle_id) REFERENCES performance_review_cycles(id) ON DELETE CASCADE,
    CONSTRAINT performance_employee_reviews_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT performance_employee_reviews_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS performance_employee_reviews_user_id_index ON performance_employee_reviews (user_id);
CREATE INDEX IF NOT EXISTS performance_employee_reviews_reviewer_id_index ON performance_employee_reviews (reviewer_id);
CREATE INDEX IF NOT EXISTS performance_employee_reviews_review_cycle_id_index ON performance_employee_reviews (review_cycle_id);
CREATE INDEX IF NOT EXISTS performance_employee_reviews_creator_id_index ON performance_employee_reviews (creator_id);
CREATE INDEX IF NOT EXISTS performance_employee_reviews_created_by_index ON performance_employee_reviews (created_by);
