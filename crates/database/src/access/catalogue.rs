//! The catalogue of nouns a permission is a verb on.
//!
//! One table in the [`nouns!`] invocation carries each noun's stored name, its
//! label, its section and the verbs it accepts, so that no consumer keeps a
//! second list of them.

use serde::{Deserialize, Serialize};

// spec: ACCROL#the-catalogue

/// What a permission may do to a noun.
///
/// Write implies Read, on a noun that accepts Read: see [`Permission::implied`].
#[derive(
	Clone,
	Copy,
	Debug,
	PartialEq,
	Eq,
	PartialOrd,
	Ord,
	Hash,
	Serialize,
	Deserialize,
	utoipa::ToSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Verb {
	Read,
	Write,
}

impl Verb {
	pub const ALL: [Verb; 2] = [Verb::Read, Verb::Write];

	/// The name the verb is stored under.
	pub const fn as_str(self) -> &'static str {
		match self {
			Verb::Read => "read",
			Verb::Write => "write",
		}
	}

	pub fn from_name(name: &str) -> Option<Self> {
		match name {
			"read" => Some(Verb::Read),
			"write" => Some(Verb::Write),
			_ => None,
		}
	}
}

impl std::fmt::Display for Verb {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str(self.as_str())
	}
}

/// A group of nouns, as the catalogue and the operator interface present them.
#[derive(
	Clone,
	Copy,
	Debug,
	PartialEq,
	Eq,
	PartialOrd,
	Ord,
	Hash,
	Serialize,
	Deserialize,
	utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Section {
	Fleet,
	NamesAndCertificates,
	BackupsAndRestores,
	Releases,
	Monitoring,
	Access,
}

impl Section {
	pub const fn label(self) -> &'static str {
		match self {
			Section::Fleet => "Fleet",
			Section::NamesAndCertificates => "Names and certificates",
			Section::BackupsAndRestores => "Backups and restores",
			Section::Releases => "Releases",
			Section::Monitoring => "Monitoring",
			Section::Access => "Access",
		}
	}
}

macro_rules! nouns {
	($(
		$variant:ident = $name:literal, $label:literal, $section:ident, $verbs:ident;
	)*) => {
		/// A thing a permission applies to.
		#[derive(
			Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
			utoipa::ToSchema,
		)]
		pub enum Noun {
			$(
				#[serde(rename = $name)]
				#[schema(rename = $name)]
				$variant,
			)*
		}

		impl Noun {
			/// Every noun, in the catalogue's order.
			pub const ALL: &'static [Noun] = &[$(Noun::$variant,)*];

			/// The name the noun is stored and carried under.
			pub const fn as_str(self) -> &'static str {
				match self {
					$(Noun::$variant => $name,)*
				}
			}

			pub const fn label(self) -> &'static str {
				match self {
					$(Noun::$variant => $label,)*
				}
			}

			pub const fn section(self) -> Section {
				match self {
					$(Noun::$variant => Section::$section,)*
				}
			}

			/// Whether the noun accepts the verb.
			pub const fn accepts(self, verb: Verb) -> bool {
				match self {
					$(Noun::$variant => nouns!(@accepts $verbs, verb),)*
				}
			}
		}
	};
	(@accepts Both, $verb:ident) => { true };
	(@accepts ReadOnly, $verb:ident) => { matches!($verb, Verb::Read) };
	(@accepts WriteOnly, $verb:ident) => { matches!($verb, Verb::Write) };
}

nouns! {
	Groups = "groups", "Groups", Fleet, Both;
	Projects = "projects", "Projects", Fleet, Both;
	Machines = "machines", "Machines", Fleet, Both;
	Applications = "applications", "Applications", Fleet, Both;
	Status = "status", "Status", Fleet, ReadOnly;
	StatusReports = "status_reports", "Status reports", Fleet, WriteOnly;
	Checks = "checks", "Checks", Fleet, Both;
	MaintenanceWindows = "maintenance_windows", "Maintenance windows", Fleet, Both;
	UpgradePlans = "upgrade_plans", "Upgrade plans", Fleet, Both;
	AnsibleVariables = "ansible_variables", "Ansible variables", Fleet, Both;
	SecretAnsibleValues = "secret_ansible_values", "Secret Ansible values", Fleet, Both;
	AnsibleRuns = "ansible_runs", "Ansible runs", Fleet, Both;
	TamanuSignInTokens = "tamanu_sign_in_tokens", "Tamanu sign-in tokens", Fleet, Both;
	KubernetesClusters = "kubernetes_clusters", "Kubernetes clusters", Fleet, Both;
	ClusterRelayConnection = "cluster_relay_connection", "Cluster relay connection", Fleet, WriteOnly;
	Domains = "domains", "Domains", NamesAndCertificates, Both;
	DnsNames = "dns_names", "DNS names", NamesAndCertificates, Both;
	TlsCertificates = "tls_certificates", "TLS certificates", NamesAndCertificates, Both;
	Backups = "backups", "Backups", BackupsAndRestores, Both;
	BackupRuns = "backup_runs", "Backup runs", BackupsAndRestores, WriteOnly;
	RestoreReplicas = "restore_replicas", "Restore replicas", BackupsAndRestores, Both;
	RestoreReplicaWork = "restore_replica_work", "Restore replica work", BackupsAndRestores, WriteOnly;
	RestoreHealthReports = "restore_health_reports", "Restore-health reports", BackupsAndRestores, WriteOnly;
	ReportingSchemas = "reporting_schemas", "Reporting schemas", BackupsAndRestores, Both;
	Escrow = "escrow", "Escrow", BackupsAndRestores, Both;
	Versions = "versions", "Versions", Releases, Both;
	Artifacts = "artifacts", "Artifacts", Releases, Both;
	Incidents = "incidents", "Incidents", Monitoring, Both;
	Notes = "notes", "Notes", Monitoring, Both;
	IncidentMemory = "incident_memory", "Incident memory", Monitoring, Both;
	Vulnerabilities = "vulnerabilities", "Vulnerabilities", Monitoring, Both;
	VulnerabilityReports = "vulnerability_reports", "Vulnerability reports", Monitoring, WriteOnly;
	VulnerabilityTriageDecisions = "vulnerability_triage_decisions", "Vulnerability triage decisions", Monitoring, Both;
	Principals = "principals", "Principals", Access, Both;
	Roles = "roles", "Roles", Access, Both;
	Grants = "grants", "Grants", Access, Both;
	RelyingParties = "relying_parties", "Relying parties", Access, Both;
	IdentityTokens = "identity_tokens", "Identity tokens", Access, WriteOnly;
	AuditLog = "audit_log", "Audit log", Access, ReadOnly;
	SqlPlayground = "sql_playground", "SQL playground", Access, ReadOnly;
	CanopySettings = "canopy_settings", "Canopy settings", Access, Both;
}

