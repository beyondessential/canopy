-- Qualify memory check links recorded by a check's bare name.
--
-- A link names a check by its presented name, which carries the application
-- type for an application check (`tamanu-central:sync`). Links were once
-- checked against the bare name alone, so an entry can hold `sync` for a check
-- the catalogue now presents qualified, and would no longer match the incidents
-- that check is filed in. A bare name is qualified where the catalogue has
-- exactly one application entry under it for that source and no entry it
-- presents bare; a bare name several application types share is left as it
-- was recorded, since nothing says which was meant.
--
-- spec: MEM#entry-contents

WITH qualified AS (
	SELECT source, check_name, min(application_type) AS application_type
	FROM check_policies
	GROUP BY source, check_name
	HAVING count(*) FILTER (WHERE subject = 'application') = 1
		AND count(*) FILTER (WHERE application_type IS NULL) = 0
)
UPDATE memory_entries AS entry
SET check_name = qualified.application_type || ':' || entry.check_name
FROM qualified
WHERE entry.check_source = qualified.source
	AND entry.check_name = qualified.check_name;

WITH qualified AS (
	SELECT source, check_name, min(application_type) AS application_type
	FROM check_policies
	GROUP BY source, check_name
	HAVING count(*) FILTER (WHERE subject = 'application') = 1
		AND count(*) FILTER (WHERE application_type IS NULL) = 0
)
UPDATE memory_entry_revisions AS revision
SET check_name = qualified.application_type || ':' || revision.check_name
FROM qualified
WHERE revision.check_source = qualified.source
	AND revision.check_name = qualified.check_name;
