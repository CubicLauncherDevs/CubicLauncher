import type {
	ContentType,
	MarketProject,
	MarketSource,
	MarketVersion,
} from "#lib/types/market.js";
import type {
	CurseForgeProject,
	ModrinthProjectFull,
} from "#lib/types/types.js";
import type { ResolvedDependency } from "#lib/utils/modDependencies.js";
import type { ModOwnership } from "#lib/utils/modpackMods.js";

export type { MarketSource };

export const PAGE_SIZE = 20;
export const MAX_CACHED_PAGES = 15;

export type MarketSort = "auto" | "relevance" | "downloads" | "newest";
export type LocalSort = "name-asc" | "name-desc";
export type LocalSourceFilter = "all" | "modrinth" | "curseforge" | "local";
export type LocalStatusFilter = "all" | "enabled" | "disabled";
export type LocalAction = "enable" | "disable" | "delete";

export interface LocalOperationReport {
	total: number;
	completed: number;
	succeeded: number;
	failures: { filename: string; error: string }[];
}

export interface ModUpdateReport {
	total: number;
	completed: number;
	updated: number;
	current: number;
	skipped: number;
	cancelled: boolean;
	currentFile: string | null;
	phase: "checking" | "updating" | null;
	failures: { filename: string; error: string }[];
}

export const CURSEFORGE_CATEGORY_IDS: Record<string, number> = {
	adventure: 422,
	magic: 419,
	utility: 5191,
	optimization: 6814,
	equipment: 434,
	worldgen: 406,
	food: 436,
	library: 421,
	decoration: 424,
	storage: 420,
};

// CurseForge class IDs for the Minecraft game (gameId 432).
export const CURSEFORGE_CLASS_IDS: Record<ContentType, number> = {
	mods: 6,
	resourcepacks: 12,
	shaderpacks: 6552,
};

export interface MarketFilters {
	source: MarketSource;
	query: string;
	loader: string;
	gameVersion: string;
	category: string | null;
	sort: MarketSort;
	localSort: LocalSort;
	localSource: LocalSourceFilter;
	localStatus: LocalStatusFilter;
	localOwnership: ModOwnership;
}

export interface MarketDetailState {
	fullProject?: ModrinthProjectFull | CurseForgeProject;
	curseforgeDescription?: string;
	versions: MarketVersion[];
	loading: boolean;
	error: string | null;
}

export interface DependencyPrompt {
	project: MarketProject;
	version: MarketVersion;
	dependencies: ResolvedDependency[];
	origin: "quick" | "detail";
	busy: boolean;
	error: string | null;
}
