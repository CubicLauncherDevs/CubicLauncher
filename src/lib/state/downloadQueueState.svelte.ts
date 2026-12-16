import { SvelteMap, SvelteSet } from "svelte/reactivity";
import { getDownloadQueue } from "#lib/api/cubicApi.js";
import { onAppEvent } from "#lib/api/launcherService.js";
import { t } from "#lib/i18n/index.js";
import { launcherStore } from "#lib/state/state.svelte.js";

type SegKey =
	| "Library"
	| "Asset"
	| "Native"
	| "Client"
	| "Verifying"
	| "Generic"
	| "Processing"
	| "Jre";

const SEGS: SegKey[] = [
	"Library",
	"Asset",
	"Native",
	"Client",
	"Verifying",
	"Generic",
	"Processing",
	"Jre",
];

interface SegProg {
	current: number;
	total: number;
}

export interface DownloadQueueItem {
	version: string;
	activeType: SegKey | null;
	segs: Record<SegKey, SegProg>;
	done: boolean;
	error: string | null;
}

function emptySegs(): Record<SegKey, SegProg> {
	return {
		Library: { current: 0, total: 0 },
		Asset: { current: 0, total: 0 },
		Native: { current: 0, total: 0 },
		Client: { current: 0, total: 0 },
		Verifying: { current: 0, total: 0 },
		Generic: { current: 0, total: 0 },
		Processing: { current: 0, total: 0 },
		Jre: { current: 0, total: 0 },
	};
}

function normalizeStage(stage: string): SegKey {
	const map: Record<string, SegKey> = {
		library: "Library",
		asset: "Asset",
		native: "Native",
		client: "Client",
		verifying: "Verifying",
		generic: "Generic",
		processing: "Processing",
		jre: "Jre",
		extracting: "Jre",
		resolving: "Generic",
		mc: "Generic",
	};
	return map[stage.toLowerCase()] ?? "Generic";
}

interface ProgressEvent {
	version: string;
	stage: string;
	item_current: number;
	item_total: number;
	bytes_current: number;
	bytes_total: number;
}

const downloads = new SvelteMap<string, DownloadQueueItem>();
const removalTimers = new SvelteSet<ReturnType<typeof setTimeout>>();
const pendingProgress = new SvelteMap<string, ProgressEvent>();
let progressCancel: (() => void) | null = null;

let initialized = false;
let destroyed = false;
let unsubs: (() => void)[] = [];

export { downloads };

export function getActiveDownloadCount(): number {
	return [...downloads.values()].filter((d) => !d.done && !d.error).length;
}

export function getDoneDownloadCount(): number {
	return [...downloads.values()].filter((d) => d.done && !d.error).length;
}

export function hasDownloads(): boolean {
	return downloads.size > 0;
}

export function isVersionDownloading(versionId: string): boolean {
	const item = downloads.get(versionId);
	return !!item && !item.done && !item.error;
}

export function getDownloadQueueItems(): DownloadQueueItem[] {
	return [...downloads.values()];
}

export function downloadDisplayName(version: string): string {
	if (version.startsWith("modpack-")) {
		return (
			launcherStore.loadedInstances.find(
				(instance) => `modpack-${instance.uuid}` === version,
			)?.name ?? t("sidebar.downloadingMods")
		);
	}
	return version === "mods" ? t("sidebar.downloadingMods") : version;
}

function removeDownload(version: string, delay: number): void {
	const t = setTimeout(() => {
		removalTimers.delete(t);
		downloads.delete(version);
	}, delay);
	removalTimers.add(t);
}

function applyProgress(data: ProgressEvent): void {
	const existing = downloads.get(data.version) ?? {
		version: data.version,
		activeType: null,
		segs: emptySegs(),
		done: false,
		error: null,
	};
	const key = normalizeStage(data.stage);
	const useBytes = data.bytes_total > 0;
	const current = useBytes ? data.bytes_current : data.item_current;
	const total = useBytes ? data.bytes_total : data.item_total;
	downloads.set(data.version, {
		...existing,
		segs: { ...existing.segs, [key]: { current, total } },
		activeType: key,
		done: false,
		error: null,
	});
}

function flushProgressFor(version: string): void {
	const data = pendingProgress.get(version);
	if (!data) return;
	pendingProgress.delete(version);
	applyProgress(data);
	if (pendingProgress.size === 0) {
		progressCancel?.();
		progressCancel = null;
	}
}

function flushAllProgress(): void {
	const pending = [...pendingProgress.values()];
	pendingProgress.clear();
	for (const data of pending) applyProgress(data);
}

