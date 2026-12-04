//! What each tool needs of its caller, in one table.
//!
//! The gates in front of the interface match a principal without holding the
//! request to a permission, so the interface decides for itself. Every other
//! surface declares what a route needs beside the route; here the declaration
//! is this table, which [`CanopyMcp::call_tool`] reads before it dispatches, so
//! a tool cannot serve a caller that holds nothing for it by forgetting to ask.
//! A tool the table does not name is refused, and a test holds the table to the
//! router, so a tool added without an entry fails the build's tests rather than
//! opening.
//!
//! Spec: `.workhorse/specs/private-server/mcp.md` (id `MCP`), "Reads and writes".

use database::access::catalogue::{Noun, Verb};

/// What one tool needs: each noun it reads, and the noun it writes where it
/// writes one.
pub(crate) struct Needs {
	pub reads: &'static [Noun],
	pub writes: Option<Noun>,
}

const fn reads(reads: &'static [Noun]) -> Needs {
	Needs {
		reads,
		writes: None,
	}
}

const fn writes(noun: Noun) -> Needs {
	Needs {
		reads: &[],
		writes: Some(noun),
	}
}

/// What each tool needs, by the name the router dispatches on.
// spec: MCP#reads-and-writes
pub(crate) fn needs(tool: &str) -> Option<Needs> {
	use Noun::*;
	Some(match tool {
		// Canopy's own triage policy, which reaches no record of the fleet.
		"get_alert_triage_guidance" => reads(&[]),

		"find_servers" | "get_server" => reads(&[Applications]),
		"find_audit_entries" => reads(&[AuditLog]),
		"list_backup_runs" | "list_maintenance_runs" | "get_backup_defaults" => reads(&[Backups]),
		"fleet_summary" => reads(&[Applications, Groups, Backups]),
		"find_backup_problems" => reads(&[Backups]),
		"find_groups" | "get_group" => reads(&[Groups, Backups]),
		"find_incidents" => reads(&[Incidents]),
		"get_incident" => reads(&[Incidents, Notes]),
		"find_issues" | "get_check_stability" => reads(&[Status]),
		"get_issue" => reads(&[Status, Incidents, Notes]),
		"get_check_documentation" => reads(&[Checks]),
		"find_machines" => reads(&[Machines]),
		"get_machine" => reads(&[Machines, Backups]),
		"find_memory" | "get_memory_entry" => reads(&[IncidentMemory]),
		"get_memory_index" => reads(&[IncidentMemory, Incidents]),
		"get_notes_history" => reads(&[Notes]),
		"find_restore_replicas" | "get_restore_replica" => reads(&[RestoreReplicas]),
		"list_upgrade_plans" | "get_upgrade_plan_history" => reads(&[UpgradePlans]),
		"list_versions" | "get_version" => reads(&[Versions]),
		"find_vulnerabilities" | "get_vulnerability" => reads(&[Vulnerabilities]),

		"add_issue_note" | "add_incident_note" | "edit_note" | "delete_note" | "replace_notes" => {
			writes(Notes)
		}
		"record_memory_entry"
		| "amend_memory_entry"
		| "retire_memory_entry"
		| "restore_memory_entry" => writes(IncidentMemory),
		"record_vulnerability_decisions"
		| "withdraw_vulnerability_decisions"
		| "edit_vulnerability_decision" => writes(VulnerabilityTriageDecisions),

		_ => return None,
	})
}

/// Whether `permissions` meet what `tool` needs, or which permission is missing.
pub(crate) fn unmet(
	tool: &str,
	holds: impl Fn(Noun, Verb) -> bool,
) -> Result<Option<(Noun, Verb)>, ()> {
	let needs = needs(tool).ok_or(())?;
	for noun in needs.reads {
		if !holds(*noun, Verb::Read) {
			return Ok(Some((*noun, Verb::Read)));
		}
	}
	if let Some(noun) = needs.writes
		&& !holds(noun, Verb::Write)
	{
		return Ok(Some((noun, Verb::Write)));
	}
	Ok(None)
}
