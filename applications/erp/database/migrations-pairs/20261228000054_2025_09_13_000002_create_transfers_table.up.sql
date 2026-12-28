-- Generated from database/migrations/2025_09_13_000002_create_transfers_table.php
CREATE TABLE IF NOT EXISTS transfers (
    id BIGSERIAL PRIMARY KEY,
    from_warehouse BIGINT,
    to_warehouse BIGINT,
    product_id BIGINT,
    quantity NUMERIC(15, 2) NOT NULL,
    date DATE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT transfers_from_warehouse_foreign FOREIGN KEY (from_warehouse) REFERENCES warehouses(id) ON DELETE CASCADE,
    CONSTRAINT transfers_to_warehouse_foreign FOREIGN KEY (to_warehouse) REFERENCES warehouses(id) ON DELETE CASCADE,
    CONSTRAINT transfers_product_id_foreign FOREIGN KEY (product_id) REFERENCES product_service_items(id) ON DELETE CASCADE,
    CONSTRAINT transfers_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT transfers_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS transfers_from_warehouse_index ON transfers (from_warehouse);
CREATE INDEX IF NOT EXISTS transfers_to_warehouse_index ON transfers (to_warehouse);
CREATE INDEX IF NOT EXISTS transfers_product_id_index ON transfers (product_id);
CREATE INDEX IF NOT EXISTS transfers_creator_id_index ON transfers (creator_id);
CREATE INDEX IF NOT EXISTS transfers_created_by_index ON transfers (created_by);
