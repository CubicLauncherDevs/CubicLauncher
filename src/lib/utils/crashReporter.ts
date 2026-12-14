import { invoke } from "@tauri-apps/api/core";

const MAX_REPORTS_PER_SESSION = 20;

let installed = false;
let reported = 0;

function describe(value: unknown): string {
	if (typeof value === "string") return value;
	if (value instanceof Error) return value.message;
	try {
		return JSON.stringify(value);
	} catch {
		return String(value);
	}
}

function send(kind: string, message: string, stack?: string) {
	if (reported >= MAX_REPORTS_PER_SESSION) return;
	reported += 1;
	void invoke("report_frontend_error", {
		error: {
			kind,
			message,
			stack,
			// Only errors before the app finished booting are treated as start-up
			// failures; later errors are recoverable and stay in the journal.
			fatal: !window.__cubicBooted,
		},
	}).catch(() => {});
}

export function installCrashReporter() {
	if (installed) return;
	installed = true;

	window.addEventListener("error", (event) => {
		const error = event.error;
		send(
			"error",
			event.message || describe(error),
			error instanceof Error ? error.stack : undefined,
		);
	});
	window.addEventListener("unhandledrejection", (event) => {
		const reason = event.reason;
		send(
			"unhandledrejection",
			describe(reason),
			reason instanceof Error ? reason.stack : undefined,
		);
	});
}
