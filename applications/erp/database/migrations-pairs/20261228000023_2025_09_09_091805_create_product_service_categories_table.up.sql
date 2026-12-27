-- Generated from packages/workdo/ProductService/src/Database/Migrations/2025_09_09_091805_create_product_service_categories_table.php
CREATE TABLE IF NOT EXISTS product_service_categories (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    color VARCHAR(255) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT product_service_categories_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id),
    CONSTRAINT product_service_categories_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS product_service_categories_creator_id_index ON product_service_categories (creator_id);
CREATE INDEX IF NOT EXISTS product_service_categories_created_by_index ON product_service_categories (created_by);
