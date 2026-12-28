-- Generated from database/migrations/2025_08_25_032809_create_media_table.php
CREATE TABLE IF NOT EXISTS media (
    id BIGSERIAL PRIMARY KEY,
    model_type VARCHAR(255) NOT NULL,
    model_id BIGINT NOT NULL,
    uuid UUID,
    collection_name VARCHAR(255) NOT NULL,
    name VARCHAR(255) NOT NULL,
    file_name VARCHAR(255) NOT NULL,
    mime_type VARCHAR(255),
    disk VARCHAR(255) NOT NULL,
    conversions_disk VARCHAR(255),
    size BIGINT NOT NULL,
    manipulations JSONB NOT NULL,
    custom_properties JSONB NOT NULL,
    generated_conversions JSONB NOT NULL,
    responsive_images JSONB NOT NULL,
    order_column INTEGER,
    directory_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT media_directory_id_foreign FOREIGN KEY (directory_id) REFERENCES media_directories(id) ON DELETE SET NULL,
    CONSTRAINT media_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT media_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS media_model_type_model_id_index ON media (model_type, model_id);
CREATE INDEX IF NOT EXISTS media_order_column_index ON media (order_column);
CREATE INDEX IF NOT EXISTS media_creator_id_index ON media (creator_id);
CREATE INDEX IF NOT EXISTS media_created_by_index ON media (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS media_uuid_unique ON media (uuid);
