//! A cluster as a check target: filings landing on it, its reachability swept
//! from their freshness, and its health and silences read at the cluster alone.

use commons_types::namespace::Namespace;
use commons_types::status::{CheckResult, HealthState};
use database::{
	KubernetesCluster,
	check_policies::CheckPolicy,
	issues::{
		CheckInstance, CheckOutcome, InstancedCheckFiling, Issue, Scope,
		consolidated_checks_latest_for_cluster, file_check_instances,
	},
	silenced_refs::ClusterSilencedRef,
	statuses::{CANOPY_SOURCE, REACHABILITY_REF, Status},
};
use diesel::{sql_query, sql_types};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use uuid::Uuid;

/// A check source reporting on a cluster. Nothing reserves it, so its checks
/// are namespaced as a structured source's are: a cluster has no application
/// type, so they are the cluster's own, as a machine's are.
const SOURCE: &str = "cluster-reporter";

async fn seed_cluster(conn: &mut AsyncPgConnection, name: &str) -> KubernetesCluster {
	KubernetesCluster::create(conn, name)
		.await
		.expect("cluster")
}

async fn file_at_cluster(
	conn: &mut AsyncPgConnection,
	cluster_id: Uuid,
	check: &str,
	instances: Vec<CheckInstance>,
) -> Issue {
	file_at_cluster_as(conn, SOURCE, cluster_id, check, instances).await
}

async fn file_at_cluster_as(
	conn: &mut AsyncPgConnection,
	source: &str,
	cluster_id: Uuid,
	check: &str,
	instances: Vec<CheckInstance>,
) -> Issue {
	file_check_instances(
		conn,
		InstancedCheckFiling {
			source,
			scope: Scope::Cluster(cluster_id),
			device_id: None,
			check,
			title: Some("A cluster condition"),
			default_ceiling: CheckResult::Failed,
			default_escalates: false,
			documentation: Some("What this check means."),
			detail: None,
			outcome: CheckOutcome::Instances(instances),
		},
		&|_| "message".into(),
	)
	.await
	.expect("file at the cluster")
}

fn only(observed: CheckResult) -> Vec<CheckInstance> {
	vec![CheckInstance::plain(observed, None)]
}

async fn reachability(conn: &mut AsyncPgConnection, cluster_id: Uuid) -> Option<Issue> {
	Issue::list_by_source_ref_for_clusters(conn, CANOPY_SOURCE, REACHABILITY_REF, &[cluster_id])
		.await
		.unwrap()
		.into_iter()
		.next()
}

/// Age every filing on a cluster, as if it had gone quiet that long ago.
async fn age_filings(conn: &mut AsyncPgConnection, cluster_id: Uuid, minutes: i32) {
	sql_query(
		"UPDATE issues SET last_seen = NOW() - ($2 || ' minutes')::INTERVAL \
		 WHERE kubernetes_cluster_id = $1 AND source <> 'canopy'",
	)
	.bind::<sql_types::Uuid, _>(cluster_id)
	.bind::<sql_types::Text, _>(minutes.to_string())
	.execute(conn)
	.await
	.expect("age filings");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_check_lands_on_the_cluster_as_its_own() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let cluster = seed_cluster(&mut conn, "ops-main").await;
		let issue = file_at_cluster(
			&mut conn,
			cluster.id,
			"tailscale-api-proxy",
			only(CheckResult::Failed),
		)
		.await;
		assert_eq!(issue.kubernetes_cluster_id, Some(cluster.id));
		assert_eq!(issue.effective_result, Some(CheckResult::Failed));

		// The cluster's own entry, not qualified by any application type.
		CheckPolicy::get(
			&mut conn,
			SOURCE,
			&Namespace::Machine,
			"tailscale-api-proxy",
		)
		.await
		.unwrap()
		.expect("catalogued as the cluster's own");
	})
	.await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_later_filing_does_not_overwrite_an_operators_policy() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let cluster = seed_cluster(&mut conn, "ops-main").await;
		file_at_cluster(
			&mut conn,
			cluster.id,
			"node-pools",
			only(CheckResult::Passed),
		)
		.await;
		CheckPolicy::update(
			&mut conn,
			SOURCE,
			&Namespace::Machine,
			"node-pools",
			CheckResult::Warning,
			false,
			None,
			"operator",
		)
		.await
		.unwrap();

		let issue = file_at_cluster(
			&mut conn,
			cluster.id,
			"node-pools",
			only(CheckResult::Failed),
		)
		.await;
		assert_eq!(
			issue.effective_result,
			Some(CheckResult::Warning),
			"the operator's ceiling grades the filing",
		);
		let policy = CheckPolicy::get(&mut conn, SOURCE, &Namespace::Machine, "node-pools")
			.await
			.unwrap()
			.unwrap();
		assert_eq!(policy.ceiling, CheckResult::Warning);
	})
	.await
}

