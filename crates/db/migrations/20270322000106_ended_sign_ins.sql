-- Signing out ends a session and leaves its row for the worker's clean-up (`sessions::ENDED`): an
-- app's session can have thousands of used refresh tokens, which would all go with the row in the
-- request that ends it. A deleted app's sessions end the same way. Codes and device grants are few
-- and go at once, as before.
CREATE OR REPLACE FUNCTION developer_app_gone() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    UPDATE sessions SET expires_at = created_at + interval '1 microsecond'
     WHERE app_client_id = OLD.client_id AND expires_at > now();
    DELETE FROM app_auth_codes WHERE client_id = OLD.client_id;
    DELETE FROM app_device_grants WHERE client_id = OLD.client_id;
    RETURN OLD;
END;
$$;
