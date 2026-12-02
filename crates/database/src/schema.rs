// @generated automatically by Diesel CLI.

pub mod sql_types {
	#[derive(diesel::query_builder::QueryId, diesel::sql_types::SqlType)]
	#[diesel(postgres_type(name = "access_level"))]
	pub struct AccessLevel;

	#[derive(diesel::query_builder::QueryId, diesel::sql_types::SqlType)]
	#[diesel(postgres_type(name = "tsvector", schema = "pg_catalog"))]
	pub struct Tsvector;
}

diesel::table! {
	use diesel::sql_types::*;
	use super::sql_types::AccessLevel;

	access_list_entries (level, login) {
		level -> AccessLevel,
		login -> Text,
		created_at -> Timestamptz,
	}
}

diesel::table! {
	ansible_catalogue (id) {
		id -> Bool,
		document -> Nullable<Jsonb>,
		digest -> Nullable<Text>,
		source_commit -> Nullable<Text>,
		read_at -> Nullable<Timestamptz>,
		first_checked_at -> Timestamptz,
		checked_at -> Timestamptz,
		problem -> Nullable<Text>,
		problem_detail -> Nullable<Text>,
	}
}

diesel::table! {
	ansible_leases (id) {
		id -> Uuid,
		server_group_id -> Uuid,
		rank -> Text,
		intent -> Text,
		held_by -> Nullable<Text>,
		note -> Nullable<Text>,
		taken_at -> Timestamptz,
		expires_at -> Timestamptz,
		released_at -> Nullable<Timestamptz>,
		released_by -> Nullable<Text>,
		playbook -> Nullable<Text>,
		limit_pattern -> Nullable<Text>,
		limited_to -> Nullable<Array<Nullable<Uuid>>>,
		tags -> Array<Nullable<Text>>,
		skip_tags -> Array<Nullable<Text>>,
		assignments -> Jsonb,
		started_at -> Nullable<Timestamptz>,
		release_reason -> Nullable<Text>,
	}
}

diesel::table! {
	ansible_secret_values_held (entry_id) {
		entry_id -> Uuid,
		server_group_id -> Nullable<Uuid>,
		rank -> Nullable<Text>,
		machine_id -> Nullable<Uuid>,
		name -> Text,
		held_until -> Timestamptz,
		created_at -> Timestamptz,
	}
}

diesel::table! {
	ansible_variables (id) {
		id -> Uuid,
		server_group_id -> Nullable<Uuid>,
		rank -> Nullable<Text>,
		machine_id -> Nullable<Uuid>,
		name -> Text,
		value -> Nullable<Jsonb>,
		is_secret -> Bool,
		set_by -> Nullable<Text>,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
	}
}

diesel::table! {
	application_certificate_names (id) {
		id -> Uuid,
		application_id -> Uuid,
		name -> Text,
		created_at -> Timestamptz,
	}
}

