import { SvelteMap } from "svelte/reactivity";
import type { SvelteSet } from "svelte/reactivity";
import { getInstanceModpack } from "#lib/api/modpackApi.js";
import { t } from "#lib/i18n/index.js";
import type { createMarketPagination } from "#lib/state/market/pagination.svelte.js";
import type { MarketFilters } from "#lib/state/market/types.js";
import type { MarketProject } from "#lib/types/market.js";
import type { InstanceDto, ModDto } from "#lib/types/types.js";
import {
	filterLocalItems,
	reconcileLocalProjects,
	sameProjectList,
	sortLocalItems,
} from "#lib/utils/localCatalog.js";
import {
	isPackProtected,
	matchesModOwnership,
} from "#lib/utils/modpackMods.js";

type MarketPagination = ReturnType<typeof createMarketPagination>;

interface LocalIcons {
	sync(projects: MarketProject[]): void;
	request(projects: MarketProject[]): void;
}

interface LocalCatalogDeps {
	instance: InstanceDto;
	isModContent: boolean;
	localLoader: (uuid: string) => Promise<ModDto[]>;
	getFilters: () => MarketFilters;
	pagination: MarketPagination;
	icons: LocalIcons;
	getCheckedFiles: () => SvelteSet<string>;
	getPendingRename: () => { from: string; to: string } | null;
	clearPendingRename: () => void;
	getSelectedId: () => string | null;
	setSelectedId: (id: string) => void;
	getSelectedProject: () => MarketProject | null;
	setError: (error: string | null) => void;
	isDisposed: () => boolean;
}

