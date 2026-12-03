//! Who may call Canopy: principals, the credentials they authenticate by, the
//! roles they hold, and the grants that give roles by a condition.
//!
//! Spec: `ACC`, `ACCROL` and `ACCGRT` under
//! `.workhorse/specs/private-server/access/`.

pub mod catalogue;
pub mod credentials;
pub mod effective;
pub mod grants;
pub mod guards;
pub mod holdings;
pub mod principals;
pub mod roles;
pub mod token_expiry;

/// A closed set of strings stored as Postgres `TEXT`, held to the set by a
/// `CHECK` in the migration that makes the column.
macro_rules! text_enum {
	(
		$(#[$meta:meta])*
		$vis:vis enum $name:ident {
			$( $(#[$vmeta:meta])* $variant:ident = $str:literal ),+ $(,)?
		}
	) => {
		$(#[$meta])*
		#[derive(
			Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord,
			serde::Serialize, serde::Deserialize,
			diesel::expression::AsExpression, diesel::deserialize::FromSqlRow,
			utoipa::ToSchema,
		)]
		#[diesel(sql_type = diesel::sql_types::Text)]
		$vis enum $name {
			$( $(#[$vmeta])* #[serde(rename = $str)] #[schema(rename = $str)] $variant ),+
		}

		impl $name {
			/// Every variant.
			pub const ALL: &'static [Self] = &[$(Self::$variant),+];

			/// The name the variant is stored and carried under.
			pub const fn as_str(self) -> &'static str {
				match self { $( Self::$variant => $str ),+ }
			}

			pub fn from_name(name: &str) -> Option<Self> {
				match name { $( $str => Some(Self::$variant), )+ _ => None }
			}
		}

		impl std::fmt::Display for $name {
			fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
				f.write_str(self.as_str())
			}
		}

		impl<DB> diesel::deserialize::FromSql<diesel::sql_types::Text, DB> for $name
		where
			DB: diesel::backend::Backend,
			String: diesel::deserialize::FromSql<diesel::sql_types::Text, DB>,
		{
			fn from_sql(bytes: DB::RawValue<'_>) -> diesel::deserialize::Result<Self> {
				let text = <String as diesel::deserialize::FromSql<diesel::sql_types::Text, DB>>::from_sql(bytes)?;
				Self::from_name(&text)
					.ok_or_else(|| format!("unknown {}: {text}", stringify!($name)).into())
			}
		}

		impl diesel::serialize::ToSql<diesel::sql_types::Text, diesel::pg::Pg> for $name {
			fn to_sql<'b>(
				&'b self,
				out: &mut diesel::serialize::Output<'b, '_, diesel::pg::Pg>,
			) -> diesel::serialize::Result {
				<str as diesel::serialize::ToSql<diesel::sql_types::Text, diesel::pg::Pg>>::to_sql(
					self.as_str(),
					&mut out.reborrow(),
				)
			}
		}
	};
}

pub(crate) use text_enum;

diesel::define_sql_function!(
	/// Postgres `lower`, for comparing names and logins ignoring case.
	fn lower(value: diesel::sql_types::Text) -> diesel::sql_types::Text
);
