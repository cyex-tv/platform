-- Messages staff write to chosen accounts (ADR 0123). Additive: two new tables and three
-- permissions for the built-in Admin role.
--
-- One row per message, one per account it went to. `types` says where it shows: `banner` (the line
-- under the header until closed), `popup` (a window the next time the site opens, until closed)
-- and `inbox` (also a notification of kind `staff.message`, whose ID the recipient row keeps).
-- `show_sender` false: the recipients read that it came from cyex.tv and never who wrote it.
CREATE TABLE staff_messages (
    id           uuid PRIMARY KEY,
    tone         text NOT NULL CHECK (tone IN ('info', 'warning')),
    types        text[] NOT NULL
        CHECK (types <@ ARRAY['banner', 'popup', 'inbox']::text[] AND cardinality(types) BETWEEN 1 AND 3),
    title        text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 80),
    body         text NOT NULL CHECK (char_length(body) BETWEEN 1 AND 1000),
    show_sender  boolean NOT NULL,
    created_by   uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    withdrawn_at timestamptz,
    withdrawn_by uuid REFERENCES accounts (id) ON DELETE SET NULL
);
CREATE INDEX staff_messages_sender ON staff_messages (created_by, created_at DESC);

CREATE TABLE staff_message_recipients (
    message_id       uuid NOT NULL REFERENCES staff_messages (id) ON DELETE CASCADE,
    account_id       uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    -- The inbox item, while there is one.
    notification_id  uuid,
    banner_closed_at timestamptz,
    popup_closed_at  timestamptz,
    PRIMARY KEY (message_id, account_id)
);
CREATE INDEX staff_message_recipients_account ON staff_message_recipients (account_id, message_id DESC);

-- `users.message`: write to accounts. `users.messages_view`: see what was sent, to whom and who
-- wrote it. `users.messages_withdraw`: take a message back. The built-in Admin role, which starts
-- with every permission, gets them; no other role changes.
INSERT INTO role_permissions (role_id, permission)
SELECT r.id, p FROM roles r, unnest(ARRAY['users.message', 'users.messages_view', 'users.messages_withdraw']) p
WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;
