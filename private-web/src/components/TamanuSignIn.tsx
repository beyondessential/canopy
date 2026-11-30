import LoginIcon from "@mui/icons-material/Login";
import { Button, Typography } from "@mui/material";
import { useState } from "react";

import { ApiError, callApi } from "../api";
import type { SignInOffer } from "../types";
import ActionButton from "./ActionButton";

/// Set to `1` in a browser's local storage to offer sign-in where everything
/// else holds but no source declares the Tamanu accepts sign-in tokens, for
/// testing a Tamanu and agent before their reporter says so.
/// spec: TSI#where-it-is-offered
export const DEV_MODE_KEY = "canopy:dev:tamanu-sign-in";

function devMode(): boolean {
	try {
		return localStorage.getItem(DEV_MODE_KEY) === "1";
	} catch {
		return false;
	}
}

/// Whether sign-in is shown for `offer`: where a source declares the Tamanu
/// accepts tokens, or anywhere a token can be issued in a browser set for
/// testing.
export function shownOffer(offer: SignInOffer | null | undefined): offer is SignInOffer {
	return !!offer && (offer.declared || devMode());
}

function why(err: unknown): string {
	if (err instanceof ApiError) {
		if (err.status === 429) return "Too many sign-ins, try again shortly";
		const problem = err.detail as { title?: unknown } | null;
		if (problem && typeof problem.title === "string") {
			return problem.title;
		}
	}
	return "Sign-in failed";
}

/// Issues a token at the moment of choosing and opens the Tamanu's sign-in
/// address in a new tab, or says why not.
/// spec: TSI#signing-in
function useSignIn(applicationId: string, offer: SignInOffer) {
	const [pending, setPending] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const signIn = async () => {
		setError(null);
		// Opened within the click: a tab opened once the token has arrived is
		// blocked as a popup. Without one there is nowhere to sign in, so no
		// token is issued.
		const tab = window.open("", "_blank");
		if (!tab) {
			setError("Allow pop-ups to sign in");
			return;
		}
		tab.opener = null;
		setPending(true);
		try {
			const { url } = await callApi("tamanu_sign_in", "issue", {
				application_id: applicationId,
				address: offer.address,
			});
			// Closed while the token was issued: the person has moved on.
			if (!tab.closed) tab.location.href = url;
		} catch (err) {
			tab.close();
			setError(why(err));
		} finally {
			setPending(false);
		}
	};
	return { signIn, pending, error };
}

function Refusal({ error }: { error: string | null }) {
	if (!error) return null;
	return (
		<Typography component="span" variant="caption" color="error" role="alert" sx={{ ml: 1 }}>
			{error}
		</Typography>
	);
}

/// Sign-in beside an address in a list.
export function SignInButton({
	applicationId,
	offer,
}: {
	applicationId: string;
	offer: SignInOffer | null | undefined;
}) {
	if (!shownOffer(offer)) return null;
	return <SignInButtonShown applicationId={applicationId} offer={offer} />;
}

function SignInButtonShown({ applicationId, offer }: { applicationId: string; offer: SignInOffer }) {
	const { signIn, pending, error } = useSignIn(applicationId, offer);
	return (
		<>
			<Button
				variant="outlined"
				size="small"
				color="success"
				onClick={signIn}
				disabled={pending}
				sx={{ ml: 1, minWidth: 0, py: 0 }}
			>
				Sign in
			</Button>
			<Refusal error={error} />
		</>
	);
}

/// Sign-in in an application page's row of actions, beside its link.
export function SignInAction({
	applicationId,
	offer,
}: {
	applicationId: string;
	offer: SignInOffer | null | undefined;
}) {
	if (!shownOffer(offer)) return null;
	return <SignInActionShown applicationId={applicationId} offer={offer} />;
}

function SignInActionShown({ applicationId, offer }: { applicationId: string; offer: SignInOffer }) {
	const { signIn, pending, error } = useSignIn(applicationId, offer);
	return (
		<>
			<ActionButton
				icon={<LoginIcon />}
				label="Sign in"
				color="success"
				onClick={signIn}
				disabled={pending}
			/>
			<Refusal error={error} />
		</>
	);
}