function scheduleProgressFlush(): void {
	if (progressCancel) return;
	if (typeof requestAnimationFrame === "function") {
		const frame = requestAnimationFrame(() => {
			progressCancel = null;
			flushAllProgress();
		});
		progressCancel = () => cancelAnimationFrame(frame);
	} else {
		const timer = setTimeout(() => {
			progressCancel = null;
			flushAllProgress();
		}, 16);
		progressCancel = () => clearTimeout(timer);
	}
}

function cancelPendingProgress(): void {
	progressCancel?.();
	progressCancel = null;
	pendingProgress.clear();
}

export function initDownloadQueueState(): void {
	if (initialized) return;
	initialized = true;
	destroyed = false;

	getDownloadQueue()
		.then((queue) => {
			if (destroyed) return;
			for (const item of queue) {
				if (downloads.has(item.version)) continue;
				const failed =
					typeof item.status === "object" ? item.status.error : null;
				downloads.set(item.version, {
					version: item.version,
					activeType: null,
					segs: emptySegs(),
					done: item.status === "done" || failed !== null,
					error: failed,
				});
			}
		})
		.catch((error) => {
			console.warn("Could not load download queue:", error);
		});

	unsubs.push(
		onAppEvent("DEnqueue", (payload) => {
			const { version } = payload.data as { version: string };
			if (!downloads.has(version)) {
				downloads.set(version, {
					version,
					activeType: null,
					segs: emptySegs(),
					done: false,
					error: null,
				});
			}
		}),
	);

	unsubs.push(
		onAppEvent("DProgress", (payload) => {
			const data = payload.data as ProgressEvent;
			pendingProgress.set(data.version, data);
			scheduleProgressFlush();
		}),
	);

	unsubs.push(
		onAppEvent("DStage", (payload) => {
			const { version, stage } = payload.data as {
				version: string;
				stage: string;
			};
			flushProgressFor(version);
			const existing = downloads.get(version);
			if (existing) {
				downloads.set(version, {
					...existing,
					activeType: normalizeStage(stage),
				});
			}
		}),
	);

	unsubs.push(
		onAppEvent("DFinish", (payload) => {
			const { version } = payload.data as { version: string };
			flushProgressFor(version);
			const item = downloads.get(version);
			if (item) {
				downloads.set(version, {
					...item,
					done: true,
					activeType: null,
				});
			}
			removeDownload(version, 4000);
		}),
	);

	unsubs.push(
		onAppEvent("DError", (payload) => {
			const { version, message } = payload.data as {
				version: string;
				message?: string;
			};
			flushProgressFor(version);
			const item = downloads.get(version);
			if (item) {
				downloads.set(version, {
					...item,
					done: true,
					activeType: null,
					error: message ?? null,
				});
			} else {
				downloads.set(version, {
					version,
					activeType: null,
					segs: emptySegs(),
					done: true,
					error: message ?? null,
				});
			}
			removeDownload(version, 8000);
		}),
	);
}

export function destroyDownloadQueueState(): void {
	destroyed = true;
	cancelPendingProgress();
	for (const unsub of unsubs) unsub();
	unsubs = [];
	for (const t of removalTimers) clearTimeout(t);
	removalTimers.clear();
	downloads.clear();
	initialized = false;
}

export function getOverallPct(item: DownloadQueueItem): number {
	if (item.done) return 100;
	const active = item.activeType;
	if (active) {
		const s = item.segs[active];
		if (s.total > 0) {
			return Math.round((s.current / s.total) * 100);
		}
	}
	const totalAll = SEGS.reduce((a, k) => a + item.segs[k].total, 0);
	const curAll = SEGS.reduce((a, k) => a + item.segs[k].current, 0);
	return totalAll > 0 ? Math.round((curAll / totalAll) * 100) : 0;
}

export function getStatusLabel(activeType: SegKey | null): string {
	switch (activeType) {
		case "Library":
			return t("downloadProgress.statusLibs");
		case "Asset":
			return t("downloadProgress.statusAssets");
		case "Native":
			return t("downloadProgress.statusNatives");
		case "Client":
			return t("downloadProgress.statusClient");
		case "Verifying":
			return t("downloadProgress.statusVerifying");
		case "Generic":
			return t("downloadProgress.statusGeneric");
		case "Processing":
			return t("downloadProgress.statusProcessing");
		case "Jre":
			return t("downloadProgress.statusJre");
		default:
			return t("downloadProgress.statusGeneric");
	}
}
