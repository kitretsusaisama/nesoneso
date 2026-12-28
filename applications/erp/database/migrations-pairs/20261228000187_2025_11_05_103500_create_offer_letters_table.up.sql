-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_103500_create_offer_letters_table.php
CREATE TABLE IF NOT EXISTS offer_letters (
    id BIGSERIAL PRIMARY KEY,
    lang VARCHAR(10) NOT NULL,
    content TEXT NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT offer_letters_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT offer_letters_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS offer_letters_creator_id_index ON offer_letters (creator_id);
CREATE INDEX IF NOT EXISTS offer_letters_created_by_index ON offer_letters (created_by);
