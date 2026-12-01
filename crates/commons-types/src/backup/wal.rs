//! WAL segment names, as postgres and barman write them.
//!
//! A segment is named by 24 hex digits: its timeline, then the high and low
//! halves of its position in the WAL stream (`TTTTTTTTLLLLLLLLSSSSSSSS`). Within
//! a timeline segments are numbered consecutively, and that number is what
//! orders them and finds the gaps between them.

use std::{fmt, str::FromStr};

/// One WAL segment's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Segment {
	/// The timeline the segment was written on.
	pub timeline: u32,
	/// The log file number (high half of the position).
	pub log: u32,
	/// The segment number within the log file (low half of the position).
	pub seg: u32,
}

/// A name that is not a WAL segment's.
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
#[error("not a WAL segment name: {0}")]
pub struct SegmentParseError(pub String);

impl Segment {
	/// The segment's position on its timeline, counted in segments.
	///
	/// A log file spans 4GiB of WAL, so it holds `per_log` segments of the
	/// cluster's segment size (see [`segments_per_log`]), and that count is what
	/// makes the last segment of one log and the first of the next consecutive.
	pub fn position(&self, per_log: u64) -> u64 {
		u64::from(self.log) * per_log + u64::from(self.seg)
	}

	/// Whether `next` directly follows this segment on the same timeline.
	pub fn is_followed_by(&self, next: &Segment, per_log: u64) -> bool {
		self.timeline == next.timeline && self.position(per_log) + 1 == next.position(per_log)
	}
}

/// Postgres's default WAL segment size, 16MiB.
pub const DEFAULT_SEGMENT_SIZE: u64 = 16 * 1024 * 1024;

/// Segments per log file at postgres's default segment size.
pub const DEFAULT_SEGMENTS_PER_LOG: u64 = 256;

/// How many segments of `segment_size` bytes a log file holds. A size postgres
/// cannot have (zero, or above a log file) is read as the default.
pub fn segments_per_log(segment_size: u64) -> u64 {
	if segment_size == 0 || segment_size > 0x1_0000_0000 {
		DEFAULT_SEGMENTS_PER_LOG
	} else {
		0x1_0000_0000 / segment_size
	}
}

impl FromStr for Segment {
	type Err = SegmentParseError;

	fn from_str(s: &str) -> Result<Self, Self::Err> {
		let bad = || SegmentParseError(s.to_string());
		if s.len() != 24 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
			return Err(bad());
		}
		let part =
			|range: std::ops::Range<usize>| u32::from_str_radix(&s[range], 16).map_err(|_| bad());
		Ok(Self {
			timeline: part(0..8)?,
			log: part(8..16)?,
			seg: part(16..24)?,
		})
	}
}

impl fmt::Display for Segment {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "{:08X}{:08X}{:08X}", self.timeline, self.log, self.seg)
	}
}

/// What an object under an archive's `wals/` directory is, read from its file
/// name: a segment (possibly compressed, with a suffix after the 24 digits),
/// a timeline history file, or something else barman keeps there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WalObject {
	Segment(Segment),
	History(u32),
	Other,
}

impl WalObject {
	/// Read an object's kind from its file name (the last path component).
	pub fn classify(file_name: &str) -> Self {
		if file_name.len() >= 24
			&& let Ok(segment) = file_name[..24].parse::<Segment>()
		{
			let rest = &file_name[24..];
			// A `.partial` segment is one a cluster had not completed when it was
			// promoted; a `.backup` label marks a base backup. Neither is a segment
			// recovery replays.
			if rest.is_empty()
				|| (rest.starts_with('.') && !rest.contains("partial") && !rest.contains("backup"))
			{
				return Self::Segment(segment);
			}
			return Self::Other;
		}
		if let Some(tli) = file_name.split('.').next()
			&& file_name.len() >= 16
			&& file_name[8..].starts_with(".history")
			&& tli.len() == 8
			&& let Ok(tli) = u32::from_str_radix(tli, 16)
		{
			return Self::History(tli);
		}
		Self::Other
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_and_prints_a_segment_name() {
		let s: Segment = "000000020000000A000000FF".parse().unwrap();
		assert_eq!(
			s,
			Segment {
				timeline: 2,
				log: 0xA,
				seg: 0xFF
			}
		);
		assert_eq!(s.to_string(), "000000020000000A000000FF");
	}

	#[test]
	fn refuses_what_is_not_a_segment_name() {
		assert!("00000001000000000000001".parse::<Segment>().is_err());
		assert!("00000001000000000000001G".parse::<Segment>().is_err());
	}

	#[test]
	fn consecutive_across_a_log_boundary() {
		let a: Segment = "0000000100000000000000FF".parse().unwrap();
		let b: Segment = "000000010000000100000000".parse().unwrap();
		assert!(a.is_followed_by(&b, DEFAULT_SEGMENTS_PER_LOG));
		assert!(!b.is_followed_by(&a, DEFAULT_SEGMENTS_PER_LOG));
	}

	#[test]
	fn a_new_timeline_does_not_follow() {
		let a: Segment = "000000010000000000000003".parse().unwrap();
		let b: Segment = "000000020000000000000004".parse().unwrap();
		assert!(!a.is_followed_by(&b, DEFAULT_SEGMENTS_PER_LOG));
	}

	#[test]
	fn classifies_barman_objects() {
		assert_eq!(
			WalObject::classify("000000010000000000000003"),
			WalObject::Segment("000000010000000000000003".parse().unwrap())
		);
		assert_eq!(
			WalObject::classify("000000010000000000000003.gz"),
			WalObject::Segment("000000010000000000000003".parse().unwrap())
		);
		assert_eq!(
			WalObject::classify("00000002.history"),
			WalObject::History(2)
		);
		assert_eq!(
			WalObject::classify("000000010000000000000003.partial"),
			WalObject::Other
		);
		assert_eq!(
			WalObject::classify("000000010000000000000003.00000028.backup"),
			WalObject::Other
		);
		assert_eq!(WalObject::classify("xlog.db"), WalObject::Other);
	}
}
