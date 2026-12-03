export interface ReportedFilesystem {
	mountpoint: string;
	fsType?: string;
	encryption?: string;
	unlock?: string;
}

const ENCRYPTION = new Map([
	["luks", "LUKS"],
	["partial", "partly LUKS"],
	["bitlocker", "BitLocker"],
	["none", "not encrypted"],
]);

const UNLOCK = new Map([
	["tpm", "TPM unlock"],
	["keyfile", "key file unlock"],
	["empty", "empty passphrase"],
]);

function text(value: unknown): string | undefined {
	return typeof value === "string" && value !== "" ? value : undefined;
}

/// The filesystems a machine reports, less any entry naming no mount point.
/// spec: FIG#machine-figures
export function readFilesystems(figures: unknown): ReportedFilesystem[] {
	if (typeof figures !== "object" || figures === null) return [];
	const reported = (figures as Record<string, unknown>).filesystems;
	if (!Array.isArray(reported)) return [];
	return reported.flatMap((entry) => {
		if (typeof entry !== "object" || entry === null) return [];
		const fs = entry as Record<string, unknown>;
		const mountpoint = text(fs.mountpoint);
		if (!mountpoint) return [];
		return [
			{
				mountpoint,
				fsType: text(fs.fsType),
				encryption: text(fs.encryption),
				unlock: text(fs.unlock),
			},
		];
	});
}

/// A filesystem's type, encryption and unlock in words, each only where the
/// machine reported it. An encryption or unlock Canopy has no word for is
/// shown as sent, and an unlock reported as unknown is left unsaid.
export function describeFilesystem(fs: ReportedFilesystem): string {
	const encryption =
		fs.encryption && (ENCRYPTION.get(fs.encryption) ?? fs.encryption);
	const unlock =
		fs.unlock && fs.unlock !== "unknown"
			? (UNLOCK.get(fs.unlock) ?? fs.unlock)
			: undefined;
	return [fs.fsType, encryption, unlock].filter(Boolean).join(", ");
}
