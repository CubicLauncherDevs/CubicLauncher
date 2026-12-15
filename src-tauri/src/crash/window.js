(() => {
	const data = window.__CRASH_DATA__;
	if (!data) return;

	const strings = data.strings || {};
	const byId = (id) => document.getElementById(id);
	const setText = (id, value) => {
		const element = byId(id);
		if (element) element.textContent = value ?? "";
	};
	const invoke = (...args) => {
		const api =
			window.__TAURI__?.core?.invoke ??
			window.__TAURI_INTERNALS__?.invoke;
		return api(...args);
	};

	document.title = strings.title || "CubicLauncher";
	setText("title", strings.title);
	setText("lead", strings.lead);
	setText("reason-label", strings.reasonLabel);
	setText("reason", data.reason);
	setText("component-label", strings.componentLabel);
	setText("component", data.component);
	setText("version-label", strings.versionLabel);
	setText("version", data.version);
	setText("time-label", strings.timeLabel);
	setText("time", data.time);
	setText("exit-label", strings.exitCodeLabel);
	setText("exit-code", data.exitCode);
	setText("incident-label", strings.incidentLabel);
	setText("incident", data.incident);
	setText("technical-summary", strings.technicalSummary);
	setText("technical", data.technical);
	setText("report-label", strings.reportLocation);
	setText("report-path", data.reportPath || strings.reportUnavailable);
	setText("restart-label", strings.restart);
	setText("copy-label", strings.copy);
	setText("open-report-label", strings.openReport);
	setText("open-folder-label", strings.openFolder);
	setText("report-issue-label", strings.reportIssue);
	setText("close-label", strings.close);

	if (data.loopWarning) {
		setText("loop-warning-text", data.loopWarning);
		byId("loop-warning").hidden = false;
	}
	if (!data.reportAvailable) {
		const card = byId("report-card");
		if (card) card.classList.add("unavailable");
		const button = byId("open-report");
		if (button) button.hidden = true;
	}

	const run = async (command) => {
		try {
			await invoke(command);
		} catch (error) {
			setText("status", String(error));
		}
	};

	byId("restart").addEventListener("click", () => run("crash_restart"));
	byId("open-report").addEventListener("click", () =>
		run("crash_open_report"),
	);
	byId("open-folder").addEventListener("click", () =>
		run("crash_open_folder"),
	);
	byId("report-issue").addEventListener("click", () =>
		run("crash_open_github"),
	);
	byId("close").addEventListener("click", () => run("crash_close"));

	byId("copy").addEventListener("click", async () => {
		try {
			await navigator.clipboard.writeText(data.copyText);
			setText("status", strings.copyDone);
		} catch {
			const area = document.createElement("textarea");
			area.value = data.copyText;
			area.setAttribute("readonly", "");
			area.style.position = "fixed";
			area.style.opacity = "0";
			document.body.appendChild(area);
			area.select();
			const copied = document.execCommand("copy");
			area.remove();
			setText("status", copied ? strings.copyDone : strings.copyFailed);
		}
	});
})();
