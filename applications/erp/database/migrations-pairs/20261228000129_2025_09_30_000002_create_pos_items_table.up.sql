-- Generated from packages/workdo/Pos/src/Database/Migrations/2025_09_30_000002_create_pos_items_table.php
CREATE TABLE IF NOT EXISTS pos_items (
    id BIGSERIAL PRIMARY KEY,
    pos_id BIGINT,
    product_id BIGINT,
    quantity NUMERIC(8, 2) NOT NULL,
    price NUMERIC(10, 2) NOT NULL,
    subtotal NUMERIC(10, 2) NOT NULL,
    tax_ids JSONB,
    tax_amount NUMERIC(10, 2) NOT NULL DEFAULT 0,
    total_amount NUMERIC(10, 2) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT pos_items_pos_id_foreign FOREIGN KEY (pos_id) REFERENCES pos(id) ON DELETE CASCADE,
    CONSTRAINT pos_items_product_id_foreign FOREIGN KEY (product_id) REFERENCES product_service_items(id) ON DELETE CASCADE,
    CONSTRAINT pos_items_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT pos_items_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS pos_items_pos_id_index ON pos_items (pos_id);
CREATE INDEX IF NOT EXISTS pos_items_product_id_index ON pos_items (product_id);
CREATE INDEX IF NOT EXISTS pos_items_creator_id_index ON pos_items (creator_id);
CREATE INDEX IF NOT EXISTS pos_items_created_by_index ON pos_items (created_by);
