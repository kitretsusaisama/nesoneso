-- Generated from database/migrations/2025_08_25_032702_create_media_directories_table.php
CREATE TABLE IF NOT EXISTS media_directories (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    slug VARCHAR(255) NOT NULL,
    parent_id BIGINT,
    creator_id BIGINT NOT NULL,
    created_by BIGINT NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT media_directories_parent_id_foreign FOREIGN KEY (parent_id) REFERENCES media_directories(id) ON DELETE CASCADE,
    CONSTRAINT media_directories_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT media_directories_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS media_directories_slug_unique ON media_directories (slug);
