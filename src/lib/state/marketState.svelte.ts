import { SvelteSet } from "svelte/reactivity";
import {
	downloadMods,
	downloadResourcePacks,
	downloadShaderPacks,
	getCurseForgeFileDownloadUrl,
	getCurseForgeProject,
	getCurseForgeProjectFiles,
	getInstanceModIcons,
	getInstanceMods,
	getInstanceResourcePacks,
	getInstanceShaderPacks,
	getModrinthProjectVersions,
	type ModDownloadInfo,
	toggleInstanceMod,
} from "#lib/api/cubicApi.js";
import { registerModsRefreshCallback } from "#lib/api/launcherService.js";
import { replaceInstanceMod } from "#lib/api/modVersionsApi.js";
import {
	type ContentType,
	curseforgeVersionToMarket,
	type MarketProject,
	type MarketVersion,
	modrinthVersionToMarket,
	parseInstanceVersion,
} from "#lib/types/market.js";
import type { InstanceDto, ModDto } from "#lib/types/types.js";
import { InstState } from "#lib/types/types.js";
import { showWarning } from "#lib/state/state.svelte.js";
import { t } from "#lib/i18n/index.js";
import { createLocalModIcons } from "#lib/state/localModIcons.js";
import {
	downloadQueue,
	fileAlias,
	mergeDownloadQueue,
	modNameStem,
	type QueueEntry,
} from "#lib/utils/marketQuickInstall.js";
import {
	hasBlockedDependency,
	matchesInstalledDependency,
	needsDependencyPrompt,
	pickPreferredVersion,
	resolveModDependencies,
	selectedMissingDependencies,
	type ResolvedDependency,
} from "#lib/utils/modDependencies.js";
import { canUpdateOwnMod } from "#lib/utils/localModUpdates.js";
import {
	isPackProtected,
	targetsProtectedMod,
} from "#lib/utils/modpackMods.js";
import { createMarketPagination } from "#lib/state/market/pagination.svelte.js";
import { createMarketLocalCatalog } from "#lib/state/market/localCatalog.svelte.js";
import { createMarketSearch } from "#lib/state/market/search.svelte.js";
import { createMarketDetail } from "#lib/state/market/detail.svelte.js";
import { createMarketLocalOps } from "#lib/state/market/localOps.svelte.js";
import type { DependencyPrompt } from "#lib/state/market/types.js";

export type {
	DependencyPrompt,
	LocalAction,
	LocalOperationReport,
	LocalSort,
	LocalSourceFilter,
	LocalStatusFilter,
	MarketDetailState,
	MarketFilters,
	MarketSort,
	MarketSource,
	ModUpdateReport,
} from "#lib/state/market/types.js";