impl Noun {
	/// The noun stored under `name`.
	pub fn from_name(name: &str) -> Option<Self> {
		Self::ALL.iter().copied().find(|noun| noun.as_str() == name)
	}

	/// The verbs the noun accepts.
	pub fn verbs(self) -> impl Iterator<Item = Verb> {
		Verb::ALL
			.into_iter()
			.filter(move |verb| self.accepts(*verb))
	}
}

impl std::fmt::Display for Noun {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str(self.as_str())
	}
}

/// A verb on a noun that accepts it.
#[derive(
	Clone,
	Copy,
	Debug,
	PartialEq,
	Eq,
	PartialOrd,
	Ord,
	Hash,
	Serialize,
	Deserialize,
	utoipa::ToSchema,
)]
pub struct Permission {
	/// The noun the permission is on.
	pub noun: Noun,
	/// The verb it allows.
	pub verb: Verb,
}

impl Permission {
	/// The permission, or `None` where the noun does not accept the verb.
	pub fn new(noun: Noun, verb: Verb) -> Option<Self> {
		noun.accepts(verb).then_some(Self { noun, verb })
	}

	/// Every permission the catalogue holds.
	pub fn all() -> impl Iterator<Item = Self> {
		Noun::ALL.iter().flat_map(|noun| {
			noun.verbs().map(|verb| Self {
				noun: *noun,
				verb: verb,
			})
		})
	}

	/// The permissions holding this one also holds: Write on a noun that
	/// accepts Read holds Read.
	pub fn implied(self) -> impl Iterator<Item = Self> {
		let read = (self.verb == Verb::Write && self.noun.accepts(Verb::Read)).then_some(Self {
			noun: self.noun,
			verb: Verb::Read,
		});
		std::iter::once(self).chain(read)
	}
}

impl std::fmt::Display for Permission {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "{} {}", self.verb, self.noun.label())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The catalogue table of the roles spec: each row's section, noun label
	/// and verbs.
	fn spec_rows() -> Vec<(String, String, Vec<Verb>)> {
		let spec = include_str!("../../../../.workhorse/specs/private-server/access/roles.md");
		spec.split("## The catalogue")
			.nth(1)
			.expect("the catalogue section")
			.split("\n## ")
			.next()
			.unwrap()
			.lines()
			.filter(|line| line.starts_with("| "))
			.skip(2)
			.map(|line| {
				let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
				let verbs = cells[2]
					.split(',')
					.map(|v| match v.trim() {
						"Read" => Verb::Read,
						"Write" => Verb::Write,
						other => panic!("unknown verb {other}"),
					})
					.collect();
				(cells[0].to_string(), cells[1].to_string(), verbs)
			})
			.collect()
	}

	// spec: ACCROL#the-catalogue
	#[test]
	fn the_catalogue_matches_the_spec_row_for_row() {
		let rows = spec_rows();
		let nouns: Vec<_> = Noun::ALL
			.iter()
			.map(|noun| {
				(
					noun.section().label().to_string(),
					noun.label().to_string(),
					noun.verbs().collect::<Vec<_>>(),
				)
			})
			.collect();
		assert_eq!(nouns, rows);
	}

	#[test]
	fn stored_names_are_unique_and_round_trip() {
		for noun in Noun::ALL {
			assert_eq!(Noun::from_name(noun.as_str()), Some(*noun));
			assert_eq!(
				serde_json::to_value(noun).unwrap(),
				serde_json::Value::String(noun.as_str().to_string())
			);
		}
		let mut names: Vec<_> = Noun::ALL.iter().map(|n| n.as_str()).collect();
		names.sort_unstable();
		names.dedup();
		assert_eq!(names.len(), Noun::ALL.len());
	}

	// spec: ACCROL#permissions
	#[test]
	fn write_implies_read_only_where_the_noun_accepts_read() {
		let write = |noun| Permission::new(noun, Verb::Write).unwrap();
		assert_eq!(
			write(Noun::Groups).implied().collect::<Vec<_>>(),
			[
				write(Noun::Groups),
				Permission::new(Noun::Groups, Verb::Read).unwrap()
			]
		);
		assert_eq!(
			write(Noun::StatusReports).implied().collect::<Vec<_>>(),
			[write(Noun::StatusReports)]
		);
		assert!(Permission::new(Noun::AuditLog, Verb::Write).is_none());
	}
}
