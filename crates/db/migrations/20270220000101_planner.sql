CREATE TABLE planner_tasks (
    id uuid PRIMARY KEY,
    title text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 160),
    notes text NOT NULL CHECK (char_length(notes) <= 4000),
    milestone text NOT NULL CHECK (char_length(milestone) <= 80),
    assignee_id uuid REFERENCES accounts(id) ON DELETE SET NULL,
    assignee_name text NOT NULL CHECK (char_length(assignee_name) <= 80),
    CHECK (assignee_id IS NULL OR assignee_name = ''),
    deadline date,
    status text NOT NULL CHECK (status IN ('todo','doing','blocked','done')),
    revision integer NOT NULL DEFAULT 1
);

INSERT INTO role_permissions (role_id, permission)
SELECT r.id, p.permission FROM roles r CROSS JOIN (VALUES ('planner.view'), ('planner.manage')) p(permission)
WHERE r.system = 'admin' ON CONFLICT DO NOTHING;
