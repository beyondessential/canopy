//! What the tailnet policy grants on Canopy: the Canopy capability value each
//! caller carries, and default homepages.
//!
//! Spec: `ACCGRT#canopy-capability-value` and `ACCGRT#resolving-policy-sources`,
//! and `.workhorse/specs/private-server/homepage.md` (id `HOME`), "The default
//! homepage".

use std::collections::{HashMap, HashSet};

use database::{
	access::{grants::CapabilityValues, principals::normalise_login},
	operator_homepages,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The Canopy application capability, whose values carry the keys a tailnet
/// grant tests and a default homepage, and the service tag a grant must target
/// for them to count.
pub const CANOPY_CAP: &str = "bes.au/cap/canopy";
pub const CANOPY_SERVICE_TAG: &str = "tag:server-canopy";

/// The subset of the tailnet policy file Canopy reads.
#[derive(Debug, Deserialize)]
pub(super) struct PolicyFile {
	#[serde(default)]
	groups: HashMap<String, Vec<String>>,
	#[serde(default)]
	grants: Vec<Grant>,
}

#[derive(Debug, Deserialize)]
struct Grant {
	#[serde(default)]
	src: Vec<String>,
	#[serde(default)]
	dst: Vec<String>,
	#[serde(default)]
	app: HashMap<String, Vec<serde_json::Value>>,
}

/// Who a grant's source covers, as the permissions page reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceCoverage {
	/// A group the policy defines, listing this many members.
	Group { members: usize },
	/// The one person the source names.
	Person,
	/// Everyone on the tailnet: `autogroup:member` and `*`.
	Everyone,
	/// No one: a group the policy does not define, or a source Canopy does not
	/// resolve to tailnet users.
	NoOne,
}

/// A source of a grant conferring a level, as the policy writes it, with who
/// it covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ConferringSource {
	/// The source as written in the grant.
	pub source: String,
	/// Who it resolves to.
	pub covers: SourceCoverage,
}

/// The callers a set of sources covers.
#[derive(Debug, Default, Clone)]
struct Coverage {
	/// Lowercased logins.
	logins: HashSet<String>,
	everyone: bool,
}

impl Coverage {
	fn covers(&self, login: &str) -> bool {
		self.everyone || self.logins.contains(login)
	}

	fn extend(&mut self, other: &Self) {
		self.everyone |= other.everyone;
		self.logins.extend(other.logins.iter().cloned());
	}
}

/// One grant of the policy that gives callers Canopy capability values.
#[derive(Debug, Clone)]
struct PolicyGrant {
	coverage: Coverage,
	/// Each source as written, with who it covers.
	sources: Vec<ConferringSource>,
	/// The grant's values, each an object of keys.
	values: Vec<serde_json::Map<String, serde_json::Value>>,
}

/// A default homepage a grant gives its sources.
#[derive(Debug, Clone)]
struct HomeGrant {
	path: String,
	priority: f64,
	coverage: Coverage,
}

/// A Canopy capability value the policy gives, and who gives it to whom.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct PolicyValue {
	/// The keys of the value.
	#[schema(value_type = Object)]
	pub value: serde_json::Map<String, serde_json::Value>,
	/// The sources of the policy grant carrying it, as written.
	pub sources: Vec<ConferringSource>,
}

/// Everything one read of the policy grants on Canopy.
#[derive(Debug, Default, Clone)]
pub(super) struct PolicyGrants {
	grants: Vec<PolicyGrant>,
	homes: Vec<HomeGrant>,
}

