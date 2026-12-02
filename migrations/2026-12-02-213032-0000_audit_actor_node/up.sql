-- The tailnet node that made a request matched by a tailnet tag credential, which
-- names no one node (spec ACC#requests). Null for an actor that is not a
-- principal matched that way.
ALTER TABLE audit_entries ADD COLUMN actor_node TEXT;
