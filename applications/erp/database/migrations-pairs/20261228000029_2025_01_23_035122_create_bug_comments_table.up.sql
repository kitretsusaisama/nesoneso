-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_23_035122_create_bug_comments_table.php
CREATE TABLE IF NOT EXISTS bug_comments (
    id BIGSERIAL PRIMARY KEY,
    bug_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL,
    comment TEXT NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT bug_comments_bug_id_foreign FOREIGN KEY (bug_id) REFERENCES project_bugs(id) ON DELETE CASCADE,
    CONSTRAINT bug_comments_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
