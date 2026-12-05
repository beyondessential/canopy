import CheckIcon from "@mui/icons-material/Check";
import ContentCopyIcon from "@mui/icons-material/ContentCopy";
import { IconButton, Tooltip } from "@mui/material";
import { useEffect, useRef, useState } from "react";

/// A small icon button copying `value` to the clipboard, showing a tick for a
/// moment once copied. `label` names what is copied ("Copy snapshot ID").
export function CopyButton({ value, label }: { value: string; label: string }) {
	const [copied, setCopied] = useState(false);
	const timer = useRef<number | undefined>(undefined);
	useEffect(() => () => window.clearTimeout(timer.current), []);
	const onCopy = async () => {
		try {
			await navigator.clipboard.writeText(value);
			setCopied(true);
			window.clearTimeout(timer.current);
			timer.current = window.setTimeout(() => setCopied(false), 2000);
		} catch {
			/* clipboard may be unavailable; ignore */
		}
	};
	return (
		<Tooltip title={copied ? "Copied" : label}>
			<IconButton size="small" aria-label={label} onClick={onCopy}>
				{copied ? (
					<CheckIcon fontSize="inherit" />
				) : (
					<ContentCopyIcon fontSize="inherit" />
				)}
			</IconButton>
		</Tooltip>
	);
}
