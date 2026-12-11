import {
	getCurseForgeProject,
	getCurseForgeProjectDescription,
	getCurseForgeProjectFiles,
	getModrinthProject,
	getModrinthProjectVersions,
} from "#lib/api/cubicApi.js";
import { t } from "#lib/i18n/index.js";
import type { createMarketPagination } from "#lib/state/market/pagination.svelte.js";
import type {
	MarketDetailState,
	MarketFilters,
} from "#lib/state/market/types.js";
import {
	curseforgeVersionToMarket,
	type MarketProject,
	type MarketVersion,
	modrinthVersionToMarket,
} from "#lib/types/market.js";

type MarketPagination = ReturnType<typeof createMarketPagination>;

interface DetailDeps {
	pagination: MarketPagination;
	icons: { request(projects: MarketProject[]): void };
	getFilters: () => MarketFilters;
	isModContent: boolean;
	clearPendingRename: () => void;
	isDisposed: () => boolean;
}

export function createMarketDetail({
	pagination,
	icons,
	getFilters,
	isModContent,
	clearPendingRename,
	isDisposed,
}: DetailDeps) {
	let selectedId = $state<string | null>(null);
	const detail = $state<MarketDetailState>({
		versions: [],
		loading: false,
		error: null,
	});
	let overrideVersionId = $state<string | null>(null);
	let detailGen = 0;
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
				? v.loaders.includes(getFilters().loader)
				: true;
		});
		if (compatible) return compatible;

		return detail.versions[0];
	});

	async function loadDetail(project: MarketProject) {
		if (isDisposed()) return;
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
				const filters = getFilters();
				const [full, files, description] = await Promise.all([
					getCurseForgeProject(Number(projectId), controller.signal),
					getCurseForgeProjectFiles(
						Number(projectId),
						isModContent ? filters.loader : "",
						filters.gameVersion,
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
			const filters = getFilters();
			const versionLoader = isModContent ? filters.loader : "";
			const [full, versions] = await Promise.all([
				getModrinthProject(projectId, controller.signal),
				getModrinthProjectVersions(
					projectId,
					versionLoader,
					filters.gameVersion,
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
		if (isDisposed()) return;
		detailController?.abort();
		detailController = undefined;
		detailGen++;
		clearPendingRename();
		selectedId = id;
		if (selectedProject) {
			icons.request([selectedProject]);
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
		return version.gameVersions.includes(getFilters().gameVersion);
	}

	function setSelectedVersion(version: MarketVersion) {
		if (isDisposed()) return;
		overrideVersionId = version.id;
	}

	function isVersionCompatible(version: MarketVersion): boolean {
		if (!isGameVersionCompatible(version)) return false;
		return isModContent
			? version.loaders.includes(getFilters().loader)
			: true;
	}

	function reset() {
		detailGen++;
		selectedId = null;
		overrideVersionId = null;
		detail.fullProject = undefined;
		detail.curseforgeDescription = "";
		detail.versions = [];
		detail.loading = false;
		detail.error = null;
	}

	function destroy() {
		detailController?.abort();
		detailController = undefined;
		reset();
	}

	return {
		get selectedId() {
			return selectedId;
		},
		selectId(id: string | null) {
			selectedId = id;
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
		loadDetail,
		selectProject,
		setSelectedVersion,
		isVersionCompatible,
		reset,
		destroy,
	};
}
