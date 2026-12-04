# Query section and MCP page

## Notes

- Depends on P6 (access unification): the Query overview names credential kinds, principals and effective permissions as P6's access settings define them, and access tokens become fleet query agent bearer tokens under P6's Principals.
  The Query section spec carries no links into P6's specs while they are not on this branch, since the citation check would fail; add them once P6 has merged.
- The MCP access tokens settings page (`/settings/mcp-tokens`) goes with P6's credentials model, not with this card.
- Writes from the MCP page are graded by the SPA as any other page's writes are; the operator path does not check the session's safety mode itself.
