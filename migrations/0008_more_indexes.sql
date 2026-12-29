CREATE INDEX projects_owner ON projects (owner_id);
CREATE INDEX tasks_section ON tasks (section_id);
CREATE INDEX tasks_assignee ON tasks (assignee_id);
CREATE INDEX deleted_tasks_project ON deleted_tasks (project_id);
