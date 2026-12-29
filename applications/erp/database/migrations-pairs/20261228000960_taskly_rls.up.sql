-- WorkDo Taskly tenant isolation. Existing Laravel columns are unchanged.
ALTER TABLE projects ENABLE ROW LEVEL SECURITY;
ALTER TABLE projects FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS projects_tenant_isolation ON projects;
CREATE POLICY projects_tenant_isolation ON projects
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE task_stages ENABLE ROW LEVEL SECURITY;
ALTER TABLE task_stages FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS task_stages_tenant_isolation ON task_stages;
CREATE POLICY task_stages_tenant_isolation ON task_stages
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE bug_stages ENABLE ROW LEVEL SECURITY;
ALTER TABLE bug_stages FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS bug_stages_tenant_isolation ON bug_stages;
CREATE POLICY bug_stages_tenant_isolation ON bug_stages
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE project_tasks ENABLE ROW LEVEL SECURITY;
ALTER TABLE project_tasks FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS project_tasks_tenant_isolation ON project_tasks;
CREATE POLICY project_tasks_tenant_isolation ON project_tasks
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE project_bugs ENABLE ROW LEVEL SECURITY;
ALTER TABLE project_bugs FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS project_bugs_tenant_isolation ON project_bugs;
CREATE POLICY project_bugs_tenant_isolation ON project_bugs
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE project_users ENABLE ROW LEVEL SECURITY;
ALTER TABLE project_users FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS project_users_tenant_isolation ON project_users;
CREATE POLICY project_users_tenant_isolation ON project_users
    USING (EXISTS (SELECT 1 FROM projects p WHERE p.id = project_users.project_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM projects p WHERE p.id = project_users.project_id AND p.created_by = erp_current_company_id()));

ALTER TABLE project_clients ENABLE ROW LEVEL SECURITY;
ALTER TABLE project_clients FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS project_clients_tenant_isolation ON project_clients;
CREATE POLICY project_clients_tenant_isolation ON project_clients
    USING (EXISTS (SELECT 1 FROM projects p WHERE p.id = project_clients.project_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM projects p WHERE p.id = project_clients.project_id AND p.created_by = erp_current_company_id()));

ALTER TABLE project_milestones ENABLE ROW LEVEL SECURITY;
ALTER TABLE project_milestones FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS project_milestones_tenant_isolation ON project_milestones;
CREATE POLICY project_milestones_tenant_isolation ON project_milestones
    USING (EXISTS (SELECT 1 FROM projects p WHERE p.id = project_milestones.project_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM projects p WHERE p.id = project_milestones.project_id AND p.created_by = erp_current_company_id()));

ALTER TABLE task_comments ENABLE ROW LEVEL SECURITY;
ALTER TABLE task_comments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS task_comments_tenant_isolation ON task_comments;
CREATE POLICY task_comments_tenant_isolation ON task_comments
    USING (EXISTS (SELECT 1 FROM project_tasks t WHERE t.id = task_comments.task_id AND t.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM project_tasks t WHERE t.id = task_comments.task_id AND t.created_by = erp_current_company_id()));

ALTER TABLE task_subtasks ENABLE ROW LEVEL SECURITY;
ALTER TABLE task_subtasks FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS task_subtasks_tenant_isolation ON task_subtasks;
CREATE POLICY task_subtasks_tenant_isolation ON task_subtasks
    USING (EXISTS (SELECT 1 FROM project_tasks t WHERE t.id = task_subtasks.task_id AND t.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM project_tasks t WHERE t.id = task_subtasks.task_id AND t.created_by = erp_current_company_id()));

ALTER TABLE bug_comments ENABLE ROW LEVEL SECURITY;
ALTER TABLE bug_comments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS bug_comments_tenant_isolation ON bug_comments;
CREATE POLICY bug_comments_tenant_isolation ON bug_comments
    USING (EXISTS (SELECT 1 FROM project_bugs b WHERE b.id = bug_comments.bug_id AND b.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM project_bugs b WHERE b.id = bug_comments.bug_id AND b.created_by = erp_current_company_id()));

ALTER TABLE project_files ENABLE ROW LEVEL SECURITY;
ALTER TABLE project_files FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS project_files_tenant_isolation ON project_files;
CREATE POLICY project_files_tenant_isolation ON project_files
    USING (EXISTS (SELECT 1 FROM projects p WHERE p.id = project_files.project_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM projects p WHERE p.id = project_files.project_id AND p.created_by = erp_current_company_id()));

ALTER TABLE project_activity_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE project_activity_logs FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS project_activity_logs_tenant_isolation ON project_activity_logs;
CREATE POLICY project_activity_logs_tenant_isolation ON project_activity_logs
    USING (EXISTS (SELECT 1 FROM projects p WHERE p.id = project_activity_logs.project_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM projects p WHERE p.id = project_activity_logs.project_id AND p.created_by = erp_current_company_id()));