#[tokio::test(flavor = "multi_thread")]
async fn instances_are_graded_together_and_the_most_urgent_wins() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let cluster = seed_cluster(&mut conn, "ops-main").await;
		let issue = file_at_cluster(
			&mut conn,
			cluster.id,
			"node-pools",
			vec![
				CheckInstance {
					key: "general".into(),
					label: None,
					observed: CheckResult::Passed,
					detail: Some(serde_json::json!({"pool": "general"})),
				},
				CheckInstance {
					key: "gpu".into(),
					label: None,
					observed: CheckResult::Failed,
					detail: Some(serde_json::json!({"pool": "gpu"})),
				},
			],
		)
		.await;
		assert_eq!(issue.effective_result, Some(CheckResult::Failed));
		let instances = issue.stored_instances().expect("instances");
		assert_eq!(instances.0.len(), 2);
		assert_eq!(instances.degraded(), 1);
		assert_eq!(
			instances.0["gpu"].detail,
			Some(serde_json::json!({"pool": "gpu"}))
		);
		assert_eq!(instances.0["gpu"].effective, CheckResult::Failed);
		assert_eq!(instances.0["general"].effective, CheckResult::Passed);

		// The set is complete each time: a second filing replaces the first.
		let issue = file_at_cluster(
			&mut conn,
			cluster.id,
			"node-pools",
			vec![CheckInstance {
				key: "general".into(),
				label: None,
				observed: CheckResult::Passed,
				detail: Some(serde_json::json!({"pool": "general"})),
			}],
		)
		.await;
		assert_eq!(issue.effective_result, Some(CheckResult::Passed));
	})
	.await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cluster_issue_opens_no_incident_and_counts_towards_its_health() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let cluster = seed_cluster(&mut conn, "ops-main").await;
		file_at_cluster(
			&mut conn,
			cluster.id,
			"workloads-running",
			only(CheckResult::Failed),
		)
		.await;

		assert!(
			Scope::Cluster(cluster.id)
				.resolve_incident_target(&mut conn)
				.await
				.unwrap()
				.is_none(),
			"a cluster belongs to no group, so its issues belong to no target",
		);
		assert!(
			database::self_alerts::list(&mut conn, 100)
				.await
				.unwrap()
				.iter()
				.all(|i| i.kubernetes_cluster_id.is_none()),
			"a cluster's issue is the cluster's, not one of Canopy's own",
		);
		let checks = consolidated_checks_latest_for_cluster(&mut conn, cluster.id)
			.await
			.unwrap();
		assert_eq!(checks.health_state, HealthState::Unhealthy);
		assert!(
			checks
				.checks
				.iter()
				.any(|c| c.source == SOURCE && c.check == "workloads-running")
		);
	})
	.await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_silenced_cluster_check_presents_skipped_and_leaves_health() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let cluster = seed_cluster(&mut conn, "ops-main").await;
		file_at_cluster_as(
			&mut conn,
			CANOPY_SOURCE,
			cluster.id,
			"node-pools",
			only(CheckResult::Failed),
		)
		.await;

		let silence = ClusterSilencedRef::add(
			&mut conn,
			cluster.id,
			CANOPY_SOURCE,
			"node-pools",
			None,
			None,
		)
		.await
		.unwrap();
		assert_eq!(
			silence.r#ref, "node-pools",
			"a reserved source's ref is bare"
		);

		let checks = consolidated_checks_latest_for_cluster(&mut conn, cluster.id)
			.await
			.unwrap();
		let pools = checks
			.checks
			.iter()
			.find(|c| c.check == "node-pools")
			.unwrap();
		assert!(pools.silenced);
		assert_eq!(pools.effective, CheckResult::Skipped);
		assert_eq!(checks.health_state, HealthState::Healthy);

		// Another cluster is untouched by it.
		let other = seed_cluster(&mut conn, "ops-other").await;
		file_at_cluster_as(
			&mut conn,
			CANOPY_SOURCE,
			other.id,
			"node-pools",
			only(CheckResult::Failed),
		)
		.await;
		let checks = consolidated_checks_latest_for_cluster(&mut conn, other.id)
			.await
			.unwrap();
		assert_eq!(checks.health_state, HealthState::Unhealthy);

		assert_eq!(
			ClusterSilencedRef::list_for_cluster(&mut conn, cluster.id)
				.await
				.unwrap()
				.len(),
			1
		);
		ClusterSilencedRef::remove(&mut conn, cluster.id, CANOPY_SOURCE, "node-pools", None)
			.await
			.unwrap();
		assert!(
			ClusterSilencedRef::list_for_cluster(&mut conn, cluster.id)
				.await
				.unwrap()
				.is_empty()
		);
	})
	.await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cluster_gone_quiet_reads_unreachable_and_recovers() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let cluster = seed_cluster(&mut conn, "ops-main").await;
		file_at_cluster(
			&mut conn,
			cluster.id,
			"node-pools",
			only(CheckResult::Passed),
		)
		.await;

		Status::sweep_staleness(&mut conn).await.unwrap();
		assert!(
			reachability(&mut conn, cluster.id)
				.await
				.is_none_or(|i| !i.active),
			"a fresh cluster is reachable",
		);

		// Past the five-minute default.
		age_filings(&mut conn, cluster.id, 6).await;
		Status::sweep_staleness(&mut conn).await.unwrap();
		let issue = reachability(&mut conn, cluster.id).await.expect("filed");
		assert!(issue.active);
		assert_eq!(issue.effective_result, Some(CheckResult::Failed));

		// Filings resume.
		file_at_cluster(
			&mut conn,
			cluster.id,
			"node-pools",
			only(CheckResult::Passed),
		)
		.await;
		Status::sweep_staleness(&mut conn).await.unwrap();
		let issue = reachability(&mut conn, cluster.id).await.unwrap();
		assert!(!issue.active);
		assert_eq!(issue.effective_result, Some(CheckResult::Passed));
	})
	.await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cluster_never_filed_against_reads_as_never_reported() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let cluster = seed_cluster(&mut conn, "ops-main").await;
		Status::sweep_staleness(&mut conn).await.unwrap();
		let issue = reachability(&mut conn, cluster.id).await.expect("filed");
		assert!(
			issue.message.contains("has never reported"),
			"{}",
			issue.message
		);
	})
	.await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_decommissioned_checks_filing_is_not_hearing_from_the_cluster() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let cluster = seed_cluster(&mut conn, "ops-main").await;
		file_at_cluster(
			&mut conn,
			cluster.id,
			"node-pools",
			only(CheckResult::Passed),
		)
		.await;
		let heard = Issue::source_freshness_for_clusters(&mut conn, &[cluster.id])
			.await
			.unwrap();
		assert_eq!(heard.len(), 1);

		// The check leaves the catalog, so it presents nowhere and the filing
		// behind it no longer says the cluster was heard from.
		CheckPolicy::decommission(
			&mut conn,
			SOURCE,
			&Namespace::Machine,
			"node-pools",
			"an operator",
		)
		.await
		.unwrap();
		assert!(
			Issue::source_freshness_for_clusters(&mut conn, &[cluster.id])
				.await
				.unwrap()
				.is_empty()
		);
	})
	.await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clusters_threshold_defaults_to_five_minutes_and_governs_the_sweep() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let cluster = seed_cluster(&mut conn, "ops-main").await;
		assert_eq!(cluster.alert_when_down_for.0.as_secs(), 300);

		KubernetesCluster::set_alert_when_down_for(
			&mut conn,
			cluster.id,
			jiff::SignedDuration::from_mins(30),
		)
		.await
		.unwrap();
		file_at_cluster(
			&mut conn,
			cluster.id,
			"node-pools",
			only(CheckResult::Passed),
		)
		.await;
		age_filings(&mut conn, cluster.id, 10).await;
		Status::sweep_staleness(&mut conn).await.unwrap();
		assert!(
			reachability(&mut conn, cluster.id)
				.await
				.is_none_or(|i| !i.active),
			"ten minutes is inside a thirty-minute threshold",
		);

		assert!(
			KubernetesCluster::set_alert_when_down_for(
				&mut conn,
				cluster.id,
				jiff::SignedDuration::ZERO,
			)
			.await
			.is_err()
		);
	})
	.await
}

