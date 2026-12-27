-- Generated from packages/workdo/ProductService/src/Database/Migrations/2025_09_12_000000_create_product_service_units_table.php
CREATE TABLE IF NOT EXISTS product_service_units (
    id BIGSERIAL PRIMARY KEY,
    unit_name VARCHAR(255) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT product_service_units_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id),
    CONSTRAINT product_service_units_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS product_service_units_creator_id_index ON product_service_units (creator_id);
CREATE INDEX IF NOT EXISTS product_service_units_created_by_index ON product_service_units (created_by);
