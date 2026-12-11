import type { SvelteMap } from "svelte/reactivity";
import { searchCurseForge, searchModrinth } from "#lib/api/cubicApi.js";
import { t } from "#lib/i18n/index.js";
import type { createMarketPagination } from "#lib/state/market/pagination.svelte.js";
import {
	CURSEFORGE_CATEGORY_IDS,
	CURSEFORGE_CLASS_IDS,
	PAGE_SIZE,
	type LocalSort,
	type LocalSourceFilter,
	type LocalStatusFilter,
	type MarketFilters,
	type MarketSort,
	type MarketSource,
} from "#lib/state/market/types.js";
import {
	type ContentType,
	curseforgeProjectToMarket,
	type MarketProject,
	modrinthProjectToMarket,
} from "#lib/types/market.js";
import type { ModDto } from "#lib/types/types.js";
import type { ModOwnership } from "#lib/utils/modpackMods.js";

type MarketPagination = ReturnType<typeof createMarketPagination>;

interface SearchDeps {
	isModContent: boolean;
	contentType: ContentType;
	projectType: "mod" | "resourcepack" | "shader";
	initial: { loader: string; gameVersion: string };
	pagination: MarketPagination;
	getLocalMods: () => SvelteMap<string, ModDto>;
	applyLocalFilters: (merge?: boolean) => void;
	scanLocalItems: (silent?: boolean) => Promise<void>;
	getRawLocalItems: () => MarketProject[];
	selectProject: (id: string | null) => void;
	getSelectedId: () => string | null;
	clearChecked: () => void;
	getHasModpack: () => boolean;
	isLocalOperationBusy: () => boolean;
	requestLocalIcons: (projects: MarketProject[]) => void;
	isDisposed: () => boolean;
	resetPagination: () => void;
	bumpResultsRevision: () => void;
}

