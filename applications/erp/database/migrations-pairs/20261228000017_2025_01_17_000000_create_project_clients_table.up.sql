-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_17_000000_create_project_clients_table.php
CREATE TABLE IF NOT EXISTS project_clients (
    id BIGSERIAL PRIMARY KEY,
    project_id BIGINT NOT NULL,
    client_id BIGINT NOT NULL,
    CONSTRAINT project_clients_project_id_foreign FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT project_clients_client_id_foreign FOREIGN KEY (client_id) REFERENCES users(id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS project_clients_project_id_client_id_unique ON project_clients (project_id, client_id);
