# Show every reported fact

- [x] Open a machine that two check sources report on: a "Facts (N)" heading sits under its checks, closed, with no rows shown. Verifies spec: FIG#every-reported-field
- [x] Open the list: every field shows once, with the source it came from, ordered by source then field; a list reads one item per line and a flat object as `key=value` lines. Verifies spec: FIG#every-reported-field
- [x] Two sources report the same field: the list shows the newest report's value and source, and a `null` from the newer source is not a report. Verifies spec: FIG#every-reported-field
- [x] Click a field name: the fleet figures page opens with that field already in the lookup and its spread shown. Verifies spec: FIG#fleet-spread
- [x] Open an application that reports a field no figure presents: it is in the application's facts list, and no raw "Extra data" block shows. Verifies spec: FIG#every-reported-field
- [x] Open the fleet figures page with `?field=` naming a field: the page scrolls to the lookup.
- [x] A machine that has never reported shows no Facts heading at all.