diesel::table! {
	application_certificates (id) {
		id -> Uuid,
		application_id -> Uuid,
		name -> Text,
		key_fingerprint -> Text,
		csr -> Bytea,
		state -> Text,
		chain -> Nullable<Text>,
		not_after -> Nullable<Timestamptz>,
		issued_at -> Nullable<Timestamptz>,
		renewing -> Bool,
		attempts -> Int4,
		next_attempt_at -> Timestamptz,
		last_error -> Nullable<Text>,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		profile -> Nullable<Text>,
		renew_after -> Nullable<Timestamptz>,
		revoked_at -> Nullable<Timestamptz>,
		revoked_by -> Nullable<Text>,
		revocation_reason -> Nullable<Text>,
		retired_at -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	application_names (id) {
		id -> Uuid,
		application_id -> Uuid,
		name -> Text,
		addresses -> Array<Nullable<Inet>>,
		published_addresses -> Array<Nullable<Inet>>,
		published_at -> Nullable<Timestamptz>,
		last_error -> Nullable<Text>,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
	}
}

diesel::table! {
	application_reported_detail (application_id, source) {
		application_id -> Uuid,
		source -> Text,
		extra -> Jsonb,
		version -> Nullable<Text>,
		reported_at -> Timestamptz,
		version_reported_at -> Nullable<Timestamptz>,
		capabilities -> Array<Nullable<Text>>,
	}
}

diesel::table! {
	applications (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		name -> Nullable<Text>,
		rank -> Nullable<Text>,
		host -> Nullable<Text>,
		cloud -> Nullable<Bool>,
		geolocation -> Nullable<Array<Nullable<Float8>>>,
		alert_when_down_for -> Interval,
		group_id -> Nullable<Uuid>,
		notes -> Text,
		tags -> Jsonb,
		public_name -> Nullable<Text>,
		is_monitored -> Bool,
		deleted_at -> Nullable<Timestamptz>,
		registered_at -> Nullable<Timestamptz>,
		may_manage_dns -> Bool,
		may_manage_tls -> Bool,
		certificate_profile -> Nullable<Text>,
		name_management_paused_at -> Nullable<Timestamptz>,
		name_management_paused_by -> Nullable<Text>,
		name_management_pause_reason -> Nullable<Text>,
		machine_id -> Nullable<Uuid>,
		#[sql_name = "type"]
		type_ -> Text,
		reported_key -> Nullable<Text>,
		kubernetes_cluster_id -> Nullable<Uuid>,
	}
}

diesel::table! {
	artifacts (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		version_id -> Nullable<Uuid>,
		artifact_type -> Text,
		platform -> Text,
		download_url -> Nullable<Text>,
		device_id -> Nullable<Uuid>,
		version_range_pattern -> Nullable<Text>,
		group_id -> Nullable<Uuid>,
		content_type -> Nullable<Text>,
		digest -> Nullable<Bytea>,
		run_id -> Nullable<Uuid>,
		rank -> Nullable<Text>,
	}
}

diesel::table! {
	audit_entries (id, recorded_at, retention) {
		id -> Uuid,
		recorded_at -> Timestamptz,
		retention -> Text,
		actor_kind -> Text,
		actor_id -> Text,
		actor_name -> Nullable<Text>,
		actor_role -> Nullable<Text>,
		actor_application_id -> Nullable<Uuid>,
		action -> Text,
		records -> Jsonb,
		detail -> Jsonb,
		outcome -> Nullable<Text>,
		settled_at -> Nullable<Timestamptz>,
		actor_node -> Nullable<Text>,
	}
}

diesel::table! {
	backup_archiving_schedules (id) {
		id -> Int8,
		layer -> Text,
		#[sql_name = "type"]
		type_ -> Text,
		group_id -> Nullable<Uuid>,
		machine_id -> Nullable<Uuid>,
		interval -> Nullable<Interval>,
		cron -> Nullable<Text>,
		zone -> Nullable<Text>,
		updated_at -> Timestamptz,
	}
}

diesel::table! {
	backup_credential_issuances (id) {
		id -> Int8,
		device_id -> Uuid,
		group_id -> Uuid,
		#[sql_name = "type"]
		type_ -> Text,
		issued_at -> Timestamptz,
		expires_at -> Timestamptz,
		purpose -> Text,
		sts_assumed_role -> Text,
		sts_request_id -> Nullable<Text>,
		access_key_id -> Nullable<Text>,
		bucket -> Text,
		prefix -> Text,
		run_id -> Nullable<Uuid>,
	}
}

diesel::table! {
	backup_maintenance_runs (id) {
		id -> Int8,
		group_id -> Uuid,
		kind -> Text,
		started_at -> Timestamptz,
		finished_at -> Nullable<Timestamptz>,
		outcome -> Nullable<Text>,
		error -> Nullable<Text>,
		bytes_reclaimed -> Nullable<Int8>,
	}
}

diesel::table! {
	backup_recovery_verifications (id) {
		id -> Int8,
		verified_at -> Timestamptz,
		recipients -> Jsonb,
	}
}

diesel::table! {
	backup_repo_observed_snapshots (group_id, snapshot_id) {
		group_id -> Uuid,
		snapshot_id -> Text,
		source -> Text,
		snapshot_at -> Nullable<Timestamptz>,
		observed_at -> Timestamptz,
		system_identifier -> Nullable<Text>,
		wal_timeline -> Nullable<Int8>,
		wal_start -> Nullable<Text>,
		wal_segment_size -> Nullable<Int8>,
	}
}

diesel::table! {
	backup_repo_snapshots (group_id, source) {
		group_id -> Uuid,
		source -> Text,
		machine_id -> Nullable<Uuid>,
		#[sql_name = "type"]
		type_ -> Nullable<Text>,
		latest_snapshot_at -> Nullable<Timestamptz>,
		observed_at -> Timestamptz,
	}
}

diesel::table! {
	backup_repo_stats (group_id) {
		group_id -> Uuid,
		snapshot_count -> Nullable<Int4>,
		source_count -> Nullable<Int4>,
		logical_bytes -> Nullable<Int8>,
		physical_bytes -> Nullable<Int8>,
		bucket_bytes -> Nullable<Int8>,
		observed_at -> Timestamptz,
		bucket_bytes_observed_at -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	backup_requests (machine_id, type_) {
		machine_id -> Uuid,
		#[sql_name = "type"]
		type_ -> Text,
		requested_at -> Timestamptz,
		requested_by -> Nullable<Text>,
	}
}

diesel::table! {
	backup_restore_checks (id) {
		id -> Int8,
		replica_id -> Nullable<Uuid>,
		consumer_device_id -> Uuid,
		group_id -> Uuid,
		machine_id -> Nullable<Uuid>,
		#[sql_name = "type"]
		type_ -> Text,
		intent -> Text,
		snapshot_id -> Nullable<Text>,
		outcome -> Text,
		error -> Nullable<Text>,
		replica_healthy -> Bool,
		postgres_version -> Nullable<Text>,
		observed_at -> Timestamptz,
		s3_sent_raw_bytes -> Nullable<Int8>,
		s3_sent_payload_bytes -> Nullable<Int8>,
		s3_received_raw_bytes -> Nullable<Int8>,
		s3_received_payload_bytes -> Nullable<Int8>,
		reported_at -> Timestamptz,
		health_details -> Nullable<Jsonb>,
		run_id -> Nullable<Uuid>,
		redaction_outcome -> Nullable<Text>,
		redaction_manifest_version -> Nullable<Text>,
		redaction_columns_masked -> Nullable<Int8>,
		redaction_columns_skipped -> Nullable<Int8>,
		redaction_error -> Nullable<Text>,
		replica_name -> Nullable<Text>,
	}
}

diesel::table! {
	backup_run_progress (id) {
		id -> Int8,
		run_id -> Uuid,
		device_id -> Uuid,
		group_id -> Uuid,
		machine_id -> Nullable<Uuid>,
		#[sql_name = "type"]
		type_ -> Text,
		purpose -> Text,
		observed_at -> Timestamptz,
		snapshot_taken_at -> Nullable<Timestamptz>,
		bytes_read -> Nullable<Int8>,
		bytes_hashed -> Nullable<Int8>,
		bytes_uploaded -> Nullable<Int8>,
		bytes_cached -> Nullable<Int8>,
		bytes_estimated -> Nullable<Int8>,
		files_done -> Nullable<Int8>,
		files_estimated -> Nullable<Int8>,
		errors -> Nullable<Int8>,
		ignored_errors -> Nullable<Int8>,
		current_path -> Nullable<Text>,
		s3_sent_raw_bytes -> Nullable<Int8>,
		s3_sent_payload_bytes -> Nullable<Int8>,
		s3_received_raw_bytes -> Nullable<Int8>,
		s3_received_payload_bytes -> Nullable<Int8>,
		extra -> Jsonb,
	}
}

diesel::table! {
	backup_runs (id) {
		id -> Uuid,
		device_id -> Uuid,
		group_id -> Uuid,
		machine_id -> Nullable<Uuid>,
		#[sql_name = "type"]
		type_ -> Text,
		purpose -> Text,
		outcome -> Text,
		error -> Nullable<Text>,
		bytes_uploaded -> Nullable<Int8>,
		snapshot_id -> Nullable<Text>,
		reported_at -> Timestamptz,
		s3_sent_raw_bytes -> Nullable<Int8>,
		s3_sent_payload_bytes -> Nullable<Int8>,
		s3_received_raw_bytes -> Nullable<Int8>,
		s3_received_payload_bytes -> Nullable<Int8>,
		snapshot_logical_bytes -> Nullable<Int8>,
		snapshot_taken_at -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	backup_schedule_history (id) {
		id -> Int8,
		layer -> Text,
		#[sql_name = "type"]
		type_ -> Text,
		group_id -> Nullable<Uuid>,
		machine_id -> Nullable<Uuid>,
		kind -> Nullable<Text>,
		interval -> Nullable<Interval>,
		cron -> Nullable<Text>,
		zone -> Nullable<Text>,
		changed_by -> Nullable<Text>,
		changed_at -> Timestamptz,
		chain -> Text,
	}
}

diesel::table! {
	backup_type_defaults (type_) {
		#[sql_name = "type"]
		type_ -> Text,
		default_interval -> Nullable<Interval>,
		default_retention -> Jsonb,
		auto_enable -> Bool,
		allow_below_floor -> Bool,
		default_cron -> Nullable<Text>,
		default_zone -> Nullable<Text>,
	}
}

diesel::table! {
	bestool_snippets (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		deleted_at -> Nullable<Timestamptz>,
		supersedes_id -> Nullable<Uuid>,
		editor -> Text,
		name -> Text,
		description -> Nullable<Text>,
		sql -> Text,
	}
}

diesel::table! {
	check_policies (id) {
		source -> Text,
		check_name -> Text,
		ceiling -> Text,
		escalates -> Bool,
		rules -> Nullable<Jsonb>,
		notes -> Nullable<Text>,
		first_seen -> Timestamptz,
		reviewed_at -> Nullable<Timestamptz>,
		reviewed_by -> Nullable<Text>,
		updated_at -> Timestamptz,
		documentation -> Nullable<Text>,
		last_seen -> Nullable<Timestamptz>,
		decommissioned_at -> Nullable<Timestamptz>,
		decommissioned_by -> Nullable<Text>,
		subject -> Nullable<Text>,
		application_type -> Nullable<Text>,
		id -> Uuid,
	}
}

diesel::table! {
	check_stability (issue_id) {
		issue_id -> Uuid,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		observations -> Int8,
		degraded_observations -> Int8,
		last_observed_at -> Nullable<Timestamptz>,
		last_observed_degraded -> Nullable<Bool>,
		transitions -> Jsonb,
		duty_cycle -> Jsonb,
	}
}

diesel::table! {
	chrome_releases (version) {
		version -> Text,
		release_date -> Text,
		is_eol -> Bool,
		eol_from -> Nullable<Text>,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
	}
}

diesel::table! {
	compromised_keys (key_fingerprint) {
		key_fingerprint -> Text,
		certificate_id -> Nullable<Uuid>,
		noted_by -> Nullable<Text>,
		noted_at -> Timestamptz,
	}
}

diesel::table! {
	credentials (id) {
		id -> Uuid,
		principal_id -> Uuid,
		kind -> Text,
		name -> Nullable<Text>,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		created_by -> Nullable<Text>,
		revoked_at -> Nullable<Timestamptz>,
		revoked_by -> Nullable<Text>,
		last_matched_at -> Nullable<Timestamptz>,
		key_data -> Nullable<Bytea>,
		node_id -> Nullable<Text>,
		node_name -> Nullable<Text>,
		tailnet -> Nullable<Text>,
		tag -> Nullable<Text>,
		login -> Nullable<Text>,
		repository -> Nullable<Text>,
		workflow_file -> Nullable<Text>,
		environment -> Nullable<Text>,
		token_digest -> Nullable<Bytea>,
		expires_at -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	denied_dns_names (id) {
		id -> Uuid,
		machine_id -> Uuid,
		dns_name -> Text,
		denied_by -> Text,
		note -> Nullable<Text>,
		created_at -> Timestamptz,
		kind -> Text,
	}
}

diesel::table! {
	device_connections (id, created_at) {
		id -> Uuid,
		created_at -> Timestamptz,
		device_id -> Uuid,
		ip -> Inet,
		user_agent -> Nullable<Text>,
	}
}

diesel::table! {
	device_keys (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		device_id -> Uuid,
		key_data -> Bytea,
		name -> Nullable<Text>,
		is_active -> Bool,
		last_authenticated_at -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	grant_roles (grant_id, role_id) {
		grant_id -> Uuid,
		role_id -> Uuid,
	}
}

diesel::table! {
	grants (id) {
		id -> Uuid,
		origin -> Text,
		name -> Nullable<Text>,
		is_default -> Bool,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		suspended_at -> Nullable<Timestamptz>,
		suspended_by -> Nullable<Text>,
		suspended_reason -> Nullable<Text>,
		last_used_at -> Nullable<Timestamptz>,
		capability_key -> Nullable<Text>,
		capability_operator -> Nullable<Text>,
		capability_value -> Nullable<Jsonb>,
		machine_field -> Nullable<Text>,
		group_id -> Nullable<Uuid>,
		rank -> Nullable<Text>,
		flag -> Nullable<Bool>,
	}
}

diesel::table! {
	holdings (id) {
		id -> Uuid,
		principal_id -> Uuid,
		role_id -> Uuid,
		ends_at -> Nullable<Timestamptz>,
		reason -> Nullable<Text>,
		given_by -> Nullable<Text>,
		created_at -> Timestamptz,
		last_used_at -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	identity_grants (id) {
		id -> Uuid,
		relying_party_id -> Uuid,
		machine_id -> Nullable<Uuid>,
		application_id -> Nullable<Uuid>,
	}
}

diesel::table! {
	identity_keys (kid) {
		kid -> Text,
		key_ref -> Text,
		known_at -> Timestamptz,
		first_served_at -> Nullable<Timestamptz>,
		first_signed_at -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	incident_issues (incident_id, issue_id, joined_at) {
		incident_id -> Uuid,
		issue_id -> Uuid,
		joined_at -> Timestamptz,
		left_at -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	incident_note_revisions (note_id, revision) {
		note_id -> Uuid,
		revision -> Int8,
		body -> Text,
		edited_by -> Text,
		edited_at -> Timestamptz,
	}
}

diesel::table! {
	incident_notes (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		incident_id -> Uuid,
		author -> Text,
		body -> Text,
		author_kind -> Text,
		revision -> Int8,
		deleted_at -> Nullable<Timestamptz>,
		deleted_by -> Nullable<Text>,
	}
}

diesel::table! {
	incident_reeval_queue (application_id) {
		application_id -> Uuid,
		enqueued_at -> Timestamptz,
	}
}

diesel::table! {
	incidents (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		opened_at -> Timestamptz,
		closed_at -> Nullable<Timestamptz>,
		resolved_at -> Nullable<Timestamptz>,
		resolved_by -> Nullable<Text>,
		resolved_reason -> Nullable<Text>,
		server_group_id -> Nullable<Uuid>,
		escalated_at -> Nullable<Timestamptz>,
		closing_at -> Nullable<Timestamptz>,
		rank -> Nullable<Text>,
		reminders_sent -> Int4,
	}
}

diesel::table! {
	issue_note_revisions (note_id, revision) {
		note_id -> Uuid,
		revision -> Int8,
		body -> Text,
		edited_by -> Text,
		edited_at -> Timestamptz,
	}
}

diesel::table! {
	issue_notes (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		issue_id -> Uuid,
		author -> Text,
		body -> Text,
		author_kind -> Text,
		revision -> Int8,
		deleted_at -> Nullable<Timestamptz>,
		deleted_by -> Nullable<Text>,
	}
}

diesel::table! {
	issues (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		application_id -> Nullable<Uuid>,
		device_id -> Nullable<Uuid>,
		source -> Text,
		#[sql_name = "ref"]
		ref_ -> Text,
		description -> Nullable<Text>,
		message -> Text,
		active -> Bool,
		first_seen -> Timestamptz,
		last_seen -> Timestamptz,
		resolved_at -> Nullable<Timestamptz>,
		resolved_by -> Nullable<Text>,
		resolved_reason -> Nullable<Text>,
		snoozed_until -> Nullable<Timestamptz>,
		server_group_id -> Nullable<Uuid>,
		check_name -> Nullable<Text>,
		observed_result -> Nullable<Text>,
		effective_result -> Nullable<Text>,
		detail -> Nullable<Jsonb>,
		degraded_since -> Nullable<Timestamptz>,
		last_degraded_at -> Nullable<Timestamptz>,
		escalates -> Bool,
		machine_id -> Nullable<Uuid>,
		kubernetes_cluster_id -> Nullable<Uuid>,
		title -> Nullable<Text>,
		instances -> Nullable<Jsonb>,
		grading_context -> Nullable<Jsonb>,
	}
}

diesel::table! {
	kubernetes_clusters (id) {
		id -> Uuid,
		name -> Text,
		relay_identity_id -> Uuid,
		registered_at -> Nullable<Timestamptz>,
		last_answered_at -> Nullable<Timestamptz>,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		alert_when_down_for -> Interval,
	}
}

diesel::table! {
	machine_backup_capabilities (machine_id, type_) {
		machine_id -> Uuid,
		#[sql_name = "type"]
		type_ -> Text,
		enabled -> Bool,
		registered_at -> Timestamptz,
	}
}

diesel::table! {
	machine_backup_schedule (machine_id, type_) {
		machine_id -> Uuid,
		#[sql_name = "type"]
		type_ -> Text,
		expected_interval -> Nullable<Interval>,
		expected_cron -> Nullable<Text>,
		schedule_zone -> Nullable<Text>,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
	}
}

diesel::table! {
	machine_enrollment_challenges (id) {
		id -> Uuid,
		machine_id -> Uuid,
		token_hash -> Bytea,
		public_key -> Bytea,
		nonce -> Bytea,
		created_at -> Timestamptz,
		expires_at -> Timestamptz,
		used_at -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	machine_enrollment_tokens (id) {
		id -> Uuid,
		machine_id -> Uuid,
		token_hash -> Bytea,
		created_at -> Timestamptz,
		expires_at -> Timestamptz,
		consumed_at -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	machine_package_reports (machine_id) {
		machine_id -> Uuid,
		distribution -> Text,
		release -> Text,
		ecosystem -> Nullable<Text>,
		digest -> Text,
		package_count -> Int4,
		reported_at -> Timestamptz,
	}
}

diesel::table! {
	machine_packages (machine_id, name, version) {
		machine_id -> Uuid,
		name -> Text,
		version -> Text,
	}
}

diesel::table! {
	machine_reported_detail (machine_id, source) {
		machine_id -> Uuid,
		source -> Text,
		extra -> Jsonb,
		reported_at -> Timestamptz,
	}
}

diesel::table! {
	machine_reported_timezone (machine_id) {
		machine_id -> Uuid,
		timezone -> Text,
		changed_at -> Timestamptz,
	}
}

diesel::table! {
	machine_schedule_chain (machine_id, type_) {
		machine_id -> Uuid,
		#[sql_name = "type"]
		type_ -> Text,
		chain -> Text,
		since -> Timestamptz,
	}
}

diesel::table! {
	machines (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		name -> Text,
		group_id -> Nullable<Uuid>,
		device_id -> Nullable<Uuid>,
		cloud -> Nullable<Bool>,
		geolocation -> Nullable<Array<Nullable<Float8>>>,
		alert_when_down_for -> Interval,
		is_monitored -> Bool,
		notes -> Text,
		tags -> Jsonb,
		deleted_at -> Nullable<Timestamptz>,
		registered_at -> Nullable<Timestamptz>,
		restore_allowed_until -> Nullable<Timestamptz>,
		restore_allowed_by -> Nullable<Text>,
		rank -> Nullable<Text>,
	}
}

diesel::table! {
	maintenance_window_moves (id) {
		id -> Uuid,
		window_id -> Uuid,
		application_id -> Nullable<Uuid>,
		machine_id -> Nullable<Uuid>,
		server_group_id -> Nullable<Uuid>,
		rank -> Nullable<Text>,
		covered_from -> Timestamptz,
		moved_at -> Timestamptz,
		moved_by -> Nullable<Text>,
		settled_at -> Nullable<Timestamptz>,
		carried_on -> Bool,
	}
}

diesel::table! {
	maintenance_windows (id) {
		id -> Uuid,
		machine_id -> Nullable<Uuid>,
		server_group_id -> Nullable<Uuid>,
		expected_end -> Timestamptz,
		note -> Nullable<Text>,
		declared_by -> Nullable<Text>,
		declared_at -> Timestamptz,
		amended_by -> Nullable<Text>,
		amended_at -> Nullable<Timestamptz>,
		ended_at -> Nullable<Timestamptz>,
		ended_by -> Nullable<Text>,
		settled_at -> Nullable<Timestamptz>,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		rank -> Nullable<Text>,
		application_id -> Nullable<Uuid>,
		upgrade_plan_id -> Nullable<Uuid>,
		machine_ids -> Array<Nullable<Uuid>>,
		lease_id -> Nullable<Uuid>,
	}
}

diesel::table! {
	mcp_tokens (id) {
		id -> Uuid,
		name -> Text,
		token_hash -> Bytea,
		created_by -> Text,
		created_at -> Timestamptz,
		expires_at -> Timestamptz,
		revoked_at -> Nullable<Timestamptz>,
		last_used_at -> Nullable<Timestamptz>,
		grants -> Array<Nullable<Text>>,
	}
}

diesel::table! {
	use diesel::sql_types::*;
	use super::sql_types::Tsvector;

	memory_entries (id) {
		id -> Uuid,
		title -> Text,
		body -> Text,
		server_group_id -> Nullable<Uuid>,
		incident_id -> Nullable<Uuid>,
		check_source -> Nullable<Text>,
		check_name -> Nullable<Text>,
		revision -> Int8,
		created_at -> Timestamptz,
		created_by -> Text,
		updated_at -> Timestamptz,
		updated_by -> Text,
		retired_at -> Nullable<Timestamptz>,
		retired_by -> Nullable<Text>,
		retired_reason -> Nullable<Text>,
		search -> Nullable<Tsvector>,
	}
}

diesel::table! {
	memory_entry_revisions (entry_id, revision) {
		entry_id -> Uuid,
		revision -> Int8,
		kind -> Text,
		title -> Text,
		body -> Text,
		server_group_id -> Nullable<Uuid>,
		incident_id -> Nullable<Uuid>,
		check_source -> Nullable<Text>,
		check_name -> Nullable<Text>,
		actor -> Text,
		via -> Text,
		reason -> Nullable<Text>,
		restored_from -> Nullable<Int8>,
		created_at -> Timestamptz,
	}
}

diesel::table! {
	migration_test_requests (machine_id, plan_id) {
		machine_id -> Uuid,
		plan_id -> Uuid,
		requested_at -> Timestamptz,
		requested_by -> Nullable<Text>,
	}
}

diesel::table! {
	migration_tests (check_id) {
		check_id -> Int8,
		target_version_id -> Uuid,
		total_elapsed -> Interval,
		failed_migration -> Nullable<Text>,
		data_bytes_before -> Int8,
		data_bytes_after -> Int8,
		application_id -> Nullable<Uuid>,
		error -> Nullable<Text>,
		post_migration_elapsed -> Nullable<Interval>,
	}
}

diesel::table! {
	migration_timings (check_id, ordinal) {
		check_id -> Int8,
		ordinal -> Int4,
		name -> Text,
		elapsed -> Interval,
	}
}

diesel::table! {
	notes_revisions (id) {
		id -> Uuid,
		server_group_id -> Nullable<Uuid>,
		machine_id -> Nullable<Uuid>,
		application_id -> Nullable<Uuid>,
		revision -> Int8,
		notes -> Text,
		author -> Nullable<Text>,
		via -> Nullable<Text>,
		created_at -> Timestamptz,
	}
}

diesel::table! {
	operator_homepages (login) {
		login -> Text,
		path -> Text,
	}
}

diesel::table! {
	operator_sessions (id) {
		id -> Uuid,
		login -> Text,
		mode -> Text,
		raise_expires_at -> Nullable<Timestamptz>,
		last_seen_at -> Timestamptz,
		created_at -> Timestamptz,
	}
}

diesel::table! {
	post_migration_timings (check_id, ordinal) {
		check_id -> Int8,
		ordinal -> Int4,
		name -> Text,
		rows -> Nullable<Int8>,
		elapsed -> Interval,
	}
}

diesel::table! {
	principals (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		role -> Nullable<Text>,
		tailscale_node_id -> Nullable<Text>,
		tailscale_node_name -> Nullable<Text>,
		tailscale_tailnet -> Nullable<Text>,
		kind -> Text,
		name -> Text,
		suspended_at -> Nullable<Timestamptz>,
		suspended_by -> Nullable<Text>,
		suspended_reason -> Nullable<Text>,
		last_matched_at -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	recovery_vault_writes (id) {
		id -> Uuid,
		written_at -> Timestamptz,
		bytes -> Int8,
	}
}

diesel::table! {
	relying_parties (id) {
		id -> Uuid,
		name -> Text,
		audience -> Text,
		token_lifetime_minutes -> Int4,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
	}
}

diesel::table! {
	reporting_schema_builds (check_id) {
		check_id -> Int8,
		group_id -> Uuid,
		version_id -> Uuid,
		application_id -> Nullable<Uuid>,
		built -> Bool,
		error -> Nullable<Text>,
		artifact_ids -> Array<Nullable<Uuid>>,
		built_at -> Timestamptz,
		rank -> Nullable<Text>,
	}
}

diesel::table! {
	reporting_schema_requests (group_id, rank, version_id) {
		group_id -> Uuid,
		version_id -> Uuid,
		requested_at -> Timestamptz,
		requested_by -> Nullable<Text>,
		rank -> Text,
	}
}

diesel::table! {
	repository_package_paths (repository, ecosystem, name, version, workspace_package, scope, optional) {
		repository -> Text,
		ecosystem -> Text,
		name -> Text,
		version -> Text,
		workspace_package -> Text,
		scope -> Text,
		optional -> Bool,
		direct -> Bool,
		chain -> Array<Nullable<Text>>,
	}
}

diesel::table! {
	repository_packages (repository, ecosystem, name, version) {
		repository -> Text,
		ecosystem -> Text,
		name -> Text,
		version -> Text,
	}
}

diesel::table! {
	repository_reads (repository) {
		repository -> Text,
		commit_sha -> Nullable<Text>,
		read_at -> Nullable<Timestamptz>,
		first_attempt_at -> Timestamptz,
		last_attempt_at -> Timestamptz,
		failure -> Nullable<Text>,
	}
}

diesel::table! {
	restore_consumer_capabilities (consumer_device_id, intent) {
		consumer_device_id -> Uuid,
		intent -> Text,
		registered_at -> Timestamptz,
		description -> Nullable<Text>,
		semantics -> Jsonb,
		params -> Jsonb,
	}
}

diesel::table! {
	restore_replicas (id) {
		id -> Uuid,
		consumer_device_id -> Uuid,
		group_id -> Uuid,
		machine_id -> Nullable<Uuid>,
		#[sql_name = "type"]
		type_ -> Text,
		intent -> Text,
		name -> Text,
		overdue_after -> Nullable<Interval>,
		enabled -> Bool,
		created_by -> Nullable<Text>,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		params -> Jsonb,
		redacts -> Bool,
		publishes_schemas -> Bool,
		migrates_on_request -> Bool,
	}
}

diesel::table! {
	role_permissions (role_id, noun, verb) {
		role_id -> Uuid,
		noun -> Text,
		verb -> Text,
	}
}

diesel::table! {
	roles (id) {
		id -> Uuid,
		name -> Text,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		suspended_at -> Nullable<Timestamptz>,
		suspended_by -> Nullable<Text>,
		suspended_reason -> Nullable<Text>,
	}
}

diesel::table! {
	scoped_check_policies (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		source -> Text,
		check_name -> Text,
		application_id -> Nullable<Uuid>,
		server_group_id -> Nullable<Uuid>,
		ceiling -> Nullable<Text>,
		rules -> Nullable<Jsonb>,
		created_by -> Nullable<Text>,
		machine_id -> Nullable<Uuid>,
		subject -> Nullable<Text>,
		application_type -> Nullable<Text>,
		kubernetes_cluster_id -> Nullable<Uuid>,
		instance_key -> Nullable<Text>,
	}
}

diesel::table! {
	server_group_backup_config (group_id) {
		group_id -> Uuid,
		bucket -> Text,
		prefix -> Text,
		target_role_arn -> Text,
		region -> Nullable<Text>,
		repo_password_ref -> Text,
		status -> Text,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		mode -> Text,
		last_init_error -> Nullable<Text>,
		maintenance_role_arn -> Text,
		placement -> Text,
		force_full_maintenance_at -> Nullable<Timestamptz>,
		force_full_maintenance_by -> Nullable<Text>,
		repo_password_rotated_at -> Nullable<Timestamptz>,
		repo_password_rotating_since -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	server_group_backup_schedule (group_id, type_) {
		group_id -> Uuid,
		#[sql_name = "type"]
		type_ -> Text,
		expected_interval -> Nullable<Interval>,
		retention -> Nullable<Jsonb>,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		allow_below_floor -> Bool,
		expected_cron -> Nullable<Text>,
		schedule_zone -> Nullable<Text>,
		has_schedule -> Bool,
	}
}

diesel::table! {
	server_group_domains (id) {
		id -> Uuid,
		group_id -> Uuid,
		domain -> Text,
		created_by -> Nullable<Text>,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
	}
}

diesel::table! {
	server_groups (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		name -> Text,
		notes -> Text,
		tags -> Jsonb,
		slack_open_delay -> Interval,
		version_application_id -> Nullable<Uuid>,
		effective_version -> Nullable<Text>,
		deleted_at -> Nullable<Timestamptz>,
		slack_close_delay -> Interval,
		project -> Nullable<Text>,
		pm_in_charge -> Nullable<Text>,
		ground_contact -> Nullable<Text>,
	}
}

diesel::table! {
	slack_outbox (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		kind -> Text,
		incident_id -> Nullable<Uuid>,
		issue_id -> Nullable<Uuid>,
		note_id -> Nullable<Uuid>,
		payload -> Jsonb,
		delivered_at -> Nullable<Timestamptz>,
		attempts -> Int4,
		last_error -> Nullable<Text>,
		last_response -> Nullable<Text>,
		gave_up_at -> Nullable<Timestamptz>,
		deliver_after -> Timestamptz,
	}
}

diesel::table! {
	source_policies (source) {
		source -> Text,
		reachability -> Text,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		ingest -> Text,
	}
}

diesel::table! {
	sql_playground_history (id) {
		id -> Uuid,
		query -> Text,
		tailscale_user -> Text,
		created_at -> Timestamptz,
	}
}

diesel::table! {
	statuses (id, created_at) {
		id -> Uuid,
		created_at -> Timestamptz,
		server_id -> Nullable<Uuid>,
		version -> Nullable<Text>,
		extra -> Jsonb,
		device_id -> Nullable<Uuid>,
		healthy -> Bool,
		health -> Jsonb,
		source -> Text,
		machine_id -> Nullable<Uuid>,
	}
}

diesel::table! {
	tailscale_users (login) {
		login -> Text,
		name -> Text,
		profile_pic -> Nullable<Text>,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
	}
}

diesel::table! {
	undeclared_dns_names (id) {
		id -> Uuid,
		machine_id -> Uuid,
		dns_name -> Text,
		kind -> Text,
		first_asked_at -> Timestamptz,
		last_asked_at -> Timestamptz,
	}
}

diesel::table! {
	upgrade_plans (id) {
		id -> Uuid,
		group_id -> Uuid,
		target_version_id -> Uuid,
		planned_for -> Nullable<Date>,
		note -> Nullable<Text>,
		created_by -> Nullable<Text>,
		created_at -> Timestamptz,
		met_at -> Nullable<Timestamptz>,
		superseded_at -> Nullable<Timestamptz>,
		amended_by -> Nullable<Text>,
		amended_at -> Nullable<Timestamptz>,
		withdrawn_at -> Nullable<Timestamptz>,
		withdrawn_by -> Nullable<Text>,
		planned_time -> Nullable<Time>,
		planned_zone -> Nullable<Text>,
		planned_end_time -> Nullable<Time>,
		rank -> Text,
	}
}

diesel::table! {
	version_known_issues (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		author -> Text,
		description -> Text,
		resolved_at -> Nullable<Timestamptz>,
		resolved_by -> Nullable<Text>,
		resolution_message -> Nullable<Text>,
		min_major -> Int4,
		min_minor -> Int4,
		min_patch -> Int4,
		max_major -> Nullable<Int4>,
		max_minor -> Nullable<Int4>,
		max_patch -> Nullable<Int4>,
		application_id -> Nullable<Uuid>,
	}
}

diesel::table! {
	versions (id) {
		id -> Uuid,
		created_at -> Timestamptz,
		updated_at -> Timestamptz,
		major -> Int4,
		minor -> Int4,
		patch -> Int4,
		changelog -> Text,
		status -> Text,
		device_id -> Nullable<Uuid>,
	}
}

diesel::table! {
	use diesel::sql_types::*;
	use super::sql_types::Tsvector;

	vulnerabilities (id) {
		id -> Text,
		aliases -> Array<Nullable<Text>>,
		summary -> Text,
		details -> Text,
		severity -> Text,
		affected -> Jsonb,
		references -> Jsonb,
		published_at -> Nullable<Timestamptz>,
		modified_at -> Timestamptz,
		fetched_at -> Timestamptz,
		details_search -> Nullable<Tsvector>,
	}
}

diesel::table! {
	vulnerability_decision_edits (id) {
		id -> Uuid,
		decision_id -> Uuid,
		position -> Int4,
		reason -> Nullable<Text>,
		issue_url -> Nullable<Text>,
		earlier_reason -> Nullable<Text>,
		earlier_issue_url -> Nullable<Text>,
		actor -> Jsonb,
		via -> Text,
		created_at -> Timestamptz,
	}
}

diesel::table! {
	vulnerability_decision_entries (decision_id, position) {
		decision_id -> Uuid,
		position -> Int4,
		workspace_packages -> Nullable<Array<Nullable<Text>>>,
		outcome -> Text,
		reason -> Nullable<Text>,
		issue_url -> Nullable<Text>,
	}
}

diesel::table! {
	vulnerability_decision_withdrawals (id) {
		id -> Uuid,
		decision_id -> Uuid,
		reason -> Text,
		actor -> Jsonb,
		via -> Text,
		created_at -> Timestamptz,
	}
}

diesel::table! {
	vulnerability_decisions (id) {
		id -> Uuid,
		vulnerability_id -> Text,
		source -> Text,
		actor -> Jsonb,
		via -> Text,
		severity_held -> Text,
		affected_held -> Jsonb,
		created_at -> Timestamptz,
		covered_held -> Array<Nullable<Text>>,
	}
}

diesel::table! {
	vulnerability_items (vulnerability_id, source) {
		vulnerability_id -> Text,
		source -> Text,
		first_seen_at -> Timestamptz,
		model_attempted_at -> Nullable<Timestamptz>,
		search_text -> Text,
	}
}

diesel::table! {
	vulnerability_lapses (id) {
		id -> Uuid,
		vulnerability_id -> Text,
		source -> Text,
		decision_id -> Uuid,
		reason -> Jsonb,
		created_at -> Timestamptz,
	}
}

diesel::table! {
	vulnerability_matches (vulnerability_id, ecosystem, package, package_version) {
		vulnerability_id -> Text,
		ecosystem -> Text,
		package -> Text,
		package_version -> Text,
	}
}

diesel::table! {
	vulnerability_suggestions (vulnerability_id, source) {
		vulnerability_id -> Text,
		source -> Text,
		model -> Text,
		created_at -> Timestamptz,
		entries -> Jsonb,
		basis -> Text,
	}
}

diesel::table! {
	wal_archive_spans (archive_id, first_segment) {
		archive_id -> Uuid,
		timeline -> Int8,
		first_segment -> Text,
		last_segment -> Text,
		first_landed_at -> Timestamptz,
		last_landed_at -> Timestamptz,
	}
}

diesel::table! {
	wal_archives (id) {
		id -> Uuid,
		group_id -> Uuid,
		machine_id -> Uuid,
		system_identifier -> Text,
		base_type -> Text,
		major_version -> Int4,
		segment_size -> Int8,
		state -> Text,
		not_ready_reason -> Nullable<Text>,
		timeline -> Nullable<Int8>,
		written_lsn -> Nullable<Text>,
		writing_segment -> Nullable<Text>,
		last_archived_segment -> Nullable<Text>,
		last_archived_at -> Nullable<Timestamptz>,
		current -> Bool,
		first_reported_at -> Timestamptz,
		last_reported_at -> Timestamptz,
		state_since -> Timestamptz,
		timelines_seen -> Array<Nullable<Int8>>,
		pending_from_segment -> Nullable<Text>,
		pending_since -> Nullable<Timestamptz>,
		stalled_since -> Nullable<Timestamptz>,
		base_due_since -> Nullable<Timestamptz>,
		inspected_at -> Nullable<Timestamptz>,
		size_bytes -> Nullable<Int8>,
		newest_segment -> Nullable<Text>,
		newest_landed_at -> Nullable<Timestamptz>,
		history_timelines -> Array<Nullable<Int8>>,
		analysis -> Nullable<Jsonb>,
		base_backup_seen_at -> Nullable<Timestamptz>,
	}
}

diesel::table! {
	wal_archiving_switch (id) {
		id -> Int8,
		server_group_id -> Nullable<Uuid>,
		machine_id -> Nullable<Uuid>,
		enabled -> Bool,
		set_by -> Nullable<Text>,
		set_at -> Timestamptz,
	}
}

diesel::joinable!(ansible_leases -> server_groups (server_group_id));
diesel::joinable!(ansible_variables -> machines (machine_id));
diesel::joinable!(ansible_variables -> server_groups (server_group_id));
diesel::joinable!(application_certificate_names -> applications (application_id));
diesel::joinable!(application_certificates -> applications (application_id));
diesel::joinable!(application_names -> applications (application_id));
diesel::joinable!(application_reported_detail -> applications (application_id));
diesel::joinable!(applications -> kubernetes_clusters (kubernetes_cluster_id));
diesel::joinable!(applications -> machines (machine_id));
diesel::joinable!(artifacts -> principals (device_id));
diesel::joinable!(artifacts -> server_groups (group_id));
diesel::joinable!(artifacts -> versions (version_id));
diesel::joinable!(backup_archiving_schedules -> machines (machine_id));
diesel::joinable!(backup_archiving_schedules -> server_groups (group_id));
diesel::joinable!(backup_credential_issuances -> principals (device_id));
diesel::joinable!(backup_credential_issuances -> server_groups (group_id));
diesel::joinable!(backup_maintenance_runs -> server_groups (group_id));
diesel::joinable!(backup_repo_observed_snapshots -> server_groups (group_id));
diesel::joinable!(backup_repo_snapshots -> machines (machine_id));
diesel::joinable!(backup_repo_snapshots -> server_groups (group_id));
diesel::joinable!(backup_repo_stats -> server_groups (group_id));
diesel::joinable!(backup_requests -> machines (machine_id));
diesel::joinable!(backup_restore_checks -> machines (machine_id));
diesel::joinable!(backup_restore_checks -> principals (consumer_device_id));
diesel::joinable!(backup_restore_checks -> restore_replicas (replica_id));
diesel::joinable!(backup_restore_checks -> server_groups (group_id));
diesel::joinable!(backup_run_progress -> machines (machine_id));
diesel::joinable!(backup_run_progress -> principals (device_id));
diesel::joinable!(backup_run_progress -> server_groups (group_id));
diesel::joinable!(backup_runs -> machines (machine_id));
diesel::joinable!(backup_runs -> principals (device_id));
diesel::joinable!(backup_runs -> server_groups (group_id));
diesel::joinable!(backup_schedule_history -> machines (machine_id));
diesel::joinable!(backup_schedule_history -> server_groups (group_id));
diesel::joinable!(check_stability -> issues (issue_id));
diesel::joinable!(compromised_keys -> application_certificates (certificate_id));
diesel::joinable!(credentials -> principals (principal_id));
diesel::joinable!(denied_dns_names -> machines (machine_id));
diesel::joinable!(device_connections -> principals (device_id));
diesel::joinable!(device_keys -> principals (device_id));
diesel::joinable!(grant_roles -> grants (grant_id));
diesel::joinable!(grant_roles -> roles (role_id));
diesel::joinable!(grants -> server_groups (group_id));
diesel::joinable!(holdings -> principals (principal_id));
diesel::joinable!(holdings -> roles (role_id));
diesel::joinable!(identity_grants -> applications (application_id));
diesel::joinable!(identity_grants -> machines (machine_id));
diesel::joinable!(identity_grants -> relying_parties (relying_party_id));
diesel::joinable!(incident_issues -> incidents (incident_id));
diesel::joinable!(incident_issues -> issues (issue_id));
diesel::joinable!(incident_note_revisions -> incident_notes (note_id));
diesel::joinable!(incident_notes -> incidents (incident_id));
diesel::joinable!(incident_reeval_queue -> applications (application_id));
diesel::joinable!(incidents -> server_groups (server_group_id));
diesel::joinable!(issue_note_revisions -> issue_notes (note_id));
diesel::joinable!(issue_notes -> issues (issue_id));
diesel::joinable!(issues -> applications (application_id));
diesel::joinable!(issues -> kubernetes_clusters (kubernetes_cluster_id));
diesel::joinable!(issues -> machines (machine_id));
diesel::joinable!(issues -> principals (device_id));
diesel::joinable!(issues -> server_groups (server_group_id));
diesel::joinable!(kubernetes_clusters -> principals (relay_identity_id));
diesel::joinable!(machine_backup_capabilities -> machines (machine_id));
diesel::joinable!(machine_backup_schedule -> machines (machine_id));
diesel::joinable!(machine_enrollment_challenges -> machines (machine_id));
diesel::joinable!(machine_enrollment_tokens -> machines (machine_id));
diesel::joinable!(machine_package_reports -> machines (machine_id));
diesel::joinable!(machine_packages -> machine_package_reports (machine_id));
diesel::joinable!(machine_reported_detail -> machines (machine_id));
diesel::joinable!(machine_reported_timezone -> machines (machine_id));
diesel::joinable!(machine_schedule_chain -> machines (machine_id));
diesel::joinable!(machines -> principals (device_id));
diesel::joinable!(machines -> server_groups (group_id));
diesel::joinable!(maintenance_window_moves -> applications (application_id));
diesel::joinable!(maintenance_window_moves -> machines (machine_id));
diesel::joinable!(maintenance_window_moves -> maintenance_windows (window_id));
diesel::joinable!(maintenance_window_moves -> server_groups (server_group_id));
diesel::joinable!(maintenance_windows -> ansible_leases (lease_id));
diesel::joinable!(maintenance_windows -> applications (application_id));
diesel::joinable!(maintenance_windows -> machines (machine_id));
diesel::joinable!(maintenance_windows -> server_groups (server_group_id));
diesel::joinable!(maintenance_windows -> upgrade_plans (upgrade_plan_id));
diesel::joinable!(memory_entries -> incidents (incident_id));
diesel::joinable!(memory_entries -> server_groups (server_group_id));
diesel::joinable!(memory_entry_revisions -> memory_entries (entry_id));
diesel::joinable!(migration_test_requests -> machines (machine_id));
diesel::joinable!(migration_test_requests -> upgrade_plans (plan_id));
diesel::joinable!(migration_tests -> applications (application_id));
diesel::joinable!(migration_tests -> backup_restore_checks (check_id));
diesel::joinable!(migration_tests -> versions (target_version_id));
diesel::joinable!(migration_timings -> migration_tests (check_id));
diesel::joinable!(notes_revisions -> applications (application_id));
diesel::joinable!(notes_revisions -> machines (machine_id));
diesel::joinable!(notes_revisions -> server_groups (server_group_id));
diesel::joinable!(post_migration_timings -> migration_tests (check_id));
diesel::joinable!(reporting_schema_builds -> applications (application_id));
diesel::joinable!(reporting_schema_builds -> backup_restore_checks (check_id));
diesel::joinable!(reporting_schema_builds -> server_groups (group_id));
diesel::joinable!(reporting_schema_builds -> versions (version_id));
diesel::joinable!(reporting_schema_requests -> server_groups (group_id));
diesel::joinable!(reporting_schema_requests -> versions (version_id));
diesel::joinable!(restore_consumer_capabilities -> principals (consumer_device_id));
diesel::joinable!(restore_replicas -> machines (machine_id));
diesel::joinable!(restore_replicas -> principals (consumer_device_id));
diesel::joinable!(restore_replicas -> server_groups (group_id));
diesel::joinable!(role_permissions -> roles (role_id));
diesel::joinable!(scoped_check_policies -> applications (application_id));
diesel::joinable!(scoped_check_policies -> kubernetes_clusters (kubernetes_cluster_id));
diesel::joinable!(scoped_check_policies -> machines (machine_id));
diesel::joinable!(scoped_check_policies -> server_groups (server_group_id));
diesel::joinable!(server_group_backup_config -> server_groups (group_id));
diesel::joinable!(server_group_backup_schedule -> server_groups (group_id));
diesel::joinable!(server_group_domains -> server_groups (group_id));
diesel::joinable!(slack_outbox -> incident_notes (note_id));
diesel::joinable!(slack_outbox -> incidents (incident_id));
diesel::joinable!(slack_outbox -> issues (issue_id));
diesel::joinable!(statuses -> applications (server_id));
diesel::joinable!(statuses -> machines (machine_id));
diesel::joinable!(statuses -> principals (device_id));
diesel::joinable!(undeclared_dns_names -> machines (machine_id));
diesel::joinable!(upgrade_plans -> server_groups (group_id));
diesel::joinable!(upgrade_plans -> versions (target_version_id));
diesel::joinable!(version_known_issues -> applications (application_id));
diesel::joinable!(versions -> principals (device_id));
diesel::joinable!(vulnerability_decision_edits -> vulnerability_decisions (decision_id));
diesel::joinable!(vulnerability_decision_entries -> vulnerability_decisions (decision_id));
diesel::joinable!(vulnerability_decision_withdrawals -> vulnerability_decisions (decision_id));
diesel::joinable!(vulnerability_items -> vulnerabilities (vulnerability_id));
diesel::joinable!(vulnerability_lapses -> vulnerability_decisions (decision_id));
diesel::joinable!(vulnerability_matches -> vulnerabilities (vulnerability_id));
diesel::joinable!(wal_archive_spans -> wal_archives (archive_id));
diesel::joinable!(wal_archives -> machines (machine_id));
diesel::joinable!(wal_archives -> server_groups (group_id));
diesel::joinable!(wal_archiving_switch -> machines (machine_id));
diesel::joinable!(wal_archiving_switch -> server_groups (server_group_id));

diesel::allow_tables_to_appear_in_same_query!(
	access_list_entries,
	ansible_catalogue,
	ansible_leases,
	ansible_secret_values_held,
	ansible_variables,
	application_certificate_names,
	application_certificates,
	application_names,
	application_reported_detail,
	applications,
	artifacts,
	audit_entries,
	backup_archiving_schedules,
	backup_credential_issuances,
	backup_maintenance_runs,
	backup_recovery_verifications,
	backup_repo_observed_snapshots,
	backup_repo_snapshots,
	backup_repo_stats,
	backup_requests,
	backup_restore_checks,
	backup_run_progress,
	backup_runs,
	backup_schedule_history,
	backup_type_defaults,
	bestool_snippets,
	check_policies,
	check_stability,
	chrome_releases,
	compromised_keys,
	credentials,
	denied_dns_names,
	device_connections,
	device_keys,
	grant_roles,
	grants,
	holdings,
	identity_grants,
	identity_keys,
	incident_issues,
	incident_note_revisions,
	incident_notes,
	incident_reeval_queue,
	incidents,
	issue_note_revisions,
	issue_notes,
	issues,
	kubernetes_clusters,
	machine_backup_capabilities,
	machine_backup_schedule,
	machine_enrollment_challenges,
	machine_enrollment_tokens,
	machine_package_reports,
	machine_packages,
	machine_reported_detail,
	machine_reported_timezone,
	machine_schedule_chain,
	machines,
	maintenance_window_moves,
	maintenance_windows,
	mcp_tokens,
	memory_entries,
	memory_entry_revisions,
	migration_test_requests,
	migration_tests,
	migration_timings,
	notes_revisions,
	operator_homepages,
	operator_sessions,
	post_migration_timings,
	principals,
	recovery_vault_writes,
	relying_parties,
	reporting_schema_builds,
	reporting_schema_requests,
	repository_package_paths,
	repository_packages,
	repository_reads,
	restore_consumer_capabilities,
	restore_replicas,
	role_permissions,
	roles,
	scoped_check_policies,
	server_group_backup_config,
	server_group_backup_schedule,
	server_group_domains,
	server_groups,
	slack_outbox,
	source_policies,
	sql_playground_history,
	statuses,
	tailscale_users,
	undeclared_dns_names,
	upgrade_plans,
	version_known_issues,
	versions,
	vulnerabilities,
	vulnerability_decision_edits,
	vulnerability_decision_entries,
	vulnerability_decision_withdrawals,
	vulnerability_decisions,
	vulnerability_items,
	vulnerability_lapses,
	vulnerability_matches,
	vulnerability_suggestions,
	wal_archive_spans,
	wal_archives,
	wal_archiving_switch,
);
