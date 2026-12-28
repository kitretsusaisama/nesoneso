-- Generated from packages/workdo/Pos/src/Database/Migrations/2025_09_30_000003_create_pos_payments_table.php
CREATE TABLE IF NOT EXISTS pos_payments (
    id BIGSERIAL PRIMARY KEY,
    pos_id BIGINT,
    discount NUMERIC(10, 2) NOT NULL,
    amount NUMERIC(10, 2) NOT NULL,
    discount_amount NUMERIC(10, 2) NOT NULL DEFAULT 0,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT pos_payments_pos_id_foreign FOREIGN KEY (pos_id) REFERENCES pos(id) ON DELETE CASCADE,
    CONSTRAINT pos_payments_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT pos_payments_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS pos_payments_pos_id_index ON pos_payments (pos_id);
CREATE INDEX IF NOT EXISTS pos_payments_creator_id_index ON pos_payments (creator_id);
CREATE INDEX IF NOT EXISTS pos_payments_created_by_index ON pos_payments (created_by);
