-- Generated from packages/workdo/Account/src/Database/Migrations/2025_11_11_054834_create_expense_categories_table.php
CREATE TABLE IF NOT EXISTS expense_categories (
    id BIGSERIAL PRIMARY KEY,
    category_name VARCHAR(255) NOT NULL,
    category_code VARCHAR(255) NOT NULL,
    description VARCHAR(255),
    is_active VARCHAR(255) NOT NULL,
    gl_account_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT expense_categories_gl_account_id_foreign FOREIGN KEY (gl_account_id) REFERENCES chart_of_accounts(id) ON DELETE SET NULL,
    CONSTRAINT expense_categories_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT expense_categories_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS expense_categories_creator_id_index ON expense_categories (creator_id);
CREATE INDEX IF NOT EXISTS expense_categories_created_by_index ON expense_categories (created_by);
