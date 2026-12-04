import { describe, expect, it } from "vitest";
import { describeFilesystem, readFilesystems } from "./filesystems";

describe("readFilesystems", () => {
	it("reads each filesystem with what it reports", () => {
		const figures = {
			filesystems: [
				{ mountpoint: "/", fsType: "btrfs", encryption: "luks", unlock: "tpm" },
				{ mountpoint: "/boot", fsType: "ext4" },
			],
		};
		expect(readFilesystems(figures)).toEqual([
			{ mountpoint: "/", fsType: "btrfs", encryption: "luks", unlock: "tpm" },
			{ mountpoint: "/boot", fsType: "ext4" },
		]);
	});

	it("leaves out an entry naming no mount point", () => {
		const figures = { filesystems: [{ fsType: "ext4" }, null, "C:\\"] };
		expect(readFilesystems(figures)).toEqual([]);
	});

	it("reads nothing where no filesystems are reported", () => {
		expect(readFilesystems(null)).toEqual([]);
		expect(readFilesystems({})).toEqual([]);
		expect(readFilesystems({ filesystems: "none" })).toEqual([]);
	});
});

describe("describeFilesystem", () => {
	it("names the encryption and how it unlocks", () => {
		expect(
			describeFilesystem({
				mountpoint: "/",
				fsType: "btrfs",
				encryption: "luks",
				unlock: "empty",
			}),
		).toBe("btrfs, LUKS, empty passphrase");
		expect(
			describeFilesystem({
				mountpoint: "C:\\",
				fsType: "NTFS",
				encryption: "bitlocker",
			}),
		).toBe("NTFS, BitLocker");
	});

	it("says when a filesystem is partly or not encrypted", () => {
		expect(
			describeFilesystem({ mountpoint: "/srv", fsType: "ext4", encryption: "partial" }),
		).toBe("ext4, partly LUKS");
		expect(
			describeFilesystem({ mountpoint: "/", fsType: "ext4", encryption: "none" }),
		).toBe("ext4, not encrypted");
	});

	it("says nothing of an encryption or unlock that was not determined", () => {
		expect(describeFilesystem({ mountpoint: "/", fsType: "ext4" })).toBe("ext4");
		expect(
			describeFilesystem({
				mountpoint: "/",
				fsType: "ext4",
				encryption: "luks",
				unlock: "unknown",
			}),
		).toBe("ext4, LUKS");
	});

	it("shows an encryption or unlock it has no word for as sent", () => {
		expect(
			describeFilesystem({ mountpoint: "/", fsType: "zfs", encryption: "native" }),
		).toBe("zfs, native");
		expect(
			describeFilesystem({
				mountpoint: "/",
				fsType: "ext4",
				encryption: "toString",
				unlock: "constructor",
			}),
		).toBe("ext4, toString, constructor");
	});
});
