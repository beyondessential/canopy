//! The `sql_playground_permission` migration gives Read on the SQL playground to
//! every role holding Write on Canopy settings, which the playground asked of
//! its callers before it had a permission of its own.
// spec: QRY#sql-playground

use diesel::sql_types;
use diesel_async::{RunQueryDsl, SimpleAsyncConnection as _};
use uuid::Uuid;

const MIGRATION_UP: &str =
	include_str!("../../../../migrations/2026-12-04-212215-0000_sql_playground_permission/up.sql");

#[derive(diesel::QueryableByName)]
struct Row {
	#[diesel(sql_type = sql_types::Text)]
	name: String,
}

#[tokio::test(flavor = "multi_thread")]
async fn gives_the_playground_to_roles_that_write_canopy_settings() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let [settings_writer, settings_reader] = [(); 2].map(|_| Uuid::new_v4());
		conn.batch_execute(&format!(
			"INSERT INTO roles (id, name) VALUES
			 	('{settings_writer}', 'settings writer'),
			 	('{settings_reader}', 'settings reader');
			 INSERT INTO role_permissions (role_id, noun, verb) VALUES
			 	('{settings_writer}', 'canopy_settings', 'write'),
			 	('{settings_reader}', 'canopy_settings', 'read');"
		))
		.await
		.unwrap();

		conn.batch_execute(MIGRATION_UP).await.unwrap();

		let holders: Vec<String> = diesel::sql_query(
			"SELECT roles.name FROM roles
			 JOIN role_permissions ON role_permissions.role_id = roles.id
			 WHERE noun = 'sql_playground' AND verb = 'read'",
		)
		.load::<Row>(&mut conn)
		.await
		.unwrap()
		.into_iter()
		.map(|row| row.name)
		.collect();

		assert!(holders.iter().any(|name| name == "settings writer"));
		assert!(!holders.iter().any(|name| name == "settings reader"));
		assert!(!holders.iter().any(|name| name == "everyone"));
	})
	.await
}
