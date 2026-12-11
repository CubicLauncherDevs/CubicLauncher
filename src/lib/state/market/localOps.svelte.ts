import { SvelteSet } from "svelte/reactivity";
import {
	addInstanceFile,
	deleteInstanceFile,
	getInstanceMods,
	toggleInstanceMod,
} from "#lib/api/cubicApi.js";
import {
	type ModVersionRef,
	replaceInstanceMod,
} from "#lib/api/modVersionsApi.js";
import { t } from "#lib/i18n/index.js";
import { showWarning } from "#lib/state/state.svelte.js";
import type { createMarketPagination } from "#lib/state/market/pagination.svelte.js";
import type {
	LocalAction,
	LocalOperationReport,
	MarketFilters,
	ModUpdateReport,
} from "#lib/state/market/types.js";
import {
	localModToMarket,
	type MarketProject,
	type MarketVersion,
} from "#lib/types/market.js";
import type { InstanceDto } from "#lib/types/types.js";
import {
	canUpdateOwnMod,
	latestModUpdate,
} from "#lib/utils/localModUpdates.js";
import {
	isPackProtected,
	targetsProtectedMod,
} from "#lib/utils/modpackMods.js";

type MarketPagination = ReturnType<typeof createMarketPagination>;

interface LocalOpsDeps {
	instance: InstanceDto;
	isModContent: boolean;
	subDir: string;
	getFilters: () => MarketFilters;
	pagination: MarketPagination;
	local: {
		scanLocalItems(silent?: boolean): Promise<void>;
		getRawLocalItems(): MarketProject[];
	};
	detail: {
		get selectedId(): string | null;
		get selectedProject(): MarketProject | null;
		selectProject(id: string | null): void;
		loadDetail(project: MarketProject): Promise<void>;
	};
	projectVersions(
		project: MarketProject,
		loader: string,
		gameVersion: string,
		signal: AbortSignal,
	): Promise<MarketVersion[]>;
	quickInstallBusy: () => boolean;
	isInstanceBusy: () => boolean;
	isDisposed: () => boolean;
}