export function createMarketSearch({
	isModContent,
	contentType,
	projectType,
	initial,
	pagination,
	getLocalMods,
	applyLocalFilters,
	scanLocalItems,
	getRawLocalItems,
	selectProject,
	getSelectedId,
	clearChecked,
	getHasModpack,
	isLocalOperationBusy,
	requestLocalIcons,
	isDisposed,
	resetPagination,
	bumpResultsRevision,
}: SearchDeps) {
	const filters = $state<MarketFilters>({
		source: "modrinth",
		query: "",
		loader: initial.loader.toLowerCase(),
		gameVersion: initial.gameVersion,
		category: null,
		sort: "auto",
		localSort: "name-asc",
		localSource: "all",
		localStatus: "all",
		localOwnership: "own",
	});
	let loadingRemote = $state(false);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	let searchGen = 0;
	let searchPending = $state(false);
	let searchTimer: ReturnType<typeof setTimeout> | undefined;
	let searchController: AbortController | undefined;

	const normalizedQuery = $derived(filters.query.trim().toLowerCase());
	const searchSort = $derived(
		filters.sort === "auto"
			? normalizedQuery
				? "relevance"
				: "downloads"
			: filters.sort,
	);

	function invalidateSearch() {
		searchGen++;
		searchController?.abort();
		searchController = undefined;
		clearTimeout(searchTimer);
		searchTimer = undefined;
		searchPending = false;
		loadingRemote = false;
		loadingMore = false;
		error = null;
	}

	async function searchRemoteModrinth(reset = false, pageOffset?: number) {
		if (isDisposed()) return;
		if (!reset && (loadingRemote || loadingMore)) return;

		if (reset) {
			resetPagination();
		} else if (
			(pageOffset === undefined && !pagination.hasMore) ||
			loadingMore
		) {
			return;
		}

		const gen = ++searchGen;
		const controller = new AbortController();
		searchController = controller;
		const currentOffset = pageOffset ?? pagination.offset;

		if (reset) {
			loadingRemote = true;
		} else {
			loadingMore = true;
		}
		error = null;

		try {
			const category = filters.category;
			const index = searchSort;

			const searchLoader = isModContent ? filters.loader : "";

			const result = await searchModrinth(
				filters.query.trim(),
				searchLoader,
				filters.gameVersion,
				category,
				index,
				PAGE_SIZE,
				currentOffset,
				projectType,
				controller.signal,
			);

			if (gen !== searchGen) return;
			if (!result) throw new Error(t("market.browse.searchError"));

			const localMods = getLocalMods();
			const mapped = result.hits.map((hit) => {
				const project = modrinthProjectToMarket(hit);
				const id = project.modrinthProjectId ?? project.id;
				const local = localMods.get(id);
				if (local) project.installed = local;
				return project;
			});

			pagination.append(mapped, result.total_hits, currentOffset);
			pagination.failedPageOffset = undefined;
		} catch (e) {
			if (gen === searchGen) {
				pagination.failedPageOffset = currentOffset;
				error = String(e ?? t("market.browse.searchError"));
			}
		} finally {
			if (gen === searchGen) {
				searchController = undefined;
				loadingRemote = false;
				loadingMore = false;
			}
		}
	}

	async function searchRemoteCurseForge(reset = false, pageOffset?: number) {
		if (isDisposed()) return;
		if (!reset && (loadingRemote || loadingMore)) return;

		if (reset) {
			resetPagination();
		} else if (
			(pageOffset === undefined && !pagination.hasMore) ||
			loadingMore
		) {
			return;
		}

		const gen = ++searchGen;
		const controller = new AbortController();
		searchController = controller;
		const currentOffset = pageOffset ?? pagination.offset;

		if (reset) {
			loadingRemote = true;
		} else {
			loadingMore = true;
		}
		error = null;

		try {
			const categoryId =
				isModContent && filters.category
					? CURSEFORGE_CATEGORY_IDS[filters.category]
					: null;
			const category = categoryId ? String(categoryId) : null;
			const index = searchSort;
			// Loaders only apply to mods; resource packs and shaders ignore them.
			const searchLoader = isModContent ? filters.loader : "";

			const result = await searchCurseForge(
				filters.query.trim(),
				searchLoader,
				filters.gameVersion,
				category,
				index,
				PAGE_SIZE,
				currentOffset,
				CURSEFORGE_CLASS_IDS[contentType],
				controller.signal,
			);

			if (gen !== searchGen) return;
			if (!result) throw new Error(t("market.browse.searchError"));

			const localMods = getLocalMods();
			const mapped = result.data.map((hit) => {
				const project = curseforgeProjectToMarket(hit);
				const id = project.curseforgeProjectId ?? project.id;
				const local = localMods.get(id);
				if (local) project.installed = local;
				return project;
			});

			pagination.append(
				mapped,
				result.pagination.totalCount,
				currentOffset,
			);
			pagination.failedPageOffset = undefined;
		} catch (e) {
			if (gen === searchGen) {
				pagination.failedPageOffset = currentOffset;
				error = String(e ?? t("market.browse.searchError"));
			}
		} finally {
			if (gen === searchGen) {
				searchController = undefined;
				loadingRemote = false;
				loadingMore = false;
			}
		}
	}

	function performSearch(reset = false, pageOffset?: number) {
		if (isDisposed()) return Promise.resolve();
		if (reset) {
			invalidateSearch();
			selectProject(null);
		}
		if (filters.source === "local") {
			applyLocalFilters();
			return Promise.resolve();
		}
		if (filters.source === "curseforge") {
			return searchRemoteCurseForge(reset, pageOffset);
		}
		return searchRemoteModrinth(reset, pageOffset);
	}

	function debouncedSearch(reset = true) {
		if (isDisposed()) return;
		// Invalidate immediately: an old response can arrive during the debounce.
		invalidateSearch();
		selectProject(null);
		searchPending = true;
		searchTimer = setTimeout(() => {
			searchTimer = undefined;
			searchPending = false;
			performSearch(reset);
		}, 250);
	}

	function loadMore() {
		if (isDisposed() || getSelectedId()) return;
		if (
			filters.source !== "local" &&
			searchTimer === undefined &&
			!error &&
			pagination.hasMore &&
			!loadingRemote &&
			!loadingMore
		) {
			performSearch(false);
		}
	}

	function setSource(source: MarketSource) {
		if (isDisposed()) return;
		if (source === filters.source) return;
		// Invalidate in-flight pages before changing the list's source.
		invalidateSearch();
		resetPagination();
		filters.source = source;
		requestLocalIcons([]);
		clearChecked();
		selectProject(null);
		searchPending = true;
		searchTimer = setTimeout(async () => {
			searchTimer = undefined;
			searchPending = false;
			if (source === "local") {
				if (getRawLocalItems().length === 0) {
					await scanLocalItems();
				} else {
					applyLocalFilters();
				}
			} else {
				await Promise.all([scanLocalItems(true), performSearch(true)]);
			}
		}, 200);
	}

	function setQuery(query: string) {
		if (isDisposed()) return;
		if (query === filters.query) return;
		filters.query = query;
		if (filters.source === "local") {
			bumpResultsRevision();
			selectProject(null);
			clearChecked();
			applyLocalFilters();
			return;
		}
		debouncedSearch(true);
	}

	function setCategory(category: string | null) {
		if (isDisposed()) return;
		if (category === filters.category) return;
		filters.category = category;
		debouncedSearch(true);
	}

	function setSort(sort: MarketSort) {
		if (isDisposed()) return;
		if (sort === filters.sort) return;
		filters.sort = sort;
		debouncedSearch(true);
	}

	function setLocalSort(sort: LocalSort) {
		if (isDisposed()) return;
		filters.localSort = sort;
		if (filters.source === "local") {
			bumpResultsRevision();
			applyLocalFilters();
		}
	}

	function setLocalSource(source: LocalSourceFilter) {
		if (isDisposed()) return;
		filters.localSource = source;
		clearChecked();
		if (filters.source === "local") {
			bumpResultsRevision();
			selectProject(null);
			applyLocalFilters();
		}
	}

	function setLocalStatus(status: LocalStatusFilter) {
		if (isDisposed() || !isModContent || status === filters.localStatus) {
			return;
		}
		filters.localStatus = status;
		clearChecked();
		bumpResultsRevision();
		selectProject(null);
		applyLocalFilters();
	}

	function setLocalOwnership(ownership: ModOwnership) {
		if (
			isDisposed() ||
			!isModContent ||
			!getHasModpack() ||
			isLocalOperationBusy()
		) {
			return;
		}
		filters.localOwnership = ownership;
		clearChecked();
		bumpResultsRevision();
		selectProject(null);
		applyLocalFilters();
	}

	function clearFilters() {
		if (isDisposed()) return;
		filters.category = null;
		filters.sort = "auto";
		filters.localSort = "name-asc";
		filters.localSource = "all";
		filters.localStatus = "all";
		filters.localOwnership = "own";
		clearChecked();
		if (filters.source === "local") {
			bumpResultsRevision();
			applyLocalFilters();
		} else {
			debouncedSearch(true);
		}
	}

	function resetFilters(next: { loader: string; gameVersion: string }) {
		filters.source = "modrinth";
		filters.query = "";
		filters.loader = next.loader.toLowerCase();
		filters.gameVersion = next.gameVersion;
		filters.category = null;
		filters.sort = "auto";
		filters.localSort = "name-asc";
		filters.localSource = "all";
		filters.localStatus = "all";
		filters.localOwnership = "own";
	}

	function destroy() {
		invalidateSearch();
	}

	return {
		filters,
		get loadingRemote() {
			return loadingRemote;
		},
		get loadingMore() {
			return loadingMore;
		},
		get error() {
			return error;
		},
		setError(value: string | null) {
			error = value;
		},
		get searchPending() {
			return searchPending;
		},
		invalidateSearch,
		performSearch,
		debouncedSearch,
		loadMore,
		setSource,
		setQuery,
		setCategory,
		setSort,
		setLocalSort,
		setLocalSource,
		setLocalStatus,
		setLocalOwnership,
		clearFilters,
		resetFilters,
		destroy,
	};
}
