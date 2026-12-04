-- A key is retired for a DNS name once a key Canopy was first asked to certify
-- after it has had a certificate issued for that name. A retired key's
-- certificate is not renewed and its order is not worked.
ALTER TABLE application_certificates ADD COLUMN retired_at TIMESTAMPTZ;

UPDATE application_certificates AS older
SET
	retired_at = newer.first_issued_at,
	state = CASE
		WHEN older.state = 'pending' AND older.chain IS NOT NULL THEN 'issued'
		WHEN older.state = 'pending' THEN 'failed'
		ELSE older.state
	END,
	renewing = CASE WHEN older.state = 'pending' THEN false ELSE older.renewing END,
	last_error = CASE WHEN older.state = 'pending' THEN NULL ELSE older.last_error END
FROM (
	SELECT o.id, min(n.issued_at) AS first_issued_at
	FROM application_certificates o
	JOIN application_certificates n
		ON n.name = o.name
		AND n.id <> o.id
		AND n.created_at > o.created_at
		AND n.issued_at IS NOT NULL
	GROUP BY o.id
) AS newer
WHERE older.id = newer.id;
