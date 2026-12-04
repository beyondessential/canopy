import {
	Alert,
	Button,
	Chip,
	LinearProgress,
	Link as MuiLink,
	List,
	ListItem,
	Paper,
	Snackbar,
	Stack,
	TextField,
	Typography,
} from "@mui/material";
import { useState } from "react";
import { useApi, useApiAction } from "../api";
import { CopyButton } from "../components/CopyButton";
import { GradedAction } from "../components/GradedAction";
import TimeAgo from "../components/TimeAgo";
import { usePageTitle } from "../hooks/usePageTitle";

/// Decode the base64 age ciphertext and download it as a `.age` file the
/// operator decrypts offline with `bestool crypto decrypt` (which reads a file
/// path, not stdin).
function downloadChallenge(ciphertextBase64: string) {
	const bytes = Uint8Array.from(atob(ciphertextBase64), (c) => c.charCodeAt(0));
	const url = URL.createObjectURL(
		new Blob([bytes], { type: "application/octet-stream" }),
	);
	const a = document.createElement("a");
	a.href = url;
	// `.txt.age` so it decrypts to `recovery-challenge.txt` — openable as text
	// (e.g. double-click on Windows) without renaming.
	a.download = "recovery-challenge.txt.age";
	a.click();
	URL.revokeObjectURL(url);
}

/// A post-quantum recipient's public key runs to about two thousand
/// characters, so it is shown by its ends, which is how keys are compared by
/// eye, with the whole key on hover and a button to copy it.
function RecipientKey({
	recipient,
	postQuantum,
}: {
	recipient: string;
	postQuantum: boolean;
}) {
	if (!postQuantum) {
		return (
			<Typography
				variant="body2"
				sx={{ fontFamily: "monospace", wordBreak: "break-all" }}
			>
				{recipient}
			</Typography>
		);
	}
	return (
		<Stack direction="row" spacing={0.5} sx={{ alignItems: "center" }}>
			<Typography
				variant="body2"
				sx={{ fontFamily: "monospace" }}
				title={recipient}
			>
				{`${recipient.slice(0, 20)}…${recipient.slice(-20)}`}
			</Typography>
			<CopyButton value={recipient} label="Copy recipient" />
		</Stack>
	);
}

