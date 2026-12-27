-- Generated from packages/workdo/ProductService/src/Database/Migrations/2025_09_11_000000_create_product_service_taxes_table.php
CREATE TABLE IF NOT EXISTS product_service_taxes (
    id BIGSERIAL PRIMARY KEY,
    tax_name VARCHAR(255) NOT NULL,
    rate NUMERIC(5, 2) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT product_service_taxes_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id),
    CONSTRAINT product_service_taxes_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS product_service_taxes_creator_id_index ON product_service_taxes (creator_id);
CREATE INDEX IF NOT EXISTS product_service_taxes_created_by_index ON product_service_taxes (created_by);
