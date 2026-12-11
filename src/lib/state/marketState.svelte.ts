import { SvelteSet } from "svelte/reactivity";
import {
	addInstanceFile,
	deleteInstanceFile,
	downloadMods,
	downloadResourcePacks,
	downloadShaderPacks,
	getCurseForgeFileDownloadUrl,
	getCurseForgeProject,
	getCurseForgeProjectDescription,
	getCurseForgeProjectFiles,
	getInstanceModIcons,
	getInstanceMods,
	getInstanceResourcePacks,
	getInstanceShaderPacks,
	getModrinthProject,
	getModrinthProjectVersions,
	type ModDownloadInfo,
	toggleInstanceMod,
} from "#lib/api/cubicApi.js";
import { registerModsRefreshCallback } from "#lib/api/launcherService.js";
import {
	type ModVersionRef,
	replaceInstanceMod,
} from "#lib/api/modVersionsApi.js";
import {
	type ContentType,
	curseforgeVersionToMarket,
	localModToMarket,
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
import {
	canUpdateOwnMod,
	latestModUpdate,
} from "#lib/utils/localModUpdates.js";
import {
	isPackProtected,
	targetsProtectedMod,
} from "#lib/utils/modpackMods.js";
import { createMarketPagination } from "#lib/state/market/pagination.svelte.js";
import { createMarketLocalCatalog } from "#lib/state/market/localCatalog.svelte.js";
import { createMarketSearch } from "#lib/state/market/search.svelte.js";
import type {
	DependencyPrompt,
	LocalAction,
	LocalOperationReport,
	MarketDetailState,
	ModUpdateReport,
} from "#lib/state/market/types.js";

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
	const checkedFiles = new SvelteSet<string>();
	let localOperationBusy = $state(false);
	let modUpdateBusy = $state(false);
	let modUpdateReport = $state<ModUpdateReport | null>(null);
	let modUpdateController: AbortController | undefined;
	let cancelUpdates = false;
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
	let localOperationReport = $state<LocalOperationReport | null>(null);
	let selectedId = $state<string | null>(null);
	const detail = $state<MarketDetailState>({
		versions: [],
		loading: false,
		error: null,
	});

	let overrideVersionId = $state<string | null>(null);
	let detailGen = 0;
	let resultsRevision = $state(0);
	let pendingLocalRename: { from: string; to: string } | null = null;
	let disposed = false;
	let detailController: AbortController | undefined;

	const selectedProject = $derived<MarketProject | null>(
		pagination.items.find((i) => i.id === selectedId) ?? null,
	);

	const selectedVersion = $derived.by<MarketVersion | null>(() => {
		if (detail.versions.length === 0) return null;

		if (overrideVersionId) {
			const overridden = detail.versions.find(
				(v) => v.id === overrideVersionId,
			);
			if (overridden) return overridden;
		}

		const installed = detail.versions.find((v) => v.isInstalled);
		if (installed) return installed;

		const compatible = detail.versions.find((v) => {
			if (!isGameVersionCompatible(v)) return false;
			return isModContent
				? v.loaders.includes(search.filters.loader)
				: true;
		});
		if (compatible) return compatible;

		return detail.versions[0];
	});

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
		selectProject: (id) => selectProject(id),
		getSelectedId: () => selectedId,
		clearChecked: () => checkedFiles.clear(),
		getHasModpack: () => localCatalog.hasModpack,
		isLocalOperationBusy: () => localOperationBusy,
		requestLocalIcons: (projects) => localIcons.request(projects),
		isDisposed: () => disposed,
		resetPagination: () => resetPagination(),
		bumpResultsRevision: () => resultsRevision++,
	});

	const localCatalog: ReturnType<typeof createMarketLocalCatalog> =
		createMarketLocalCatalog({
			instance,
			isModContent,
			localLoader,
			getFilters: () => search.filters,
			pagination,
			icons: localIcons,
			checkedFiles,
			getPendingRename: () => pendingLocalRename,
			clearPendingRename: () => {
				pendingLocalRename = null;
			},
			getSelectedId: () => selectedId,
			setSelectedId: (id) => {
				selectedId = id;
			},
			getSelectedProject: () => selectedProject,
			setError: (value) => search.setError(value),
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
		detailGen++;
		const fresh = parseInstanceVersion(instance);
		search.resetFilters(fresh);
		checkedFiles.clear();
		localOperationReport = null;
		resetPagination();
		selectedId = null;
		pendingLocalRename = null;
		overrideVersionId = null;
		detail.fullProject = undefined;
		detail.curseforgeDescription = "";
		detail.versions = [];
		detail.loading = false;
		detail.error = null;
		localCatalog.reset();
	}

	function getItem(index: number): MarketProject | null | undefined {
		if (search.filters.source === "local") return pagination.items[index];
		return pagination.getItem(index);
	}

	function ensureRange(first: number, last: number) {
		if (!disposed && !selectedId && search.filters.source === "local") {
			localIcons.request(pagination.items.slice(first, last + 1));
			return;
		}
		if (
			disposed ||
			selectedId ||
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

	function toggleDisabledSuffix(filename: string, enabled: boolean): string {
		if (enabled) {
			return filename.replace(/\.disabled$/i, "");
		}
		return /\.disabled$/i.test(filename)
			? filename
			: `${filename}.disabled`;
	}

	async function loadDetail(project: MarketProject) {
		if (disposed) return;
		detailController?.abort();
		const controller = new AbortController();
		detailController = controller;
		const gen = ++detailGen;
		detail.loading = true;
		detail.error = null;
		overrideVersionId = null;
		detail.fullProject = undefined;
		detail.curseforgeDescription = "";
		detail.versions = [];

		if (project.source === "curseforge") {
			const projectId = project.curseforgeProjectId ?? project.id;
			if (!projectId || isNaN(Number(projectId))) {
				detail.loading = false;
				detailController = undefined;
				return;
			}

			try {
				const [full, files, description] = await Promise.all([
					getCurseForgeProject(Number(projectId), controller.signal),
					getCurseForgeProjectFiles(
						Number(projectId),
						isModContent ? search.filters.loader : "",
						search.filters.gameVersion,
						controller.signal,
					),
					getCurseForgeProjectDescription(
						Number(projectId),
						controller.signal,
					),
				]);

				if (gen !== detailGen) return;
				if (full) {
					detail.fullProject = full;
				}
				detail.curseforgeDescription = description ?? "";

				const installedFileId = project.curseforgeVersionId;
				const distributionAllowed = full?.allowModDistribution ?? true;
				detail.versions = files.map((f) =>
					curseforgeVersionToMarket(
						f,
						installedFileId ??
							project.installed?.version_id ??
							undefined,
						project.installed?.sha1,
						distributionAllowed,
					),
				);
			} catch (e) {
				if (gen !== detailGen) return;
				detail.error = String(e ?? t("market.browse.detailsError"));
			} finally {
				controller.abort();
				if (gen === detailGen) {
					detail.loading = false;
					detailController = undefined;
				}
			}
			return;
		}

		const projectId =
			project.modrinthProjectId ??
			(project.source === "modrinth" ? project.id : undefined);
		if (!projectId) {
			detail.loading = false;
			detailController = undefined;
			return;
		}

		try {
			const versionLoader = isModContent ? search.filters.loader : "";
			const [full, versions] = await Promise.all([
				getModrinthProject(projectId, controller.signal),
				getModrinthProjectVersions(
					projectId,
					versionLoader,
					search.filters.gameVersion,
					controller.signal,
				),
			]);

			if (gen !== detailGen) return;
			if (full) {
				detail.fullProject = full;
			}

			const installedVersionId = project.modrinthVersionId;
			detail.versions = versions.map((v) =>
				modrinthVersionToMarket(
					v,
					installedVersionId ??
						project.installed?.version_id ??
						undefined,
					project.installed?.sha1,
				),
			);
		} catch (e) {
			if (gen !== detailGen) return;
			detail.error = String(e ?? t("market.browse.detailsError"));
		} finally {
			controller.abort();
			if (gen === detailGen) {
				detail.loading = false;
				detailController = undefined;
			}
		}
	}

	function selectProject(id: string | null) {
		if (disposed) return;
		detailController?.abort();
		detailController = undefined;
		detailGen++;
		pendingLocalRename = null;
		selectedId = id;
		if (selectedProject) {
			localIcons.request([selectedProject]);
			loadDetail(selectedProject);
		} else {
			detail.loading = false;
			detail.fullProject = undefined;
			detail.curseforgeDescription = "";
			detail.versions = [];
			detail.error = null;
			overrideVersionId = null;
		}
	}

	function isGameVersionCompatible(version: MarketVersion): boolean {
		return version.gameVersions.includes(search.filters.gameVersion);
	}

	function setSelectedVersion(version: MarketVersion) {
		if (disposed) return;
		overrideVersionId = version.id;
	}

	function isVersionCompatible(version: MarketVersion): boolean {
		if (!isGameVersionCompatible(version)) return false;
		return isModContent
			? version.loaders.includes(search.filters.loader)
			: true;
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
		if (localOperationBusy || (quickInstallBusy && !fromQuickInstall)) {
			throw new Error(t("market.modVersions.busy"));
		}
		if (project.installed && isModContent) {
			if (
				project.installed.pack_name != null ||
				isPackProtected(project.installed)
			) {
				throw new Error(t("modpack.protected"));
			}
			if (!isVersionCompatible(version)) {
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
			if (localOperationBusy) {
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

	async function updateOwnMods(filenames?: string[]) {
		if (
			disposed ||
			!isModContent ||
			localOperationBusy ||
			quickInstallBusy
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
		const loader = search.filters.loader;
		const gameVersion = search.filters.gameVersion;
		const available = () => {
			if (isInstanceBusy()) throw new Error(t("errors.INST_BUSY"));
			if (instance.version !== instanceVersion || instance.uuid !== id) {
				throw new Error(t("market.quickInstall.instanceChanged"));
			}
		};
		try {
			const mods = await getInstanceMods(id, false);
			if (disposed) return;
			const requested = filenames
				? mods.filter((mod) => filenames.includes(mod.filename))
				: mods;
			const targets = requested.filter(canUpdateOwnMod);
			modUpdateReport.total = targets.length;
			modUpdateReport.skipped = requested.length - targets.length;
			for (const target of targets) {
				if (disposed || cancelUpdates) break;
				modUpdateReport.currentFile = target.filename;
				modUpdateReport.phase = "checking";
				try {
					available();
					// Earlier replacements can update dependencies and rename files.
					// Always find the current file by provider/project, not stale filename.
					const fresh = await getInstanceMods(id, false);
					if (disposed || cancelUpdates) break;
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
					if (disposed || cancelUpdates) break;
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
					if (disposed) return;
					modUpdateReport.updated++;
					checkedFiles.delete(mod.filename);
					if (
						search.filters.source === "local" &&
						selectedId === `local-${mod.filename}`
					) {
						pendingLocalRename = {
							from: selectedId,
							to: `local-${filename}`,
						};
					}
					await localCatalog.scanLocalItems(true);
					if (disposed) return;
				} catch (cause) {
					if (disposed) return;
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
			if (!disposed && cancelUpdates) {
				modUpdateReport.cancelled = true;
				modUpdateReport.skipped +=
					modUpdateReport.total - modUpdateReport.completed;
			}
		} catch (cause) {
			if (!disposed) {
				modUpdateReport.failures.push({
					filename: instance.name,
					error:
						cause instanceof Error ? cause.message : String(cause),
				});
			}
		} finally {
			if (!disposed) {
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
		if (localOperationBusy || quickInstallBusy) {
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
				detail.versions.find(
					(version) => version.id === root.version_id,
				) ??
				(rootVersion?.id === root.version_id ? rootVersion : undefined);
			if (!targetVersion || !isVersionCompatible(targetVersion)) {
				throw new Error(t("market.modVersions.incompatible"));
			}
			localOperationBusy = true;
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
				checkedFiles.delete(installed.filename);
				if (
					search.filters.source === "local" &&
					selectedId === project.id
				) {
					pendingLocalRename = {
						from: project.id,
						to: `local-${filename}`,
					};
				}
				await localCatalog.scanLocalItems(true);
				if (!disposed && selectedProject) {
					await loadDetail(selectedProject);
				}
			} finally {
				localOperationBusy = false;
			}
			return;
		}

		try {
			await downloadFn(instance.uuid, [...queue, ...dependencies]);
			if (disposed) return;
			await localCatalog.scanLocalItems(true);
			if (disposed) return;

			if (selectedId === project.id) {
				const current =
					pagination.items.find((i) => i.id === project.id) ??
					project;
				await loadDetail(current);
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

	async function uninstall(project: MarketProject) {
		if (disposed || localOperationBusy || quickInstallBusy) return;
		if (isInstanceBusy()) {
			showWarning(t("errors.title"), t("errors.INST_BUSY"));
			return;
		}
		if (!project.installed || isPackProtected(project.installed)) return;
		const filename = project.installed.filename;
		try {
			await deleteInstanceFile(instance.uuid, subDir, filename);
			if (disposed) return;
			// Refresh by file; another version of this project may still be installed.
			await localCatalog.scanLocalItems(true);
			if (
				selectedId === project.id &&
				!localCatalog.rawLocalItems.some(
					(item) => item.installed?.filename === filename,
				)
			) {
				selectProject(null);
			}
		} catch (e) {
			console.error(e);
		}
	}

	async function toggleEnabled(project: MarketProject) {
		if (disposed || localOperationBusy || quickInstallBusy) return;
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
			if (disposed) return;
			if (
				search.filters.source === "local" &&
				selectedId === project.id
			) {
				pendingLocalRename = {
					from: project.id,
					to: `local-${toggleDisabledSuffix(filename, newEnabled)}`,
				};
			}
			await localCatalog.scanLocalItems(true);
			if (
				selectedId === project.id &&
				search.filters.source !== "local" &&
				selectedProject
			) {
				await loadDetail(selectedProject);
			}
		} catch (e) {
			console.error(e);
		}
	}

	function toggleChecked(filename: string) {
		if (disposed || localOperationBusy) return;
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
			disposed ||
			localOperationBusy ||
			search.filters.source !== "local"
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
			disposed ||
			localOperationBusy ||
			quickInstallBusy ||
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
				if (disposed) break;
				try {
					if (isInstanceBusy()) {
						throw new Error(t("errors.INST_BUSY"));
					}
					await operation(filename);
					if (disposed) break;
					checkedFiles.delete(filename);
					localOperationReport!.succeeded++;
				} catch (error) {
					if (disposed) break;
					localOperationReport!.failures.push({
						filename,
						error: String(error),
					});
				}
				localOperationReport!.completed++;
			}
			if (!disposed) {
				await localCatalog.scanLocalItems(true);
				if (
					selectedId &&
					!pagination.items.some((item) => item.id === selectedId)
				) {
					selectProject(null);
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
			disposed ||
			localOperationBusy ||
			(action !== "delete" && !isModContent)
		) {
			return;
		}
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Immutable batch snapshot, never rendered.
		const byFilename = new Map(
			localCatalog.rawLocalItems.map((item) => [
				item.installed!.filename,
				item,
			]),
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
			if (selectedId === `local-${filename}`) {
				pendingLocalRename = {
					from: selectedId,
					to: `local-${renamed}`,
				};
			}
		});
	}

	async function importLocal(paths: string[]) {
		if (disposed || localOperationBusy) return;
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Private collision lookup, never rendered.
		const existing = new Set(
			localCatalog.rawLocalItems.map((item) => item.installed!.filename),
		);
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Deduplicate the snapshot without reactive allocations.
		await runLocalBatch([...new Set(paths)], async (path) => {
			const filename = path.split(/[\\/]/).pop() ?? "";
			if (
				targetsProtectedMod(
					localCatalog.rawLocalItems.flatMap((item) =>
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

	function refresh() {
		if (localOperationBusy) return;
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
			if (localOperationBusy) return;
			localCatalog.scanLocalItems(true);
		},
	);

	function destroy() {
		if (disposed) return;
		disposed = true;
		modUpdateController?.abort();
		modUpdateController = undefined;
		modUpdateReport = null;
		modUpdateBusy = false;
		localOperationBusy = false;
		quickInstallController?.abort();
		quickInstallController = undefined;
		quickInstallState = null;
		dependencyController?.abort();
		dependencyController = undefined;
		dependencyPrompt = null;
		selectedOptionalKeys.clear();
		detailController?.abort();
		detailController = undefined;
		pagination.clear();
		detailGen++;
		pendingLocalRename = null;
		search.destroy();
		localCatalog.destroy();
		_unregisterRefresh();
		localOperationReport = null;

		localIcons.destroy();
		selectedId = null;
		overrideVersionId = null;
		detail.fullProject = undefined;
		detail.curseforgeDescription = "";
		detail.versions = [];
		detail.loading = false;
		detail.error = null;
		checkedFiles.clear();
	}

	return {
		updateOwnMods,
		cancelModUpdates,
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
			return modUpdateBusy;
		},
		get modUpdateReport() {
			return modUpdateReport;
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
		checkedFiles,
		toggleChecked,
		selectAllLocal,
		clearChecked,
		manageLocal,
		importLocal,
		setLocalStatus: search.setLocalStatus,
		setLocalOwnership: search.setLocalOwnership,
		get localOperationBusy() {
			return localOperationBusy;
		},
		get localOperationReport() {
			return localOperationReport;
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
			return selectedId;
		},
		get selectedProject() {
			return selectedProject;
		},
		get detail() {
			return detail;
		},
		get selectedVersion() {
			return selectedVersion;
		},
		setSelectedVersion,
		isVersionCompatible,
		setSource: search.setSource,
		setQuery: search.setQuery,
		setCategory: search.setCategory,
		setSort: search.setSort,
		setLocalSort: search.setLocalSort,
		setLocalSource: search.setLocalSource,
		clearFilters: search.clearFilters,
		selectProject,
		loadMore: search.loadMore,
		prepareInstall,
		confirmInstall,
		uninstall,
		toggleEnabled,
		refresh,
		retry,
		destroy,
	};
}