impl PolicyGrants {
	pub(super) fn resolve(policy: &PolicyFile) -> Self {
		let mut out = Self::default();
		for grant in &policy.grants {
			if !grant.dst.iter().any(|d| d == CANOPY_SERVICE_TAG) {
				continue;
			}
			let Some(values) = grant.app.get(CANOPY_CAP) else {
				continue;
			};
			let sources: Vec<_> = grant
				.src
				.iter()
				.map(|src| resolve_source(policy, src))
				.collect();
			let mut grant_coverage = Coverage::default();
			for (_, coverage) in &sources {
				grant_coverage.extend(coverage);
			}

			out.grants.push(PolicyGrant {
				coverage: grant_coverage.clone(),
				sources: sources.iter().map(|(source, _)| source.clone()).collect(),
				values: values
					.iter()
					.filter_map(|value| value.as_object().cloned())
					.collect(),
			});

			for value in values {
				let Some(path) = value.get("home").and_then(serde_json::Value::as_str) else {
					continue;
				};
				if !operator_homepages::is_valid_path(path) {
					tracing::warn!(home = %path, "canopy grant carries a home that is not a page's path; ignoring");
					continue;
				}
				out.homes.push(HomeGrant {
					path: path.to_owned(),
					priority: value
						.get("priority")
						.and_then(serde_json::Value::as_f64)
						.unwrap_or(0.0),
					coverage: grant_coverage.clone(),
				});
			}
		}
		out
	}

	/// The Canopy capability value a lowercased login carries: each value of
	/// each policy grant whose sources cover it.
	// spec: ACCGRT#canopy-capability-value
	pub(super) fn capabilities(&self, login: &str) -> CapabilityValues {
		CapabilityValues(
			self.grants
				.iter()
				.filter(|grant| grant.coverage.covers(login))
				.flat_map(|grant| grant.values.iter().cloned())
				.collect(),
		)
	}

	/// Every value the policy gives, with the sources that give it.
	pub(super) fn values(&self) -> Vec<PolicyValue> {
		self.grants
			.iter()
			.flat_map(|grant| {
				grant.values.iter().map(|value| PolicyValue {
					value: value.clone(),
					sources: grant.sources.clone(),
				})
			})
			.collect()
	}

	/// The lowercased logins the policy's sources name, and whether one of them
	/// covers everyone on the tailnet.
	pub(super) fn covered_logins(&self) -> (Vec<String>, bool) {
		let mut logins: HashSet<String> = HashSet::new();
		let mut everyone = false;
		for grant in &self.grants {
			everyone |= grant.coverage.everyone;
			logins.extend(grant.coverage.logins.iter().cloned());
		}
		let mut logins: Vec<String> = logins.into_iter().collect();
		logins.sort();
		(logins, everyone)
	}

	/// The default homepage the policy gives a lowercased login.
	pub(super) fn default_home(&self, login: &str) -> Option<String> {
		choose_default_home(
			self.homes
				.iter()
				.filter(|home| home.coverage.covers(login))
				.map(|home| (home.path.as_str(), home.priority)),
		)
		.map(ToOwned::to_owned)
	}
}

/// Resolve one grant source to the callers it covers.
fn resolve_source(policy: &PolicyFile, src: &str) -> (ConferringSource, Coverage) {
	let mut coverage = Coverage::default();
	let covers = match src {
		"*" | "autogroup:member" => {
			coverage.everyone = true;
			SourceCoverage::Everyone
		}
		// Tagged devices never reach the operator surface, so a tagged source
		// covers no one who could hold a level.
		"autogroup:tagged" => SourceCoverage::NoOne,
		s if s.starts_with("autogroup:") || s.starts_with("tag:") => {
			tracing::warn!(source = %s, "canopy grant uses a source Canopy does not resolve; ignoring");
			SourceCoverage::NoOne
		}
		s if s.starts_with("group:") => match policy.groups.get(s) {
			Some(members) => {
				coverage
					.logins
					.extend(members.iter().map(|m| normalise_login(m)));
				SourceCoverage::Group {
					members: members.len(),
				}
			}
			None => {
				tracing::warn!(group = %s, "canopy grant references an undefined group; ignoring");
				SourceCoverage::NoOne
			}
		},
		s if s.contains('@') => {
			coverage.logins.insert(normalise_login(s));
			SourceCoverage::Person
		}
		s => {
			tracing::warn!(source = %s, "canopy grant uses a source Canopy does not resolve; ignoring");
			SourceCoverage::NoOne
		}
	};
	(
		ConferringSource {
			source: src.to_owned(),
			covers,
		},
		coverage,
	)
}

