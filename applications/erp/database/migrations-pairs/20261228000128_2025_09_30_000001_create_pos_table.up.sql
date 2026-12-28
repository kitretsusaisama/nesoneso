-- Generated from packages/workdo/Pos/src/Database/Migrations/2025_09_30_000001_create_pos_table.php
CREATE TABLE IF NOT EXISTS pos (
    id BIGSERIAL PRIMARY KEY,
    sale_number VARCHAR(255) NOT NULL,
    customer_id BIGINT,
    warehouse_id BIGINT,
    pos_date DATE NOT NULL,
    status VARCHAR(255) NOT NULL DEFAULT 'completed' CHECK (status IN ('completed', 'pending', 'cancelled')),
    bank_account_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT pos_bank_account_id_foreign FOREIGN KEY (bank_account_id) REFERENCES bank_accounts(id) ON DELETE SET NULL,
    CONSTRAINT pos_customer_id_foreign FOREIGN KEY (customer_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT pos_warehouse_id_foreign FOREIGN KEY (warehouse_id) REFERENCES warehouses(id) ON DELETE CASCADE,
    CONSTRAINT pos_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT pos_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS pos_customer_id_index ON pos (customer_id);
CREATE INDEX IF NOT EXISTS pos_warehouse_id_index ON pos (warehouse_id);
CREATE INDEX IF NOT EXISTS pos_creator_id_index ON pos (creator_id);
CREATE INDEX IF NOT EXISTS pos_created_by_index ON pos (created_by);