export function createMarketState(
	instance: InstanceDto,
	contentType: ContentType = "mods",
	getStatus = () => instance.status,
) {
	const parsed = parseInstanceVersion(instance);

	const isModContent = contentType === "mods";
	const localLoader = isModContent
		? (id: string) => getInstanceMods(id, false)
		: contentType === "resourcepacks"
			? getInstanceResourcePacks
			: getInstanceShaderPacks;
	const downloadFn = isModContent
		? downloadMods
		: contentType === "resourcepacks"
			? downloadResourcePacks
			: downloadShaderPacks;
	const subDir = isModContent
		? "mods"
		: contentType === "resourcepacks"
			? "resourcepacks"
			: "shaderpacks";
	const projectType = isModContent
		? "mod"
		: contentType === "resourcepacks"
			? "resourcepack"
			: "shader";

	const pagination = createMarketPagination();
	const localIcons = createLocalModIcons((files) =>
		getInstanceModIcons(instance.uuid, files),
	);
	let quickInstallState = $state<{
		key: string;
		status: "preparing" | "installing" | "error";
		error: string | null;
	} | null>(null);
	const quickInstallBusy = $derived(
		quickInstallState !== null && quickInstallState.status !== "error",
	);
	let quickInstallPromise: Promise<void> | undefined;
	let quickInstallController: AbortController | undefined;
	let dependencyPrompt = $state<DependencyPrompt | null>(null);
	let dependencyController: AbortController | undefined;
	const selectedOptionalKeys = new SvelteSet<string>();
	let resultsRevision = $state(0);
	let disposed = false;

	const search: ReturnType<typeof createMarketSearch> = createMarketSearch({
		isModContent,
		contentType,
		projectType,
		initial: parsed,
		pagination,
		getLocalMods: () => localCatalog.localModsById,
		applyLocalFilters: (merge) => localCatalog.applyLocalFilters(merge),
		scanLocalItems: (silent) => localCatalog.scanLocalItems(silent),
		getRawLocalItems: () => localCatalog.rawLocalItems,
		selectProject: (id) => detail.selectProject(id),
		getSelectedId: () => detail.selectedId,
		clearChecked: () => localOps.checkedFiles.clear(),
		getHasModpack: () => localCatalog.hasModpack,
		isLocalOperationBusy: () => localOps.localOperationBusy,
		requestLocalIcons: (projects) => localIcons.request(projects),
		isDisposed: () => disposed,
		resetPagination: () => resetPagination(),
		bumpResultsRevision: () => resultsRevision++,
	});

	const detail: ReturnType<typeof createMarketDetail> = createMarketDetail({
		pagination,
		icons: localIcons,
		getFilters: () => search.filters,
		isModContent,
		clearPendingRename: () => localOps.clearPendingRename(),
		isDisposed: () => disposed,
	});

	const localCatalog: ReturnType<typeof createMarketLocalCatalog> =
		createMarketLocalCatalog({
			instance,
			isModContent,
			localLoader,
			getFilters: () => search.filters,
			pagination,
			icons: localIcons,
			getCheckedFiles: () => localOps.checkedFiles,
			getPendingRename: () => localOps.pendingLocalRename,
			clearPendingRename: () => localOps.clearPendingRename(),
			getSelectedId: () => detail.selectedId,
			setSelectedId: (id) => detail.selectId(id),
			getSelectedProject: () => detail.selectedProject,
			setError: (value) => search.setError(value),
			isDisposed: () => disposed,
		});

	const localOps: ReturnType<typeof createMarketLocalOps> =
		createMarketLocalOps({
			instance,
			isModContent,
			subDir,
			getFilters: () => search.filters,
			pagination,
			local: {
				scanLocalItems: (silent) => localCatalog.scanLocalItems(silent),
				getRawLocalItems: () => localCatalog.rawLocalItems,
			},
			detail,
			projectVersions: (project, loader, gameVersion, signal) =>
				projectVersions(project, loader, gameVersion, signal),
			quickInstallBusy: () => quickInstallBusy,
			isInstanceBusy: () => isInstanceBusy(),
			isDisposed: () => disposed,
		});

	function resetPagination() {
		pagination.reset();
		resultsRevision++;
	}

	function resetState() {
		quickInstallController?.abort();
		quickInstallState = null;
		dependencyController?.abort();
		dependencyController = undefined;
		dependencyPrompt = null;
		selectedOptionalKeys.clear();
		search.invalidateSearch();
		detail.reset();
		const fresh = parseInstanceVersion(instance);
		search.resetFilters(fresh);
		localOps.reset();
		resetPagination();
		localCatalog.reset();
	}

	function getItem(index: number): MarketProject | null | undefined {
		if (search.filters.source === "local") return pagination.items[index];
		return pagination.getItem(index);
	}

	function ensureRange(first: number, last: number) {
		if (
			!disposed &&
			!detail.selectedId &&
			search.filters.source === "local"
		) {
			localIcons.request(pagination.items.slice(first, last + 1));
			return;
		}
		if (
			disposed ||
			detail.selectedId ||
			search.filters.source === "local" ||
			search.searchPending ||
			search.loadingRemote ||
			search.loadingMore ||
			search.error
		) {
			return;
		}
		for (
			let index = first;
			index <= last && index < pagination.loadedCount;
			index++
		) {
			const cached =
				getItem(index) !== undefined || pagination.pages.has(index);
			if (!cached) {
				void search.performSearch(false, index);
				return;
			}
		}
	}

	function isInstanceBusy() {
		const status = getStatus();
		return status === InstState.Started || status === InstState.Starting;
	}

	/** The full single-mod queue for a mod, revalidated after any async work. */
	async function prepareInstallData(
		project: MarketProject,
		version: MarketVersion,
		fromQuickInstall = false,
		fromDependencyPrompt = false,
	): Promise<{ queue: ModDownloadInfo[]; mods: ModDto[] }> {
		if (disposed) throw new DOMException("Market closed", "AbortError");
		if (isInstanceBusy()) {
			showWarning(t("errors.title"), t("errors.INST_BUSY"));
			throw new Error(t("errors.INST_BUSY"));
		}
		if (dependencyPrompt && !fromDependencyPrompt) {
			throw new Error(t("market.modVersions.busy"));
		}
		if (
			localOps.localOperationBusy ||
			(quickInstallBusy && !fromQuickInstall)
		) {
			throw new Error(t("market.modVersions.busy"));
		}
		if (project.installed && isModContent) {
			if (
				project.installed.pack_name != null ||
				isPackProtected(project.installed)
			) {
				throw new Error(t("modpack.protected"));
			}
			if (!detail.isVersionCompatible(version)) {
				throw new Error(t("market.modVersions.incompatible"));
			}
		}

		const mods = await getInstanceMods(instance.uuid, false);
		if (disposed) throw new DOMException("Market closed", "AbortError");
		// Updating an installed file is allowed even when the project forbids
		// redistribution; only fresh installs are blocked.
		if (!project.installed && version.redistributionAllowed === false) {
			throw new Error(t("market.quickInstall.noRedistribution"));
		}
		const source =
			project.source === "curseforge" ? "curseforge" : "modrinth";
		const projectId =
			source === "curseforge"
				? (project.curseforgeProjectId ?? project.id)
				: (project.modrinthProjectId ?? project.id);
		if (
			isModContent &&
			(isPackProtected(project.installed) ||
				targetsProtectedMod(mods, version.primaryFileName, projectId))
		) {
			throw new Error(t("modpack.protected"));
		}

		let url = version.primaryFileUrl;
		if (!url && source === "curseforge") {
			url = await getCurseForgeFileDownloadUrl(
				Number(version.id),
				version.primaryFileName,
			);
		}
		if (disposed) throw new DOMException("Market closed", "AbortError");
		if (!url || !version.primaryFileName) {
			throw new Error(
				t("market.quickInstall.noDownload", { name: project.title }),
			);
		}
		const file: ModDownloadInfo = {
			source,
			url,
			filename: version.primaryFileName,
			project_id: projectId,
			version_id: version.id,
		};
		if (!isModContent) return { queue: [file], mods };
		return {
			queue: downloadQueue(
				source,
				{
					project_id: projectId,
					title: project.title,
					icon_url: project.icon,
				},
				file,
				mods,
			),
			mods,
		};
	}

	async function prepareInstall(
		project: MarketProject,
		version: MarketVersion,
		fromQuickInstall = false,
	): Promise<ModDownloadInfo[]> {
		return (await prepareInstallData(project, version, fromQuickInstall))
			.queue;
	}

	async function resolveDependencies(
		project: MarketProject,
		version: MarketVersion,
		mods: ModDto[],
		signal: AbortSignal,
	): Promise<ResolvedDependency[]> {
		if (!isModContent) return [];
		return resolveModDependencies({
			project,
			version,
			loader: search.filters.loader,
			gameVersion: search.filters.gameVersion,
			installed: mods,
			signal,
		});
	}

	function openDependencyPrompt(
		project: MarketProject,
		version: MarketVersion,
		dependencies: ResolvedDependency[],
		origin: "quick" | "detail",
	): boolean {
		if (!needsDependencyPrompt(dependencies)) return false;
		selectedOptionalKeys.clear();
		dependencyPrompt = {
			project,
			version,
			dependencies,
			origin,
			busy: false,
			error: null,
		};
		return true;
	}

	async function projectVersions(
		project: MarketProject,
		loader: string,
		gameVersion: string,
		signal: AbortSignal,
	) {
		const projectId =
			project.modrinthProjectId ??
			project.curseforgeProjectId ??
			project.id;
		if (project.source !== "curseforge") {
			return (
				await getModrinthProjectVersions(
					projectId,
					isModContent ? loader : "",
					gameVersion,
					signal,
				)
			).map((version) =>
				modrinthVersionToMarket(
					version,
					project.installed?.version_id ?? undefined,
					project.installed?.sha1,
				),
			);
		}
		const [files, full] = await Promise.all([
			getCurseForgeProjectFiles(
				Number(projectId),
				isModContent ? loader : "",
				gameVersion,
				signal,
			),
			getCurseForgeProject(Number(projectId), signal),
		]);
		return files
			.filter((file) => file.isAvailable !== false)
			.map((file) =>
				curseforgeVersionToMarket(
					file,
					project.installed?.version_id ?? undefined,
					project.installed?.sha1,
					full?.allowModDistribution ?? true,
				),
			);
	}

	function installKey(project: MarketProject) {
		return `${project.source}:${
			project.modrinthProjectId ??
			project.curseforgeProjectId ??
			project.id
		}`;
	}

	async function installVersion(
		project: MarketProject,
		version: MarketVersion,
	) {
		if (disposed) throw new DOMException("Market closed", "AbortError");
		const controller = new AbortController();
		dependencyController?.abort();
		dependencyController = controller;
		try {
			const prepared = await prepareInstallData(project, version);
			const dependencies = await resolveDependencies(
				project,
				version,
				prepared.mods,
				controller.signal,
			);
			if (disposed) throw new DOMException("Market closed", "AbortError");
			if (
				openDependencyPrompt(project, version, dependencies, "detail")
			) {
				return;
			}
			await confirmInstall(project, prepared.queue);
		} finally {
			if (dependencyController === controller) {
				dependencyController = undefined;
			}
		}
	}

	function installQuick(project: MarketProject): Promise<void> {
		if (disposed) return Promise.resolve();
		if (dependencyPrompt) {
			return Promise.reject(new Error(t("market.modVersions.busy")));
		}
		const key = installKey(project);
		if (!project.installed && project.redistributionAllowed === false) {
			return Promise.reject(
				new Error(t("market.quickInstall.noRedistribution")),
			);
		}
		if (quickInstallPromise) {
			return quickInstallState?.key === key
				? quickInstallPromise
				: Promise.reject(new Error(t("market.modVersions.busy")));
		}
		const controller = new AbortController();
		quickInstallController = controller;
		quickInstallState = { key, status: "preparing", error: null };
		const id = instance.uuid;
		const instanceVersion = instance.version;
		const loader = search.filters.loader;
		const gameVersion = search.filters.gameVersion;
		const abandoned = () =>
			disposed || controller.signal.aborted || id !== instance.uuid;
		const assertAvailable = () => {
			if (isInstanceBusy()) throw new Error(t("errors.INST_BUSY"));
			if (localOps.localOperationBusy) {
				throw new Error(t("market.modVersions.busy"));
			}
			if (instance.version !== instanceVersion) {
				throw new Error(t("market.quickInstall.instanceChanged"));
			}
		};
		quickInstallPromise = (async () => {
			try {
				assertAvailable();
				const projectId =
					project.modrinthProjectId ??
					project.curseforgeProjectId ??
					project.id;
				if (
					project.source !== "modrinth" &&
					project.source !== "curseforge"
				) {
					throw new Error(t("market.modVersions.unidentified"));
				}
				const local = await localLoader(id);
				if (abandoned()) return;
				if (
					local.some(
						(mod) =>
							mod.source === project.source &&
							mod.project_id === projectId,
					)
				) {
					await localCatalog.scanLocalItems(true);
					return;
				}
				const versions = await projectVersions(
					project,
					loader,
					gameVersion,
					controller.signal,
				);
				if (abandoned()) return;
				const version = pickPreferredVersion(
					versions,
					isModContent ? loader : "",
					gameVersion,
				);
				if (!version) {
					throw new Error(
						t("market.quickInstall.noCompatibleVersion"),
					);
				}
				assertAvailable();
				const prepared = await prepareInstallData(
					project,
					version,
					true,
				);
				if (abandoned()) return;
				const dependencies = await resolveDependencies(
					project,
					version,
					prepared.mods,
					controller.signal,
				);
				if (abandoned()) return;
				if (
					openDependencyPrompt(
						project,
						version,
						dependencies,
						"quick",
					)
				) {
					return;
				}
				const queue = prepared.queue;
				// Revalidate after the asynchronous URL lookup. Newly installed
				// files must not be overwritten by this one-click operation.
				const latest = await localLoader(id);
				if (abandoned()) return;
				assertAvailable();
				if (
					latest.some(
						(mod) =>
							mod.source === project.source &&
							mod.project_id === projectId,
					)
				) {
					await localCatalog.scanLocalItems(true);
					return;
				}
				const [entry] = queue;
				if (
					targetsProtectedMod(
						latest,
						entry.filename,
						entry.project_id,
					)
				) {
					throw new Error(t("modpack.protected"));
				}
				if (
					latest.some(
						(mod) =>
							mod.filename
								.replace(/\.disabled$/i, "")
								.toLowerCase() ===
								entry.filename.toLowerCase() ||
							(mod.source === entry.source &&
								mod.project_id === entry.project_id),
					)
				) {
					throw new Error(
						t("market.quickInstall.fileExists", {
							name: entry.filename,
						}),
					);
				}
				quickInstallState = { key, status: "installing", error: null };
				await downloadFn(id, queue);
				if (!abandoned()) await localCatalog.scanLocalItems(true);
			} catch (cause) {
				if (abandoned()) return;
				quickInstallState = {
					key,
					status: "error",
					error:
						cause instanceof Error ? cause.message : String(cause),
				};
				throw cause;
			} finally {
				if (
					!disposed &&
					quickInstallState?.key === key &&
					quickInstallState.status !== "error"
				) {
					quickInstallState = null;
				}
				if (quickInstallController === controller) {
					quickInstallController = undefined;
				}
			}
		})().finally(() => {
			quickInstallPromise = undefined;
		});
		return quickInstallPromise;
	}

	async function confirmInstall(
		project: MarketProject,
		queue: ModDownloadInfo[],
		dependencies: ModDownloadInfo[] = [],
		rootVersion?: MarketVersion,
	) {
		if (disposed) return;
		if (isInstanceBusy()) {
			showWarning(t("errors.title"), t("errors.INST_BUSY"));
			throw new Error(t("errors.INST_BUSY"));
		}
		if (queue.length === 0 && dependencies.length === 0) return;
		if (localOps.localOperationBusy || quickInstallBusy) {
			throw new Error(t("market.modVersions.busy"));
		}
		let installed = project.installed;
		if (isModContent) {
			const mods = await getInstanceMods(instance.uuid, false);
			if (disposed) return;
			const target = queue[0];
			installed =
				mods.find(
					(mod) => mod.filename === project.installed?.filename,
				) ??
				mods.find(
					(mod) =>
						mod.source === target?.source &&
						mod.project_id === target?.project_id,
				);
			if (
				isPackProtected(installed) ||
				[...queue, ...dependencies].some((entry) =>
					targetsProtectedMod(mods, entry.filename, entry.project_id),
				)
			) {
				throw new Error(t("modpack.protected"));
			}
		}

		if (isModContent && installed) {
			if (installed.pack_name != null || isPackProtected(installed)) {
				throw new Error(t("modpack.protected"));
			}
			const source = project.source;
			if (source !== "modrinth" && source !== "curseforge") {
				throw new Error(t("market.modVersions.unidentified"));
			}
			const projectId = installed.project_id;
			const root = queue.find(
				(entry) =>
					entry.project_id === projectId &&
					(entry.source ?? source) === source,
			);
			if (!projectId || !root?.version_id) {
				throw new Error(t("market.modVersions.missingTarget"));
			}
			const targetVersion =
				detail.detail.versions.find(
					(version) => version.id === root.version_id,
				) ??
				(rootVersion?.id === root.version_id ? rootVersion : undefined);
			if (!targetVersion || !detail.isVersionCompatible(targetVersion)) {
				throw new Error(t("market.modVersions.incompatible"));
			}
			localOps.localOperationBusy = true;
			try {
				// Dependencies first: if one fails, the installed mod keeps its
				// current version and the whole operation can be retried.
				if (dependencies.length > 0) {
					await downloadFn(instance.uuid, dependencies);
					if (disposed) return;
				}
				const filename = await replaceInstanceMod(instance.uuid, {
					filename: installed.filename,
					expected_sha1: installed.sha1,
					target: {
						source,
						project_id: projectId,
						version_id: root.version_id,
					},
				});
				if (disposed) return;
				localOps.checkedFiles.delete(installed.filename);
				if (
					search.filters.source === "local" &&
					detail.selectedId === project.id
				) {
					localOps.setPendingRename(project.id, `local-${filename}`);
				}
				await localCatalog.scanLocalItems(true);
				if (!disposed && detail.selectedProject) {
					await detail.loadDetail(detail.selectedProject);
				}
			} finally {
				localOps.localOperationBusy = false;
			}
			return;
		}

		try {
			await downloadFn(instance.uuid, [...queue, ...dependencies]);
			if (disposed) return;
			await localCatalog.scanLocalItems(true);
			if (disposed) return;

			if (detail.selectedId === project.id) {
				const current =
					pagination.items.find((i) => i.id === project.id) ??
					project;
				await detail.loadDetail(current);
			}
		} catch (e) {
			console.error(e);
			throw e;
		}
	}

	async function dependencyQueue(
		dependencies: ResolvedDependency[],
		installed: ModDto[],
	): Promise<ModDownloadInfo[]> {
		const entries: QueueEntry[] = [];
		const enabledInstalled = installed.filter((mod) => mod.enabled);
		const selected = selectedMissingDependencies(
			dependencies,
			selectedOptionalKeys,
		);
		for (const dependency of selected) {
			if (!dependency.version) continue;
			// The modal can stay open while another scan installs this one.
			if (
				enabledInstalled.some((mod) =>
					matchesInstalledDependency(mod, dependency),
				)
			) {
				continue;
			}
			const sha1 = dependency.version.primaryFileSha1?.toLowerCase();
			if (
				sha1 &&
				enabledInstalled.some((mod) => mod.sha1?.toLowerCase() === sha1)
			) {
				continue;
			}
			const filename = dependency.version.primaryFileName;
			if (
				enabledInstalled.some(
					(mod) => fileAlias(mod.filename) === fileAlias(filename),
				)
			) {
				continue;
			}
			const stem = modNameStem(filename);
			if (
				stem.length >= 4 &&
				enabledInstalled.some(
					(mod) => modNameStem(mod.filename) === stem,
				)
			) {
				continue;
			}
			let url = dependency.version.primaryFileUrl;
			if (!url && dependency.source === "curseforge") {
				url = await getCurseForgeFileDownloadUrl(
					Number(dependency.version.id),
					dependency.version.primaryFileName,
				);
			}
			if (!url || !dependency.version.primaryFileName) {
				throw new Error(
					t("market.quickInstall.noDownload", {
						name: dependency.title,
					}),
				);
			}
			entries.push({
				source: dependency.source,
				project: {
					project_id: dependency.projectId,
					title: dependency.title,
					icon_url: dependency.icon,
				},
				file: {
					source: dependency.source,
					url,
					filename: dependency.version.primaryFileName,
					project_id: dependency.projectId,
					version_id: dependency.version.id,
				},
			});
		}
		return mergeDownloadQueue(entries, installed);
	}

	async function confirmDependencies() {
		const prompt = dependencyPrompt;
		if (!prompt || prompt.busy || disposed) return;
		if (isInstanceBusy()) {
			showWarning(t("errors.title"), t("errors.INST_BUSY"));
			prompt.error = t("errors.INST_BUSY");
			return;
		}
		prompt.busy = true;
		prompt.error = null;
		try {
			if (
				hasBlockedDependency(prompt.dependencies, selectedOptionalKeys)
			) {
				throw new Error(t("market.dependencies.blocked"));
			}
			const prepared = await prepareInstallData(
				prompt.project,
				prompt.version,
				prompt.origin === "quick",
				true,
			);
			if (disposed) return;
			const dependencies = await dependencyQueue(
				prompt.dependencies,
				prepared.mods,
			);
			await confirmInstall(
				prompt.project,
				prepared.queue,
				dependencies,
				prompt.version,
			);
			if (!disposed && dependencyPrompt === prompt) {
				dependencyPrompt = null;
				selectedOptionalKeys.clear();
			}
		} catch (cause) {
			if (!disposed && dependencyPrompt === prompt) {
				prompt.error =
					cause instanceof Error ? cause.message : String(cause);
			}
		} finally {
			if (!disposed && dependencyPrompt === prompt) prompt.busy = false;
		}
	}

	function cancelDependencies() {
		if (dependencyPrompt?.busy) return;
		dependencyController?.abort();
		dependencyController = undefined;
		dependencyPrompt = null;
		selectedOptionalKeys.clear();
	}

	function toggleOptionalDependency(key: string) {
		if (dependencyPrompt?.busy) return;
		if (selectedOptionalKeys.has(key)) {
			selectedOptionalKeys.delete(key);
		} else {
			selectedOptionalKeys.add(key);
		}
	}

	async function enableDependency(filename: string) {
		const prompt = dependencyPrompt;
		if (!prompt || prompt.busy || disposed) return;
		if (isInstanceBusy()) {
			showWarning(t("errors.title"), t("errors.INST_BUSY"));
			prompt.error = t("errors.INST_BUSY");
			return;
		}
		const controller = new AbortController();
		dependencyController?.abort();
		dependencyController = controller;
		prompt.busy = true;
		prompt.error = null;
		try {
			const mods = await getInstanceMods(instance.uuid, false);
			if (disposed) return;
			const target = mods.find((mod) => mod.filename === filename);
			if (!target) {
				throw new Error(t("market.dependencies.missingFile"));
			}
			if (isPackProtected(target)) {
				throw new Error(t("modpack.protected"));
			}
			if (!target.enabled) {
				await toggleInstanceMod(instance.uuid, filename, true);
				if (disposed) return;
				await localCatalog.scanLocalItems(true);
				if (disposed) return;
			}
			const fresh = await getInstanceMods(instance.uuid, false);
			if (disposed) return;
			const dependencies = await resolveDependencies(
				prompt.project,
				prompt.version,
				fresh,
				controller.signal,
			);
			if (disposed || dependencyPrompt !== prompt) return;
			prompt.dependencies = dependencies;
		} catch (cause) {
			if (!disposed && dependencyPrompt === prompt) {
				prompt.error =
					cause instanceof Error ? cause.message : String(cause);
			}
		} finally {
			if (dependencyController === controller) {
				dependencyController = undefined;
			}
			if (!disposed && dependencyPrompt === prompt) prompt.busy = false;
		}
	}

	function refresh() {
		if (localOps.localOperationBusy) return;
		if (search.filters.source === "local") {
			return localCatalog.scanLocalItems();
		}
		return search.performSearch(true);
	}

	function retry() {
		if (search.filters.source === "local") return refresh();
		return search.performSearch(
			pagination.items.length === 0,
			pagination.failedPageOffset,
		);
	}

	// Watch instance changes and reset
	let lastInstanceId = "";
	$effect(() => {
		if (!disposed && instance.uuid !== lastInstanceId) {
			lastInstanceId = instance.uuid;
			resetState();
			Promise.all([
				localCatalog.scanLocalItems(true),
				search.performSearch(true),
			]);
		}
	});

	// Auto-refresh local items when background enrichment completes
	const _unregisterRefresh = registerModsRefreshCallback(
		instance.uuid,
		() => {
			if (localOps.localOperationBusy) return;
			localCatalog.scanLocalItems(true);
		},
	);

	function destroy() {
		if (disposed) return;
		disposed = true;
		localOps.destroy();
		quickInstallController?.abort();
		quickInstallController = undefined;
		quickInstallState = null;
		dependencyController?.abort();
		dependencyController = undefined;
		dependencyPrompt = null;
		selectedOptionalKeys.clear();
		pagination.clear();
		search.destroy();
		localCatalog.destroy();
		_unregisterRefresh();
		localIcons.destroy();
		detail.destroy();
	}

	return {
		updateOwnMods: localOps.updateOwnMods,
		cancelModUpdates: localOps.cancelModUpdates,
		canUpdateMod: (project: MarketProject) =>
			isModContent && canUpdateOwnMod(project.installed),
		get updatableModCount() {
			return isModContent
				? localCatalog.rawLocalItems.filter((item) =>
						canUpdateOwnMod(item.installed),
					).length
				: 0;
		},
		get modUpdateBusy() {
			return localOps.modUpdateBusy;
		},
		get modUpdateReport() {
			return localOps.modUpdateReport;
		},
		installQuick,
		installVersion,
		get dependencyPrompt() {
			return dependencyPrompt;
		},
		get selectedOptionalKeys() {
			return selectedOptionalKeys;
		},
		toggleOptionalDependency,
		confirmDependencies,
		cancelDependencies,
		enableDependency,
		get quickInstallBusy() {
			return quickInstallBusy;
		},
		quickInstallStatus: (project: MarketProject) =>
			quickInstallState?.key === installKey(project)
				? quickInstallState.status
				: null,
		quickInstallError: (project: MarketProject) =>
			quickInstallState?.key === installKey(project)
				? quickInstallState.error
				: null,
		getLocalIcon: localIcons.get,
		checkedFiles: localOps.checkedFiles,
		toggleChecked: localOps.toggleChecked,
		selectAllLocal: localOps.selectAllLocal,
		clearChecked: localOps.clearChecked,
		manageLocal: localOps.manageLocal,
		importLocal: localOps.importLocal,
		setLocalStatus: search.setLocalStatus,
		setLocalOwnership: search.setLocalOwnership,
		get localOperationBusy() {
			return localOps.localOperationBusy;
		},
		get localOperationReport() {
			return localOps.localOperationReport;
		},
		get localCount() {
			return localCatalog.rawLocalItems.length;
		},
		get hasModpack() {
			return localCatalog.hasModpack;
		},
		get instanceBusy() {
			return isInstanceBusy();
		},
		get itemCount() {
			return search.filters.source === "local"
				? pagination.items.length
				: pagination.loadedCount;
		},
		get cachedPageCount() {
			return pagination.cachedPageCount;
		},
		getItem,
		ensureRange,
		get filters() {
			return search.filters;
		},
		get items() {
			return pagination.items;
		},
		get total() {
			return pagination.total;
		},
		get loading() {
			return (
				localCatalog.loadingLocal ||
				search.loadingRemote ||
				search.searchPending
			);
		},
		get resultsRevision() {
			return resultsRevision;
		},
		get loadingLocal() {
			return localCatalog.loadingLocal;
		},
		get loadingRemote() {
			return search.loadingRemote;
		},
		get loadingMore() {
			return search.loadingMore;
		},
		get error() {
			return search.error;
		},
		get hasMore() {
			return pagination.hasMore;
		},
		get selectedId() {
			return detail.selectedId;
		},
		get selectedProject() {
			return detail.selectedProject;
		},
		get detail() {
			return detail.detail;
		},
		get selectedVersion() {
			return detail.selectedVersion;
		},
		setSelectedVersion: detail.setSelectedVersion,
		isVersionCompatible: detail.isVersionCompatible,
		setSource: search.setSource,
		setQuery: search.setQuery,
		setCategory: search.setCategory,
		setSort: search.setSort,
		setLocalSort: search.setLocalSort,
		setLocalSource: search.setLocalSource,
		clearFilters: search.clearFilters,
		selectProject: detail.selectProject,
		loadMore: search.loadMore,
		prepareInstall,
		confirmInstall,
		uninstall: localOps.uninstall,
		toggleEnabled: localOps.toggleEnabled,
		refresh,
		retry,
		destroy,
	};
}
