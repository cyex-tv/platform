-- What a person allowed an app is kept with every sign-in (ADR 0083): a registered app's session
-- no longer picks up scopes its developer adds later. Sessions made before get the scopes their
-- app has today.
ALTER TABLE app_auth_codes ADD COLUMN scopes text[];

UPDATE sessions s
   SET app_scopes = d.scopes
  FROM developer_apps d
 WHERE s.app_client_id = d.client_id AND s.app_scopes IS NULL;

-- The audit log names a custom code by its first characters, as the batch list does for others.
UPDATE audit_log
   SET after_json = jsonb_set(after_json, '{custom_code}',
                              to_jsonb(left(after_json ->> 'custom_code', 2) || '…'))
 WHERE action = 'code_batch.created' AND after_json ->> 'custom_code' IS NOT NULL;
