-- Generated from packages/workdo/ProductService/src/Database/Migrations/2025_09_13_000000_create_warehouse_stocks_table.php
CREATE TABLE IF NOT EXISTS warehouse_stocks (
    id BIGSERIAL PRIMARY KEY,
    product_id BIGINT NOT NULL,
    warehouse_id BIGINT NOT NULL,
    quantity NUMERIC(15, 2) NOT NULL DEFAULT 0,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT warehouse_stocks_product_id_foreign FOREIGN KEY (product_id) REFERENCES product_service_items(id) ON DELETE CASCADE,
    CONSTRAINT warehouse_stocks_warehouse_id_foreign FOREIGN KEY (warehouse_id) REFERENCES warehouses(id) ON DELETE CASCADE
);