/// A source reports its whole set at once, so once the cluster has gone quiet
/// past its threshold, every check that report carried is marked quiet.
#[tokio::test(flavor = "multi_thread")]
async fn a_quiet_clusters_checks_present_muted() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let cluster = seed_cluster(&mut conn, "ops-cadence").await;
		for check in ["node-pools", "pod-unschedulable"] {
			file_at_cluster(&mut conn, cluster.id, check, only(CheckResult::Passed)).await;
		}

		let checks = consolidated_checks_latest_for_cluster(&mut conn, cluster.id)
			.await
			.unwrap();
		let names: Vec<&str> = checks.checks.iter().map(|c| c.check.as_str()).collect();
		assert!(names.contains(&"node-pools"), "{names:?}");
		assert!(names.contains(&"pod-unschedulable"), "{names:?}");
		assert!(checks.checks.iter().all(|c| !c.quiet));

		age_filings(&mut conn, cluster.id, 60).await;
		let checks = consolidated_checks_latest_for_cluster(&mut conn, cluster.id)
			.await
			.unwrap();
		let filed: Vec<_> = checks
			.checks
			.iter()
			.filter(|c| c.source == SOURCE)
			.collect();
		assert_eq!(filed.len(), 2);
		assert!(filed.iter().all(|c| c.quiet), "the cluster has gone quiet");
	})
	.await
}