export function createMarketLocalCatalog({
	instance,
	isModContent,
	localLoader,
	getFilters,
	pagination,
	icons,
	getCheckedFiles,
	getPendingRename,
	clearPendingRename,
	getSelectedId,
	setSelectedId,
	getSelectedProject,
	setError,
	isDisposed,
}: LocalCatalogDeps) {
	let loadingLocal = $state(false);
	let hasModpack = $state(false);
	const localModsById = new SvelteMap<string, ModDto>();
	let rawLocalItems = $state.raw<MarketProject[]>([]);
	const sortedLocalItems = $derived.by(() =>
		sortLocalItems(rawLocalItems, getFilters().localSort),
	);
	let localSearchGen = 0;
	let scanInFlight: Promise<void> | undefined;
	let scanAgain = false;

	function setLocalItems(sorted: MarketProject[], merge = false) {
		let next = sorted;
		if (merge && pagination.items.length > 0) {
			const updated: MarketProject[] = [];
			const newByFilename = new SvelteMap<string, MarketProject>();
			for (const item of sorted) {
				const key = item.installed?.filename ?? item.id;
				newByFilename.set(key, item);
			}
			for (const item of pagination.items) {
				const key = item.installed?.filename ?? item.id;
				const replacement = newByFilename.get(key);
				if (replacement) {
					updated.push(replacement);
					newByFilename.delete(key);
				}
			}
			for (const item of newByFilename.values()) {
				updated.push(item);
			}
			next = updated;
		}
		if (!sameProjectList(pagination.items, next)) pagination.items = next;
		pagination.total = sorted.length;
		pagination.hasMore = false;
	}

	function applyLocalFilters(merge = false) {
		const filters = getFilters();
		if (filters.source !== "local") return;
		let filtered = filterLocalItems(
			sortedLocalItems,
			filters.query.trim().toLowerCase(),
		);
		if (isModContent && hasModpack) {
			filtered = filtered.filter((item) =>
				matchesModOwnership(item.installed, filters.localOwnership),
			);
		}
		if (filters.localSource !== "all") {
			filtered = filtered.filter((m) => m.source === filters.localSource);
		}
		if (isModContent && filters.localStatus !== "all") {
			filtered = filtered.filter(
				(m) =>
					!!m.installed?.enabled ===
					(filters.localStatus === "enabled"),
			);
		}
		setLocalItems(filtered, merge);
	}

	function scanLocalItems(silent = false): Promise<void> {
		if (isDisposed()) return Promise.resolve();
		if (scanInFlight) {
			scanAgain = true;
			localSearchGen++;
			if (!silent) loadingLocal = true;
			return scanInFlight;
		}
		scanInFlight = (async () => {
			do {
				scanAgain = false;
				await runLocalScan(silent);
			} while (scanAgain && !isDisposed());
		})().finally(() => {
			scanInFlight = undefined;
			if (!isDisposed()) loadingLocal = false;
		});
		return scanInFlight;
	}

	async function runLocalScan(silent = false) {
		if (isDisposed()) return;
		if (!silent) {
			loadingLocal = true;
		}
		const gen = ++localSearchGen;
		setError(null);

		try {
			const [localItems, pack] = await Promise.all([
				localLoader(instance.uuid),
				isModContent ? getInstanceModpack(instance.uuid) : null,
			]);
			if (gen !== localSearchGen) return;

			const mapped = reconcileLocalProjects(rawLocalItems, localItems);
			if (gen !== localSearchGen) return;

			hasModpack = pack != null;
			rawLocalItems = mapped;
			icons.sync(mapped);
			// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Temporary scan lookup, never rendered.
			const filenames = new Set(
				localItems
					.filter((item) => !isPackProtected(item))
					.map((item) => item.filename),
			);
			for (const filename of getCheckedFiles()) {
				if (!filenames.has(filename))
					getCheckedFiles().delete(filename);
			}
			// Reconcile against the winning scan, even if enrichment superseded a toggle's scan.
			const pendingLocalRename = getPendingRename();
			if (pendingLocalRename) {
				const { from, to } = pendingLocalRename;
				if (
					getSelectedId() === from &&
					!mapped.some((item) => item.id === from) &&
					mapped.some((item) => item.id === to)
				) {
					setSelectedId(to);
				}
				clearPendingRename();
			}
			localModsById.clear();
			for (const item of mapped) {
				const id = item.installed?.project_id;
				if (id) localModsById.set(id, item.installed!);
			}

			if (getFilters().source === "local") {
				applyLocalFilters(silent);
				const selected = getSelectedProject();
				if (selected) icons.request([selected]);
			} else {
				syncInstalledToItems();
			}
		} catch (e) {
			if (gen === localSearchGen) {
				setError(String(e ?? t("market.browse.localError")));
			}
		} finally {
			if (gen === localSearchGen) {
				loadingLocal = false;
			}
		}
	}

	function syncInstalledToItems() {
		if (getFilters().source === "local") return;
		for (const [start, page] of pagination.pages) {
			const next = page.map((item) => {
				const id = item.modrinthProjectId ?? item.curseforgeProjectId;
				const installed = id ? localModsById.get(id) : undefined;
				return item.installed === installed
					? item
					: { ...item, installed };
			});
			if (!sameProjectList(page, next)) pagination.pages.set(start, next);
		}
		const updated = [...pagination.items];
		for (let i = 0; i < updated.length; i++) {
			const item = updated[i];
			const id = item.modrinthProjectId ?? item.curseforgeProjectId;
			const installed =
				id && localModsById.has(id) ? localModsById.get(id) : undefined;
			if (item.installed !== installed) {
				updated[i] = { ...item, installed };
			}
		}
		if (!sameProjectList(pagination.items, updated))
			pagination.items = updated;
	}

	function reset() {
		hasModpack = false;
		rawLocalItems = [];
		localModsById.clear();
	}

	function destroy() {
		scanAgain = false;
		loadingLocal = false;
		localSearchGen++;
		rawLocalItems = [];
		localModsById.clear();
	}

	return {
		get rawLocalItems() {
			return rawLocalItems;
		},
		get localModsById() {
			return localModsById;
		},
		get hasModpack() {
			return hasModpack;
		},
		get loadingLocal() {
			return loadingLocal;
		},
		scanLocalItems,
		applyLocalFilters,
		reset,
		destroy,
	};
}
