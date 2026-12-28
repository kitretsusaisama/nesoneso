-- Generated from packages/workdo/ZoomMeeting/src/Database/Migrations/2025_09_19_180914_create_zoom_meetings_table.php
CREATE TABLE IF NOT EXISTS zoom_meetings (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    description TEXT,
    meeting_id VARCHAR(255),
    meeting_password VARCHAR(255),
    start_url TEXT,
    join_url TEXT,
    start_time TIMESTAMP(0) WITHOUT TIME ZONE,
    duration INTEGER,
    host_video BOOLEAN NOT NULL DEFAULT FALSE,
    participant_video BOOLEAN NOT NULL DEFAULT FALSE,
    waiting_room BOOLEAN NOT NULL DEFAULT FALSE,
    recording BOOLEAN NOT NULL DEFAULT FALSE,
    status VARCHAR(255) NOT NULL DEFAULT 'Scheduled',
    participants JSONB,
    host_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT zoom_meetings_host_id_foreign FOREIGN KEY (host_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT zoom_meetings_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT zoom_meetings_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS zoom_meetings_creator_id_index ON zoom_meetings (creator_id);
CREATE INDEX IF NOT EXISTS zoom_meetings_created_by_index ON zoom_meetings (created_by);
