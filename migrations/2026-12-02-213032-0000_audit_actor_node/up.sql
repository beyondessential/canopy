-- A principal other than a person is an actor too, named by its identifier, its
-- name and its kind (spec ACC#requests), with the tailnet node that made the
-- request where a tailnet tag credential matched it: a tag names no one node.
ALTER TABLE audit_entries ADD COLUMN actor_node TEXT;

ALTER TABLE audit_entries DROP CONSTRAINT audit_entries_actor_kind_check;
ALTER TABLE audit_entries ADD CONSTRAINT audit_entries_actor_kind_check
	CHECK (actor_kind IN ('operator', 'device', 'token', 'principal', 'canopy'));
ALTER TABLE audit_entries ADD CONSTRAINT audit_entries_principal_check CHECK (
	actor_kind <> 'principal' OR (
		actor_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
		AND actor_name IS NOT NULL AND actor_role IS NOT NULL
	)
);

-- Settling an entry changes only its outcome and its detail, which holds for the
-- node as for the rest of the actor.
CREATE OR REPLACE FUNCTION audit_entries_guard() RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'audit entries are never deleted; they leave by dropping a partition'
            USING ERRCODE = 'restrict_violation';
    END IF;

    IF OLD.outcome IS DISTINCT FROM 'pending' THEN
        RAISE EXCEPTION 'only a pending audit entry can be settled'
            USING ERRCODE = 'restrict_violation';
    END IF;

    IF NEW.outcome IS NULL OR NEW.outcome NOT IN ('done', 'failed') THEN
        RAISE EXCEPTION 'an audit entry is settled as done or failed'
            USING ERRCODE = 'restrict_violation';
    END IF;

    IF clock_timestamp() >= OLD.recorded_at + interval '1 hour' THEN
        RAISE EXCEPTION 'this audit entry lapsed unsettled and can no longer be settled'
            USING ERRCODE = 'restrict_violation';
    END IF;

    IF (NEW.id, NEW.recorded_at, NEW.retention, NEW.actor_kind, NEW.actor_id, NEW.actor_name,
        NEW.actor_role, NEW.actor_application_id, NEW.actor_node, NEW.action, NEW.records)
       IS DISTINCT FROM
       (OLD.id, OLD.recorded_at, OLD.retention, OLD.actor_kind, OLD.actor_id, OLD.actor_name,
        OLD.actor_role, OLD.actor_application_id, OLD.actor_node, OLD.action, OLD.records)
    THEN
        RAISE EXCEPTION 'settling an audit entry changes only its outcome and its detail'
            USING ERRCODE = 'restrict_violation';
    END IF;

    IF EXISTS (
        SELECT 1 FROM jsonb_each(OLD.detail) AS kept
        WHERE NEW.detail -> kept.key IS DISTINCT FROM kept.value
    ) THEN
        RAISE EXCEPTION 'settling an audit entry only adds to its detail'
            USING ERRCODE = 'restrict_violation';
    END IF;

    NEW.settled_at := now();
    RETURN NEW;
END;
$$;
