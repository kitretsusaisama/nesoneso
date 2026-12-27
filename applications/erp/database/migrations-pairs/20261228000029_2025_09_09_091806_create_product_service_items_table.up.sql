-- Generated from packages/workdo/ProductService/src/Database/Migrations/2025_09_09_091806_create_product_service_items_table.php
CREATE TABLE IF NOT EXISTS product_service_items (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    sku VARCHAR(255),
    tax_ids JSONB,
    category_id BIGINT,
    description TEXT,
    long_description TEXT,
    sale_price NUMERIC(10, 2),
    purchase_price NUMERIC(10, 2),
    unit VARCHAR(255),
    image VARCHAR(255),
    images JSONB,
    type VARCHAR(255),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT product_service_items_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id),
    CONSTRAINT product_service_items_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT product_service_items_category_id_foreign FOREIGN KEY (category_id) REFERENCES product_service_categories(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS product_service_items_category_id_index ON product_service_items (category_id);
CREATE INDEX IF NOT EXISTS product_service_items_creator_id_index ON product_service_items (creator_id);
CREATE INDEX IF NOT EXISTS product_service_items_created_by_index ON product_service_items (created_by);
