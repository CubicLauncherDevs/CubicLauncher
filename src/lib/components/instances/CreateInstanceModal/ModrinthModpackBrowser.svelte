<script lang="ts">
	import { onDestroy, onMount } from "svelte";
	import { t } from "#lib/i18n/index.js";
	import {
		searchModrinth,
		getModrinthProjectVersions,
		getModrinthProject,
		getAvailableVersions,
		downloadMrpack,
		installMrpackWithUpstream,
		openUrl,
	} from "#lib/api/cubicApi.js";
	import type {
		ModrinthProject,
		ModrinthVersion,
		MinecraftVersion,
	} from "#lib/types/types.js";
	import MarkdownRenderer from "#lib/components/ui/MarkdownRenderer.svelte";
	import {
		MAX_INSTANCE_NAME_LEN,
		isValidInstanceName,
		sanitizeInstanceName,
	} from "#lib/utils/instanceName.js";
	import { launcherStore, showErrorParsed } from "#lib/state/state.svelte.js";
	import Loading from "#lib/icons/Loading.svelte";
	import ModpackBrowser, {
		type ModpackItem,
		type ModpackFilters,
	} from "./ModpackBrowser.svelte";

	let {
		onInstallStarted,
		onInstallFailed,
	}: {
		onInstallStarted?: (name: string) => void;
		onInstallFailed?: (name: string) => void;
	} = $props();

	const limit = 10;

	const categories = [
		{ value: "adventure", label: "Adventure" },
		{ value: "magic", label: "Magic" },
		{ value: "utility", label: "Utility" },
		{ value: "optimization", label: "Optimization" },
		{ value: "equipment", label: "Equipment" },
		{ value: "worldgen", label: "Worldgen" },
		{ value: "food", label: "Food" },
		{ value: "library", label: "Library" },
		{ value: "decoration", label: "Decoration" },
		{ value: "storage", label: "Storage" },
	];

	let filters = $state<ModpackFilters>({
		sort: "downloads",
		category: null,
		gameVersion: null,
	});
	let gameVersions = $state.raw<MinecraftVersion[]>([]);
	let query = $state("");
	let projects = $state.raw<ModrinthProject[]>([]);
	let items = $state.raw<ModpackItem[]>([]);
	let totalHits = $state(0);
	let searching = $state(false);
	let loadingMore = $state(false);
	let offset = $state(0);
	let selectedItem = $state<ModpackItem | null>(null);
	let selectedPack = $state<ModrinthProject | null>(null);
	let versions = $state.raw<ModrinthVersion[]>([]);
	let selectedVersion = $state<string>("");
	let loadingVersions = $state(false);
	let installing = $state(false);
	let installError = $state<string | null>(null);
	let installStep = $state<string>("");
	let needsCustomName = $state(false);
	let customName = $state("");
	let customNameError = $state<string | null>(null);

	let fullProject = $state<string>("");
	let loadingFullProject = $state(false);

	const existingNames = $derived(
		launcherStore.loadedInstances.map((i) => i.name),
	);

	let searchGen = 0;
	let alive = true;
	let detailRequest: AbortController | undefined;
	let searchRequest: AbortController | undefined;
	onDestroy(() => {
		alive = false;
		searchGen++;
		detailRequest?.abort();
		searchRequest?.abort();
	});

	const versionOptions = $derived(
		versions.map((v) => ({
			value: v.id,
			label:
				v.game_versions.length > 0
					? `${v.version_number} (${v.game_versions[0]})`
					: v.version_number,
		})),
	);

	const readmeBaseUrl = $derived(
		selectedPack?.slug
			? `https://modrinth.com/modpack/${selectedPack.slug}`
			: undefined,
	);

	const gameVersionOptions = $derived(
		gameVersions
			.filter((v) => v.type === "release")
			.map((v) => ({ value: v.id, label: v.id })),
	);

	async function loadGameVersions() {
		try {
			const result = await getAvailableVersions();
			if (alive) gameVersions = result;
		} catch {
			if (alive) gameVersions = [];
		}
	}

	function handleFilterChange() {
		handleBack();
		doSearch(true);
	}

	function projectToItem(pack: ModrinthProject): ModpackItem {
		return {
			id: pack.project_id,
			title: pack.title,
			description: pack.description,
			iconUrl: pack.icon_url,
			downloads: pack.downloads,
			author: pack.author,
		};
	}

	async function doSearch(reset?: boolean) {
		if (!reset && (searching || loadingMore)) return;

		const gen = ++searchGen;
		searchRequest?.abort();
		searchRequest = new AbortController();

		if (reset) {
			searching = true;
		} else {
			loadingMore = true;
		}
		installError = null;
		if (reset) {
			offset = 0;
			projects = [];
			items = [];
			fullProject = "";
		}
		try {
			const result = await searchModrinth(
				query,
				"",
				filters.gameVersion ?? undefined,
				filters.category,
				filters.sort,
				limit,
				reset ? 0 : offset,
				"modpack",
				searchRequest.signal,
			);
			if (gen !== searchGen) return;
			if (result) {
				projects = reset ? result.hits : [...projects, ...result.hits];
				items = projects.map(projectToItem);
				totalHits = result.total_hits;
				offset = reset ? result.limit : offset + result.limit;
			}
		} catch (err) {
			if (alive && gen === searchGen) installError = String(err);
		} finally {
			if (gen === searchGen) {
				searching = false;
				loadingMore = false;
			}
		}
	}

	function handleSearch() {
		handleBack();
		doSearch(true);
	}

	function handleLoadMore() {
		doSearch(false);
	}

	async function handleSelect(item: ModpackItem) {
		handleBack();
		customName = "";
		installError = null;
		selectedItem = item;
		selectedVersion = "";
		loadingVersions = true;
		loadingFullProject = true;
		versions = [];
		fullProject = "";
		selectedPack = projects.find((p) => p.project_id === item.id) ?? null;

		if (!selectedPack) {
			loadingVersions = false;
			loadingFullProject = false;
			return;
		}

		const request = new AbortController();
		detailRequest = request;
		try {
			const [fetchedVersions, projectFull] = await Promise.all([
				getModrinthProjectVersions(
					selectedPack.project_id,
					undefined,
					undefined,
					request.signal,
				),
				getModrinthProject(selectedPack.project_id, request.signal),
			]);
			if (!alive || request.signal.aborted) return;
			versions = fetchedVersions;
			if (versions.length > 0) {
				selectedVersion = versions[0].id;
			}
			fullProject = projectFull?.body ?? "";
		} catch (err) {
			if (alive && !request.signal.aborted) installError = String(err);
		} finally {
			if (alive && !request.signal.aborted) {
				loadingVersions = false;
				loadingFullProject = false;
			}
		}
	}

	function handleBack() {
		detailRequest?.abort();
		detailRequest = undefined;
		loadingVersions = false;
		loadingFullProject = false;
		handleCancelCustomName();
		selectedItem = null;
		selectedPack = null;
		versions = [];
		selectedVersion = "";
		fullProject = "";
	}

	function isNameTaken(name: string): boolean {
		return existingNames.includes(name.trim());
	}

	function handleInstall() {
		if (!selectedPack || !selectedVersion || loadingVersions || installing)
			return;

		if (!customName)
			customName = sanitizeInstanceName(
				selectedPack.title,
				t("createInstance.importedName"),
			);
		customNameError = isNameTaken(customName)
			? t("createInstance.nameExists")
			: null;
		needsCustomName = true;
		installError = null;
	}

	async function doInstall(name: string) {
		if (!selectedPack || !selectedVersion || loadingVersions || installing)
			return;
		installing = true;
		installError = null;
		const pack = selectedPack;
		const versionId = selectedVersion;
		onInstallStarted?.(name);
		try {
			const ver = versions.find((v) => v.id === versionId);
			if (!ver) throw new Error("Version not found");
			const primaryFile =
				ver.files.find((f) => f.primary) ?? ver.files[0];
			if (!primaryFile) throw new Error("No file found in version");

			installStep = t("createInstance.downloadingModpack");
			const mrpackPath = await downloadMrpack(primaryFile.url, versionId);
			if (!mrpackPath) throw new Error("Failed to download modpack");

			const result = await installMrpackWithUpstream(
				mrpackPath,
				name,
				pack.project_id,
				versionId,
				pack.icon_url ?? undefined,
				undefined,
				(err) => {
					installError = String(err);
				},
			);
			if (!result && !installError) {
				installError = "Failed to install modpack";
			}
		} catch (e) {
			installError = String(e);
			showErrorParsed(e);
		} finally {
			installing = false;
			installStep = "";
			if (installError) onInstallFailed?.(name);
		}
	}

	function handleConfirmCustomName() {
		if (!needsCustomName || installing || loadingVersions) return;
		const trimmed = customName.trim();
		if (!trimmed) {
			customNameError = t("createInstance.emptyNameErr");
			return;
		}
		if (trimmed.length > MAX_INSTANCE_NAME_LEN) {
			customNameError = t("createInstance.nameTooLong");
			return;
		}
		if (!isValidInstanceName(trimmed)) {
			customNameError = t("createInstance.nameInvalidChars");
			return;
		}
		if (isNameTaken(trimmed)) {
			customNameError = t("createInstance.nameExists");
			return;
		}
		customNameError = null;
		doInstall(trimmed);
	}

	function handleCancelCustomName() {
		needsCustomName = false;
		customNameError = null;
	}

	onMount(() => {
		void loadGameVersions();
		void doSearch(true);
	});