/// How many segments a path has, not counting empty ones, so a trailing `/`
/// adds none.
fn segments(path: &str) -> usize {
	path.split('/').filter(|s| !s.is_empty()).count()
}

/// Pick one default homepage from those a person's grants give them: the
/// highest priority, then the path with the most segments, then the path
/// first in alphabetical order.
// spec: HOME#the-default-homepage
pub fn choose_default_home<'a>(
	candidates: impl IntoIterator<Item = (&'a str, f64)>,
) -> Option<&'a str> {
	candidates
		.into_iter()
		.max_by(|(a, a_priority), (b, b_priority)| {
			a_priority
				.total_cmp(b_priority)
				.then_with(|| segments(a).cmp(&segments(b)))
				.then_with(|| b.cmp(a))
		})
		.map(|(path, _)| path)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn resolve(json: serde_json::Value) -> PolicyGrants {
		PolicyGrants::resolve(&serde_json::from_value(json).unwrap())
	}

	#[test]
	fn default_home_goes_to_the_highest_priority() {
		assert_eq!(
			choose_default_home([("/fleet/pm/projects", 0.0), ("/status", 2.0)]),
			Some("/status"),
		);
	}

	#[test]
	fn default_home_at_equal_priority_goes_to_more_segments() {
		assert_eq!(
			choose_default_home([("/status", 1.0), ("/fleet/pm", 1.0)]),
			Some("/fleet/pm"),
		);
	}

	#[test]
	fn a_trailing_slash_adds_no_segment() {
		// `/zebra/` has one segment, as `/alpha` does, so alphabetical order
		// decides.
		assert_eq!(
			choose_default_home([("/zebra/", 0.0), ("/alpha", 0.0)]),
			Some("/alpha"),
		);
	}

	#[test]
	fn default_home_at_equal_priority_and_segments_goes_alphabetically() {
		assert_eq!(
			choose_default_home([("/fleet/pm", 0.0), ("/fleet/groups", 0.0)]),
			Some("/fleet/groups"),
		);
	}

	#[test]
	fn no_homes_no_default() {
		assert_eq!(choose_default_home([]), None);
	}

	use database::access::grants::CapabilityOperator;

	fn has(grants: &PolicyGrants, login: &str, key: &str) -> bool {
		grants
			.capabilities(login)
			.meet(key, CapabilityOperator::Equals, &serde_json::json!(true))
	}

	// spec: ACCGRT#resolving-policy-sources
	#[test]
	fn group_source_resolves_to_members_whatever_their_case() {
		let grants = resolve(serde_json::json!({
			"groups": { "group:ops": ["Felix@BES.au", "sam@bes.au"] },
			"grants": [{
				"app": { "bes.au/cap/canopy": [{ "admin": true }] },
				"dst": ["tag:server-canopy"],
				"src": ["group:ops"],
			}],
		}));
		assert!(has(&grants, "felix@bes.au", "admin"));
		assert!(has(&grants, "sam@bes.au", "admin"));
		assert!(!has(&grants, "other@bes.au", "admin"));
	}

	// spec: ACCGRT#canopy-capability-value
	#[test]
	fn a_value_on_the_canopy_tag_is_carried_and_on_another_tag_is_not() {
		let on_tag = resolve(serde_json::json!({
			"groups": { "group:pm": ["pat@bes.au"] },
			"grants": [{
				"app": { "bes.au/cap/canopy": [{ "pm": true }] },
				"dst": ["tag:server-canopy"],
				"src": ["group:pm"],
			}],
		}));
		assert!(has(&on_tag, "pat@bes.au", "pm"));

		let elsewhere = resolve(serde_json::json!({
			"groups": { "group:pm": ["pat@bes.au"] },
			"grants": [{
				"app": { "bes.au/cap/canopy": [{ "pm": true }] },
				"dst": ["tag:server-other"],
				"src": ["group:pm"],
			}],
		}));
		assert!(!has(&elsewhere, "pat@bes.au", "pm"));
	}

	#[test]
	fn a_caller_carries_the_values_of_every_grant_covering_it() {
		let grants = resolve(serde_json::json!({
			"grants": [
				{
					"app": { "bes.au/cap/canopy": [{ "admin": true }, { "pm": true }] },
					"dst": ["tag:server-canopy"],
					"src": ["dana@bes.au"],
				},
				{
					"app": { "bes.au/cap/canopy": [{ "teams": ["ops"] }] },
					"dst": ["tag:server-canopy"],
					"src": ["*"],
				},
			],
		}));
		let dana = grants.capabilities("dana@bes.au");
		assert_eq!(dana.0.len(), 3);
		assert!(dana.meet(
			"teams",
			CapabilityOperator::Contains,
			&serde_json::json!("ops")
		));
		assert_eq!(grants.capabilities("other@bes.au").0.len(), 1);
	}

	#[test]
	fn another_capability_gives_nothing() {
		let grants = resolve(serde_json::json!({
			"grants": [{
				"app": { "bes.au/cap/other": [{ "admin": true, "home": "/fleet/pm" }] },
				"dst": ["tag:server-canopy"],
				"src": ["dana@bes.au"],
			}],
		}));
		assert!(grants.capabilities("dana@bes.au").0.is_empty());
		assert_eq!(grants.default_home("dana@bes.au"), None);
	}

	#[test]
	fn star_and_autogroup_member_cover_everyone() {
		for source in ["*", "autogroup:member"] {
			let grants = resolve(serde_json::json!({
				"grants": [{
					"app": { "bes.au/cap/canopy": [{ "pm": true }] },
					"dst": ["tag:server-canopy"],
					"src": [source],
				}],
			}));
			assert!(has(&grants, "anyone@bes.au", "pm"), "{source}");
			assert_eq!(grants.covered_logins(), (Vec::new(), true));
		}
	}

	#[test]
	fn unresolved_sources_cover_no_one() {
		let grants = resolve(serde_json::json!({
			"grants": [{
				"app": { "bes.au/cap/canopy": [{ "admin": true }] },
				"dst": ["tag:server-canopy"],
				"src": ["autogroup:tagged", "tag:server-canopy", "autogroup:admin", "group:missing"],
			}],
		}));
		assert!(grants.capabilities("anyone@bes.au").0.is_empty());
		assert_eq!(grants.covered_logins(), (Vec::new(), false));
	}

	#[test]
	fn the_logins_the_policy_names_are_listed_lowercased() {
		let grants = resolve(serde_json::json!({
			"groups": { "group:pm": ["Pat@BES.au"] },
			"grants": [{
				"app": { "bes.au/cap/canopy": [{ "pm": true }] },
				"dst": ["tag:server-canopy"],
				"src": ["group:pm", "Dana@BES.au"],
			}],
		}));
		assert_eq!(
			grants.covered_logins(),
			(vec!["dana@bes.au".into(), "pat@bes.au".into()], false)
		);
	}

	#[test]
	fn sources_are_reported_as_written_with_who_they_cover() {
		let grants = resolve(serde_json::json!({
			"groups": { "group:pm": ["a@bes.au", "b@bes.au", "c@bes.au"] },
			"grants": [
				{
					"app": { "bes.au/cap/canopy": [{ "pm": true }] },
					"dst": ["tag:server-canopy"],
					"src": ["group:pm", "Dana@BES.au", "*", "autogroup:member", "group:missing", "autogroup:admin"],
				},
				{
					"app": { "bes.au/cap/canopy": [{ "pm": true }] },
					"dst": ["tag:server-canopy"],
					"src": ["group:pm"],
				},
			],
		}));
		let values = grants.values();
		assert_eq!(values.len(), 2);
		assert_eq!(
			values[0].sources,
			vec![
				ConferringSource {
					source: "group:pm".into(),
					covers: SourceCoverage::Group { members: 3 },
				},
				ConferringSource {
					source: "Dana@BES.au".into(),
					covers: SourceCoverage::Person,
				},
				ConferringSource {
					source: "*".into(),
					covers: SourceCoverage::Everyone,
				},
				ConferringSource {
					source: "autogroup:member".into(),
					covers: SourceCoverage::Everyone,
				},
				ConferringSource {
					source: "group:missing".into(),
					covers: SourceCoverage::NoOne,
				},
				ConferringSource {
					source: "autogroup:admin".into(),
					covers: SourceCoverage::NoOne,
				},
			],
		);
		assert_eq!(values[1].sources.len(), 1);
	}

	#[test]
	fn home_is_given_to_the_grants_sources_on_the_canopy_tag_only() {
		let grants = resolve(serde_json::json!({
			"groups": { "group:pm": ["pat@bes.au"] },
			"grants": [
				{
					"app": { "bes.au/cap/canopy": [{ "pm": true, "home": "/fleet/pm" }] },
					"dst": ["tag:server-canopy"],
					"src": ["group:pm"],
				},
				{
					"app": { "bes.au/cap/canopy": [{ "home": "/elsewhere", "priority": 9 }] },
					"dst": ["tag:server-other"],
					"src": ["*"],
				},
			],
		}));
		assert_eq!(
			grants.default_home("pat@bes.au").as_deref(),
			Some("/fleet/pm")
		);
		assert_eq!(grants.default_home("other@bes.au"), None);
	}

	#[test]
	fn a_home_that_is_not_a_page_path_is_ignored() {
		for home in [
			"//evil.example",
			"https://evil.example/status",
			"fleet",
			"/",
			"/status?x=1",
			"/status#top",
		] {
			let grants = resolve(serde_json::json!({
				"grants": [{
					"app": { "bes.au/cap/canopy": [{ "home": home, "priority": 5 }, { "home": "/status" }] },
					"dst": ["tag:server-canopy"],
					"src": ["*"],
				}],
			}));
			assert_eq!(
				grants.default_home("anyone@bes.au").as_deref(),
				Some("/status"),
				"{home:?} should be ignored",
			);
		}
	}

	#[test]
	fn a_priority_that_is_not_a_number_ranks_at_zero() {
		let grants = resolve(serde_json::json!({
			"grants": [{
				"app": { "bes.au/cap/canopy": [
					{ "home": "/status", "priority": "10" },
					{ "home": "/fleet/pm", "priority": 0 },
				] },
				"dst": ["tag:server-canopy"],
				"src": ["*"],
			}],
		}));
		// Were "10" read as ten, `/status` would win.
		assert_eq!(
			grants.default_home("anyone@bes.au").as_deref(),
			Some("/fleet/pm")
		);
	}

	#[test]
	fn homes_from_several_grants_settle_by_priority() {
		let grants = resolve(serde_json::json!({
			"groups": { "group:pm": ["pat@bes.au"] },
			"grants": [
				{
					"app": { "bes.au/cap/canopy": [{ "home": "/fleet/pm/deep/path" }] },
					"dst": ["tag:server-canopy"],
					"src": ["*"],
				},
				{
					"app": { "bes.au/cap/canopy": [{ "home": "/status", "priority": 1 }] },
					"dst": ["tag:server-canopy"],
					"src": ["group:pm"],
				},
			],
		}));
		assert_eq!(
			grants.default_home("pat@bes.au").as_deref(),
			Some("/status")
		);
		assert_eq!(
			grants.default_home("anyone@bes.au").as_deref(),
			Some("/fleet/pm/deep/path"),
		);
	}
}
