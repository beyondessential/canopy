#!/usr/bin/env bash
# Fail on a `spec: ID` or `spec: ID#slug` citation in code that names no spec
# or no heading in it.
#
# Anchors come from headings, so rewording a heading silently orphans every
# citation of it; this check turns that into a failure in the same change.

set -euo pipefail

here="$(dirname "$0")"
targets="$(mktemp)"
trap 'rm -f "$targets"' EXIT
"$here/spec-slugs.sh" | cut -f1 | sort -u >"$targets"

paths=(crates private-web/src private-web/e2e migrations)
includes=(--include='*.rs' --include='*.ts' --include='*.tsx' --include='*.sh' --include='*.sql')
excludes=(--exclude-dir=target --exclude-dir=node_modules --exclude-dir=dist)
citation='spec: [A-Z][A-Z0-9]+(#[a-z0-9_-]+)?(, [A-Z][A-Z0-9]+(#[a-z0-9_-]+)?)*'

# One pass: each hit is `file:line:spec: A, B#slug`, split into its citations
# and looked up in the targets.
mapfile -t violations < <(
	{ grep -rnoE "${includes[@]}" "${excludes[@]}" "$citation" "${paths[@]}" || true; } |
		awk -v targets="$targets" '
			BEGIN { while ((getline t < targets) > 0) known[t] = 1 }
			{
				split($0, part, ":")
				where = part[1] ":" part[2]
				cites = substr($0, length(where) + 2)
				sub(/^spec: /, "", cites)
				n = split(cites, cite, /, /)
				for (i = 1; i <= n; i++) if (!(cite[i] in known)) print where ": " cite[i]
			}'
)

if ((${#violations[@]})); then
	echo "error: spec citations that resolve to no spec or heading:" >&2
	printf '  %s\n' "${violations[@]}" >&2
	cat >&2 <<'EOT'

A citation is `spec: ID` or `spec: ID#slug`, where ID is a spec's frontmatter
id under .workhorse/specs/ and slug is the anchor of one of its headings. If a
heading was reworded, update the citations to the new anchor.
EOT
	exit 1
fi
