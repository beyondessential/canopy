# Query section and MCP page

## Notes

- P6 (access unification) has merged: access tokens are fleet query agent bearer tokens under Principals, and the Query overview names credential kinds as ACC does.
- The SQL playground is held to its own catalogue noun, Read on SQL playground, which the seeded `everyone` role leaves out. Existing instances need the noun added to the seeded `admin` role's permissions, as a seeding change alongside the catalogue's code.
- Writes from the MCP page are graded on the page's controls only; the fleet query interface holds no sessions, so the operator path admits writes by the caller's permissions alone.