export function createMarketLocalOps({
	instance,
	isModContent,
	subDir,
	getFilters,
	pagination,
	local,
	detail,
	projectVersions,
	quickInstallBusy,
	isInstanceBusy,
	isDisposed,
}: LocalOpsDeps) {
	const checkedFiles = new SvelteSet<string>();
	let localOperationBusy = $state(false);
	let localOperationReport = $state<LocalOperationReport | null>(null);
	let modUpdateBusy = $state(false);
	let modUpdateReport = $state<ModUpdateReport | null>(null);
	let modUpdateController: AbortController | undefined;
	let cancelUpdates = false;
	let pendingLocalRename: { from: string; to: string } | null = null;

	function toggleDisabledSuffix(filename: string, enabled: boolean): string {
		if (enabled) {
			return filename.replace(/\.disabled$/i, "");
		}
		return /\.disabled$/i.test(filename)
			? filename
			: `${filename}.disabled`;
	}

	async function updateOwnMods(filenames?: string[]) {
		if (
			isDisposed() ||
			!isModContent ||
			localOperationBusy ||
			quickInstallBusy()
		) {
			return;
		}
		if (isInstanceBusy()) {
			showWarning(t("errors.title"), t("errors.INST_BUSY"));
			return;
		}
		localOperationBusy = true;
		modUpdateBusy = true;
		cancelUpdates = false;
		localOperationReport = null;
		modUpdateReport = {
			total: 0,
			completed: 0,
			updated: 0,
			current: 0,
			skipped: 0,
			cancelled: false,
			currentFile: null,
			phase: "checking",
			failures: [],
		};
		const controller = new AbortController();
		modUpdateController = controller;
		const id = instance.uuid;
		const instanceVersion = instance.version;
		const filters = getFilters();
		const loader = filters.loader;
		const gameVersion = filters.gameVersion;
		const available = () => {
			if (isInstanceBusy()) throw new Error(t("errors.INST_BUSY"));
			if (instance.version !== instanceVersion || instance.uuid !== id) {
				throw new Error(t("market.quickInstall.instanceChanged"));
			}
		};
		try {
			const mods = await getInstanceMods(id, false);
			if (isDisposed()) return;
			const requested = filenames
				? mods.filter((mod) => filenames.includes(mod.filename))
				: mods;
			const targets = requested.filter(canUpdateOwnMod);
			modUpdateReport.total = targets.length;
			modUpdateReport.skipped = requested.length - targets.length;
			for (const target of targets) {
				if (isDisposed() || cancelUpdates) break;
				modUpdateReport.currentFile = target.filename;
				modUpdateReport.phase = "checking";
				try {
					available();
					// Earlier replacements can update dependencies and rename files.
					// Always find the current file by provider/project, not stale filename.
					const fresh = await getInstanceMods(id, false);
					if (isDisposed() || cancelUpdates) break;
					const matches = fresh.filter(
						(mod) =>
							mod.source === target.source &&
							mod.project_id === target.project_id,
					);
					const mod = matches[0];
					if (!canUpdateOwnMod(mod)) {
						modUpdateReport.skipped++;
						modUpdateReport.completed++;
						continue;
					}
					modUpdateReport.currentFile = mod.filename;
					const versions = await projectVersions(
						localModToMarket(mod),
						loader,
						gameVersion,
						controller.signal,
					);
					if (isDisposed() || cancelUpdates) break;
					available();
					const candidate = latestModUpdate(
						versions,
						loader,
						gameVersion,
					);
					if (!candidate.version) {
						if (candidate.status === "current") {
							modUpdateReport.current++;
						} else modUpdateReport.skipped++;
						modUpdateReport.completed++;
						continue;
					}
					const version: ModVersionRef = {
						source: mod.source,
						project_id: mod.project_id,
						version_id: candidate.version.id,
					};
					available();
					modUpdateReport.phase = "updating";
					const filename = await replaceInstanceMod(id, {
						filename: mod.filename,
						expected_sha1: mod.sha1,
						target: version,
					});
					if (isDisposed()) return;
					modUpdateReport.updated++;
					checkedFiles.delete(mod.filename);
					if (
						getFilters().source === "local" &&
						detail.selectedId === `local-${mod.filename}`
					) {
						pendingLocalRename = {
							from: detail.selectedId,
							to: `local-${filename}`,
						};
					}
					await local.scanLocalItems(true);
					if (isDisposed()) return;
				} catch (cause) {
					if (isDisposed()) return;
					if (
						cancelUpdates &&
						controller.signal.aborted &&
						modUpdateReport.phase !== "updating"
					) {
						break;
					}
					modUpdateReport.failures.push({
						filename:
							modUpdateReport.currentFile ?? target.filename,
						error:
							cause instanceof Error
								? cause.message
								: String(cause),
					});
				}
				modUpdateReport.completed++;
			}
			if (!isDisposed() && cancelUpdates) {
				modUpdateReport.cancelled = true;
				modUpdateReport.skipped +=
					modUpdateReport.total - modUpdateReport.completed;
			}
		} catch (cause) {
			if (!isDisposed()) {
				modUpdateReport.failures.push({
					filename: instance.name,
					error:
						cause instanceof Error ? cause.message : String(cause),
				});
			}
		} finally {
			if (!isDisposed()) {
				modUpdateReport.currentFile = null;
				modUpdateReport.phase = null;
				modUpdateBusy = false;
				localOperationBusy = false;
			}
			if (modUpdateController === controller) {
				modUpdateController = undefined;
			}
		}
	}

	function cancelModUpdates() {
		if (!modUpdateBusy) return;
		cancelUpdates = true;
		modUpdateController?.abort();
	}

	async function uninstall(project: MarketProject) {
		if (isDisposed() || localOperationBusy || quickInstallBusy()) return;
		if (isInstanceBusy()) {
			showWarning(t("errors.title"), t("errors.INST_BUSY"));
			return;
		}
		if (!project.installed || isPackProtected(project.installed)) return;
		const filename = project.installed.filename;
		try {
			await deleteInstanceFile(instance.uuid, subDir, filename);
			if (isDisposed()) return;
			// Refresh by file; another version of this project may still be installed.
			await local.scanLocalItems(true);
			if (
				detail.selectedId === project.id &&
				!local
					.getRawLocalItems()
					.some((item) => item.installed?.filename === filename)
			) {
				detail.selectProject(null);
			}
		} catch (e) {
			console.error(e);
		}
	}

	async function toggleEnabled(project: MarketProject) {
		if (isDisposed() || localOperationBusy || quickInstallBusy()) return;
		if (isInstanceBusy()) {
			showWarning(t("errors.title"), t("errors.INST_BUSY"));
			return;
		}
		if (
			!project.installed ||
			!isModContent ||
			isPackProtected(project.installed)
		) {
			return;
		}
		const newEnabled = !project.installed.enabled;
		const filename = project.installed.filename;
		try {
			await toggleInstanceMod(instance.uuid, filename, newEnabled);
			if (isDisposed()) return;
			if (
				getFilters().source === "local" &&
				detail.selectedId === project.id
			) {
				pendingLocalRename = {
					from: project.id,
					to: `local-${toggleDisabledSuffix(filename, newEnabled)}`,
				};
			}
			await local.scanLocalItems(true);
			const selected = detail.selectedProject;
			if (
				detail.selectedId === project.id &&
				getFilters().source !== "local" &&
				selected
			) {
				await detail.loadDetail(selected);
			}
		} catch (e) {
			console.error(e);
		}
	}

	function toggleChecked(filename: string) {
		if (isDisposed() || localOperationBusy) return;
		if (checkedFiles.has(filename)) checkedFiles.delete(filename);
		else if (
			pagination.items.some(
				(item) =>
					item.installed?.filename === filename &&
					!isPackProtected(item.installed),
			)
		) {
			checkedFiles.add(filename);
		}
	}

	function selectAllLocal() {
		if (
			isDisposed() ||
			localOperationBusy ||
			getFilters().source !== "local"
		) {
			return;
		}
		for (const item of pagination.items) {
			if (item.installed && !isPackProtected(item.installed)) {
				checkedFiles.add(item.installed.filename);
			}
		}
	}

	function clearChecked() {
		if (!localOperationBusy) checkedFiles.clear();
	}

	async function runLocalBatch(
		filenames: string[],
		operation: (filename: string) => Promise<void>,
	) {
		if (
			isDisposed() ||
			localOperationBusy ||
			quickInstallBusy() ||
			filenames.length === 0
		) {
			return;
		}
		if (isInstanceBusy()) {
			showWarning(t("errors.title"), t("errors.INST_BUSY"));
			return;
		}
		localOperationBusy = true;
		localOperationReport = {
			total: filenames.length,
			completed: 0,
			succeeded: 0,
			failures: [],
		};
		try {
			// The backend holds an exclusive per-instance files lock, so
			// concurrent operations race and all but one fail.
			for (const filename of filenames) {
				if (isDisposed()) break;
				try {
					if (isInstanceBusy()) {
						throw new Error(t("errors.INST_BUSY"));
					}
					await operation(filename);
					if (isDisposed()) break;
					checkedFiles.delete(filename);
					localOperationReport!.succeeded++;
				} catch (error) {
					if (isDisposed()) break;
					localOperationReport!.failures.push({
						filename,
						error: String(error),
					});
				}
				localOperationReport!.completed++;
			}
			if (!isDisposed()) {
				await local.scanLocalItems(true);
				if (
					detail.selectedId &&
					!pagination.items.some(
						(item) => item.id === detail.selectedId,
					)
				) {
					detail.selectProject(null);
				}
			}
		} finally {
			localOperationBusy = false;
		}
	}

	async function manageLocal(
		action: LocalAction,
		filenames = [...checkedFiles],
	) {
		if (
			isDisposed() ||
			localOperationBusy ||
			(action !== "delete" && !isModContent)
		) {
			return;
		}
		const rawLocalItems = local.getRawLocalItems();
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Immutable batch snapshot, never rendered.
		const byFilename = new Map(
			rawLocalItems.map((item) => [item.installed!.filename, item]),
		);
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Deduplicate the snapshot without reactive allocations.
		const targets = [...new Set(filenames)].filter((filename) =>
			byFilename.has(filename),
		);
		await runLocalBatch(targets, async (filename) => {
			if (isPackProtected(byFilename.get(filename)?.installed)) {
				throw new Error(t("modpack.protected"));
			}
			if (action === "delete") {
				await deleteInstanceFile(instance.uuid, subDir, filename, true);
				return;
			}
			const enabled = action === "enable";
			if (byFilename.get(filename)!.installed!.enabled === enabled) {
				return;
			}
			const renamed = toggleDisabledSuffix(filename, enabled);
			if (byFilename.has(renamed)) {
				throw new Error(t("market.manage.fileExists"));
			}
			await toggleInstanceMod(instance.uuid, filename, enabled, true);
			if (detail.selectedId === `local-${filename}`) {
				pendingLocalRename = {
					from: detail.selectedId,
					to: `local-${renamed}`,
				};
			}
		});
	}

	async function importLocal(paths: string[]) {
		if (isDisposed() || localOperationBusy) return;
		const rawLocalItems = local.getRawLocalItems();
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Private collision lookup, never rendered.
		const existing = new Set(
			rawLocalItems.map((item) => item.installed!.filename),
		);
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Deduplicate the snapshot without reactive allocations.
		await runLocalBatch([...new Set(paths)], async (path) => {
			const filename = path.split(/[\\/]/).pop() ?? "";
			if (
				targetsProtectedMod(
					rawLocalItems.flatMap((item) =>
						item.installed ? [item.installed] : [],
					),
					filename,
				)
			) {
				throw new Error(t("modpack.protected"));
			}
			const extension = isModContent
				? /\.jar(?:\.disabled)?$/i
				: /\.zip$/i;
			if (!extension.test(filename)) {
				throw new Error(t("market.manage.invalidFile"));
			}
			if (existing.has(filename)) {
				throw new Error(t("market.manage.fileExists"));
			}
			existing.add(filename);
			await addInstanceFile(instance.uuid, subDir, path, false);
		});
	}

	function setPendingRename(from: string, to: string) {
		pendingLocalRename = { from, to };
	}

	function clearPendingRename() {
		pendingLocalRename = null;
	}

	function reset() {
		checkedFiles.clear();
		localOperationReport = null;
		pendingLocalRename = null;
	}

	function destroy() {
		modUpdateController?.abort();
		modUpdateController = undefined;
		modUpdateReport = null;
		modUpdateBusy = false;
		localOperationBusy = false;
		pendingLocalRename = null;
		localOperationReport = null;
		checkedFiles.clear();
	}

	return {
		checkedFiles,
		get localOperationBusy() {
			return localOperationBusy;
		},
		set localOperationBusy(value: boolean) {
			localOperationBusy = value;
		},
		get localOperationReport() {
			return localOperationReport;
		},
		get modUpdateBusy() {
			return modUpdateBusy;
		},
		get modUpdateReport() {
			return modUpdateReport;
		},
		get pendingLocalRename() {
			return pendingLocalRename;
		},
		updateOwnMods,
		cancelModUpdates,
		uninstall,
		toggleEnabled,
		toggleChecked,
		selectAllLocal,
		clearChecked,
		manageLocal,
		importLocal,
		setPendingRename,
		clearPendingRename,
		reset,
		destroy,
	};
}
