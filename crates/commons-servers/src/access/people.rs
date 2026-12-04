//! Making the person principals the tailnet policy names.

use commons_errors::Result;
use database::access::principals::Principal;
use diesel_async::AsyncPgConnection;

use crate::tailnet_directory::TailnetDirectory;

/// Make a person principal, holding the tailnet login credential for its login,
/// for each login the tailnet policy covers that holds none, and return how many
/// were made. A source that covers everyone on the tailnet covers each member the
/// tailnet lists.
///
/// Nothing is made before a policy read has succeeded.
// spec: ACCGRT#provisioning
pub async fn provision_people(
	conn: &mut AsyncPgConnection,
	directory: &TailnetDirectory,
) -> Result<usize> {
	let summary = directory.policy_summary().await;
	if summary.read_at.is_none() {
		return Ok(0);
	}

	let mut logins = summary.logins;
	if summary.everyone {
		logins.extend(
			directory
				.users()
				.await
				.into_iter()
				.map(|member| database::access::principals::normalise_login(&member.login)),
		);
	}
	logins.sort();
	logins.dedup();

	// Which logins are already held is one query, not one per login: a source
	// covering everyone on the tailnet covers every member of it.
	let held = database::access::credentials::Credential::live_logins_among(conn, &logins).await?;

	let mut made = 0;
	for login in logins {
		if !held.contains(&login.trim().to_lowercase()) {
			Principal::person_for_login(conn, &login).await?;
			made += 1;
		}
	}
	Ok(made)
}