</script>

<ModpackBrowser
	bind:query
	{items}
	{totalHits}
	{searching}
	{loadingMore}
	bind:selectedItem
	{versionOptions}
	bind:selectedVersion
	{loadingVersions}
	{installing}
	{installError}
	{installStep}
	{needsCustomName}
	bind:customName
	bind:customNameError
	bind:filters
	categoryOptions={categories}
	{gameVersionOptions}
	searchPlaceholder={t("createInstance.modpackSearchPlaceholder")}
	emptySearchingText={t("createInstance.searchingModpacks")}
	emptyNoResultsText={t("createInstance.noModpacksFound")}
	onSearch={handleSearch}
	onLoadMore={handleLoadMore}
	onFilterChange={handleFilterChange}
	onSelect={handleSelect}
	onBack={handleBack}
	onInstall={handleInstall}
	onConfirmCustomName={handleConfirmCustomName}
	onCancelCustomName={handleCancelCustomName}
>
	{#snippet detailExtra(_item)}
		{#if loadingFullProject}
			<div class="readme-loading">
				<Loading />
			</div>
		{:else if fullProject}
			<div class="detail-readme">
				<div class="readme-content">
					<MarkdownRenderer
						source={fullProject}
						baseUrl={readmeBaseUrl}
						class="markdown-body"
						onLinkClick={openUrl}
					/>
				</div>
			</div>
		{/if}
	{/snippet}
</ModpackBrowser>

<style>
	.readme-loading {
		display: flex;
		align-items: center;
		justify-content: center;
		padding: 30px;
	}

	.detail-readme {
		display: flex;
		flex-direction: column;
		gap: 8px;
	}

	.readme-content {
		font-size: 0.78rem;
		line-height: 1.5;
		color: var(--text-primary);
	}
</style>