/// Server-wide recovery vault status + verification ceremony.
///
/// Canopy backs up its recovery-critical state (every repo passphrase + repo
/// coordinates) age-encrypted to recipient public keys it never holds the
/// private half of. This page runs the ceremony that proves a private key is
/// genuinely held and a blob decrypts — due yearly, or whenever the recipient
/// set changes.
export default function RecoveryVault() {
	usePageTitle("Recovery vault");
	const status = useApi("backups", "recovery_status");
	const challenge = useApiAction("backups", "recovery_challenge");
	const verify = useApiAction("backups", "recovery_verify");

	const [ciphertext, setCiphertext] = useState<string | null>(null);
	const [answer, setAnswer] = useState("");
	const [toast, setToast] = useState<string | null>(null);

	const startChallenge = async () => {
		setAnswer("");
		const res = await challenge.call();
		setCiphertext(res.ciphertext_base64);
	};

	const submitAnswer = async () => {
		await verify.call({ answer });
		setCiphertext(null);
		setAnswer("");
		setToast("Verification recorded");
		status.reload();
	};

	if (status.status === "loading" || status.status === "idle") {
		return <LinearProgress />;
	}
	if (status.status === "error") {
		return <Alert severity="error">{status.error.message}</Alert>;
	}
	const s = status.data;

	return (
		<Stack spacing={3}>
			<Typography variant="h5" component="h1">
				Recovery vault
			</Typography>

			{s.problem ? (
				<Alert severity="error">
					<code>CANOPY_RECOVERY_VAULT_KEYS</code> could not be read: {s.problem}.
				</Alert>
			) : (
				!s.configured && (
					<Alert severity="warning">
						<code>CANOPY_RECOVERY_VAULT_KEYS</code> is not set on this Canopy
						instance. It's required on both the backups pod and private-server.
					</Alert>
				)
			)}

			<Paper variant="outlined" sx={{ p: 2 }}>
				<Stack spacing={2}>
					<Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
						<Typography variant="subtitle1">Verification status</Typography>
						<Chip
							size="small"
							color={s.due ? "warning" : "success"}
							label={s.due ? "Verification due" : "Verified"}
						/>
					</Stack>
					<Typography variant="body2" color="text.secondary">
						{s.reason}.
					</Typography>
					<Typography variant="body2">
						Last verified:{" "}
						{s.last_verified_at
							? new Date(s.last_verified_at).toLocaleString()
							: "never"}
					</Typography>
					<Typography variant="body2">
						Last vault write:{" "}
						{s.last_write_at ? (
							<>
								<TimeAgo timestamp={s.last_write_at} />
								{s.last_write_bytes != null &&
									` (${s.last_write_bytes.toLocaleString()} bytes)`}
							</>
						) : (
							"never"
						)}
					</Typography>

					<Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
						<Typography variant="subtitle2">Recipients</Typography>
						{s.recipients.length > 0 && (
							<Chip
								size="small"
								variant="outlined"
								color={s.post_quantum ? "success" : "default"}
								label={s.post_quantum ? "Post-quantum" : "Classic"}
							/>
						)}
					</Stack>
					{s.recipients.length === 0 ? (
						<Typography variant="body2" color="text.secondary">
							{s.problem ? "Could not be read." : "None configured."}
						</Typography>
					) : (
						<List dense disablePadding>
							{s.recipients.map((r) => (
								<ListItem key={r} disableGutters>
									<RecipientKey recipient={r} postQuantum={s.post_quantum} />
								</ListItem>
							))}
						</List>
					)}
				</Stack>
			</Paper>

			<Paper variant="outlined" sx={{ p: 2 }}>
				<Stack spacing={2}>
					<Typography variant="subtitle1">
						Run the verification ceremony
					</Typography>
					<Typography variant="body2" color="text.secondary">
						Issue a challenge, download the file, decrypt it offline with one of
						the held private keys, and paste the result back — confirming a key
						is genuinely held and the vault decrypts.
					</Typography>

					<Stack direction="row" spacing={1}>
						<GradedAction
							calls="backups/recovery_challenge"
							action="Issue recovery vault verification challenge"
						>
							<Button
								variant="contained"
								onClick={startChallenge}
								disabled={!s.configured || challenge.pending}
							>
								{challenge.pending ? "Issuing…" : "Issue challenge"}
							</Button>
						</GradedAction>
					</Stack>
					{challenge.error && (
						<Alert severity="error">{challenge.error.message}</Alert>
					)}

					{ciphertext && (
						<>
							<Button
								variant="outlined"
								onClick={() => downloadChallenge(ciphertext)}
								sx={{ alignSelf: "flex-start" }}
							>
								Download challenge (recovery-challenge.txt.age)
							</Button>
							<Typography variant="body2" color="text.secondary">
								Decrypt it with a held private key:{" "}
								<code>
									bestool crypto decrypt recovery-challenge.txt.age --key-path
									&lt;identity&gt;
								</code>{" "}
								— that writes <code>recovery-challenge.txt</code> next to it;
								paste its contents below.
							</Typography>
							<TextField
								label="Decrypted answer"
								value={answer}
								onChange={(e) => setAnswer(e.target.value)}
								disabled={verify.pending}
							/>
							{verify.error && (
								<Alert severity="error">{verify.error.message}</Alert>
							)}
							<GradedAction
								calls="backups/recovery_verify"
								action="Submit recovery vault verification answer"
							>
								<Button
									variant="contained"
									onClick={submitAnswer}
									disabled={verify.pending || answer.trim() === ""}
									sx={{ alignSelf: "flex-start" }}
								>
									{verify.pending ? "Verifying…" : "Submit answer"}
								</Button>
							</GradedAction>
						</>
					)}
				</Stack>
			</Paper>

			<Typography variant="caption" color="text.secondary">
				The vault is written by the backups pod to object-locked S3. Recovery
				decrypts the latest object with a held private key; see the ops runbook.{" "}
				<MuiLink
					href="https://github.com/beyondessential/bestool"
					target="_blank"
					rel="noreferrer"
				>
					bestool crypto
				</MuiLink>
				.
			</Typography>

			<Snackbar
				open={!!toast}
				autoHideDuration={2500}
				onClose={() => setToast(null)}
				message={toast ?? ""}
			/>
		</Stack>
	);
}
