<script lang="ts">
	import type MarketComponent from "../Market/Market.svelte";
	import { InstState, type InstanceDto } from "#lib/types/types.js";
	import { launchInstance } from "#lib/api/cubicApi.js";
	import { t } from "#lib/i18n/index.js";
	import { launcherStore, showError } from "#lib/state/state.svelte.js";
	import { lazyComponent } from "#lib/utils/lazyComponent.svelte.js";
	import { fade } from "svelte/transition";
	import { killInst } from "#lib/api/launcherService.js";
	import { isVersionDownloading } from "#lib/state/downloadQueueState.svelte.js";
	import {
		downloads,
		getOverallPct,
	} from "#lib/state/downloadQueueState.svelte.js";
	import InstanceHeader from "./InstanceHeader.svelte";
	import InstanceModpack from "./InstanceModpack.svelte";
	import ResourcesIcon from "#lib/icons/ResourcesIcon.svelte";
	import ImageIcon from "#lib/icons/ImageIcon.svelte";
	import ShadersIcon from "#lib/icons/ShadersIcon.svelte";
	import ChevronRightIcon from "#lib/icons/ChevronRightIcon.svelte";
	import WorldIcon from "#lib/icons/WorldIcon.svelte";
	import Icon from "#lib/icons/Icon.svelte";
	import ListSkeleton from "#lib/components/ui/ListSkeleton.svelte";
	import PanelSkeleton from "#lib/components/ui/PanelSkeleton.svelte";
	import MarketCatalogSkeleton from "#lib/components/market/MarketCatalogSkeleton.svelte";
	import { provideScopedMedia } from "#lib/state/scopedMedia.js";

	let { selectedInstance }: { selectedInstance: InstanceDto } = $props();
	provideScopedMedia();
	// The store entry is the live copy; the prop can be a snapshot taken before
	// a launch (stale status, playtime and icon).
	const instance = $derived(
		launcherStore.loadedInstances.find(
			(i) => i.uuid === selectedInstance.uuid,
		) ?? selectedInstance,
	);
	let activeSection = $state("detalles");
	let tabContentEl: HTMLDivElement | undefined = $state();

	$effect.pre(() => {
		if (activeSection === "detalles" && tabContentEl) {
			tabContentEl.scrollTop = 0;
		}
	});
	let bannerState = $derived.by(() => {
		if (instance.status === InstState.Started) return "Started";
		if (instance.status === InstState.Off) return "Idle";
		if (instance.status === InstState.Error) return "Error";
		if (instance.status === InstState.Starting) return "Starting";
		return "Idle";
	});
	const loaderLower = $derived(instance.loader.toLowerCase());
	// Disable Market (mods browser) for Vanilla and OptiFine; allow for others.
	const supportsMods = $derived(
		loaderLower !== "vanilla" && loaderLower !== "optifine",
	);
	// Shaders/resources are allowed for all non-Vanilla loaders, including OptiFine.
	const supportsShaders = $derived(loaderLower !== "vanilla");
	const modpackDownloadId = $derived(`modpack-${instance.uuid}`);
	const downloadKind = $derived(
		isVersionDownloading(modpackDownloadId)
			? "mods"
			: isVersionDownloading(instance.version)
				? "version"
				: null,
	);
	const downloadProgress = $derived.by(() => {
		const item = downloads.get(
			downloadKind === "mods" ? modpackDownloadId : instance.version,
		);
		return item ? Math.min(100, Math.max(0, getOverallPct(item))) : 0;
	});

	$effect(() => {
		if (activeSection === "market" && !supportsMods) {
			activeSection = "detalles";
		}
		if (activeSection === "shaderpacks" && !supportsShaders) {
			activeSection = "detalles";
		}
	});

	const marketContentType = $derived(
		activeSection === "market"
			? "mods"
			: activeSection === "resources"
				? "resourcepacks"
				: activeSection === "shaderpacks"
					? "shaderpacks"
					: null,
	);

	function handlePanelError(error: unknown) {
		activeSection = "detalles";
		showError(t("errors.title"), String(error));
	}

	const worldsPanel = lazyComponent(
		() => import("../WorldsTab.svelte"),
		() => activeSection === "worlds",
		handlePanelError,
	);
	const WorldsTab = $derived(worldsPanel.component);

	const serversPanel = lazyComponent(
		() => import("../ServersTab.svelte"),
		() => activeSection === "servers",
		handlePanelError,
	);
	const ServersTab = $derived(serversPanel.component);

	const screenshotsPanel = lazyComponent(
		() => import("../ScreenshotsTab.svelte"),
		() => activeSection === "screenshots",
		handlePanelError,
	);
	const ScreenshotsTab = $derived(screenshotsPanel.component);

	// Lazily loaded panels keep their loaded module across instances, but a new
	// callback per instance would remount every view on each sidebar click.
	let marketComponent = $state.raw<typeof MarketComponent | null>(null);
	let marketRequested = false;
	const Market = $derived.by(() => {
		if (!marketRequested && marketContentType !== null) {
			marketRequested = true;
			void import("../Market/Market.svelte").then(
				(module) => {
					marketComponent = module.default;
				},
				(error: unknown) => {
					marketRequested = false;
					handlePanelError(error);
				},
			);
		}
		return marketComponent;
	});

	const diagnosticsPanel = lazyComponent(
		() => import("./InstanceDiagnostics.svelte"),
		() => activeSection === "diagnostics",
		handlePanelError,
	);
	const InstanceDiagnostics = $derived(diagnosticsPanel.component);

	function openMods() {
		activeSection = supportsMods ? "market" : "screenshots";
	}

	function openWorlds() {
		activeSection = "worlds";
	}

	function handlePlay() {
		if (bannerState === "Started") {
			killInst(instance.uuid);
		} else if (!downloadKind) {
			launchInstance(instance);
		}
	}
</script>

<div class="instance-view">
	<InstanceHeader
		{instance}
		{bannerState}
		{downloadKind}
		{downloadProgress}
		bind:activeSection
		onPlay={handlePlay}
	>
		{#snippet modpack()}
			{#key instance.uuid}
				<InstanceModpack
					id={instance.uuid}
					busy={bannerState === "Started" ||
						bannerState === "Starting" ||
						!!downloadKind}
				/>
			{/key}
		{/snippet}
	</InstanceHeader>

	<div
		class="tab-content"
		class:gallery={activeSection === "screenshots"}
		bind:this={tabContentEl}
	>
		{#if activeSection === "detalles"}
			<div class="details-section" in:fade={{ duration: 400 }}>
				<div class="nav-card">
					<span class="nav-card-header">
						<span class="nav-card-title"
							>{t("instanceView.tabs.details")}</span
						>
					</span>
					<div class="nav-items">
						{#if supportsMods}
							<button
								type="button"
								class="nav-item priority"
								onclick={() => (activeSection = "market")}
							>
								<span class="nav-icon"
									><Icon
										name="instance:market"
										fallbackName="instance:grid"
										size={18}
									/></span
								>
								<span class="nav-label"
									>{t("instanceView.tabs.market")}</span
								>
								<span class="nav-chevron"
									><ChevronRightIcon size={14} /></span
								>
							</button>
						{/if}
						<button
							type="button"
							class="nav-item priority"
							onclick={() => (activeSection = "resources")}
						>
							<span class="nav-icon"
								><ResourcesIcon size={18} /></span
							>
							<span class="nav-label"
								>{t("instanceView.tabs.resources")}</span
							>
							<span class="nav-chevron"
								><ChevronRightIcon size={14} /></span
							>
						</button>
						{#if supportsShaders}
							<button
								type="button"
								class="nav-item secondary"
								onclick={() => (activeSection = "shaderpacks")}
							>
								<span class="nav-icon"
									><ShadersIcon size={18} /></span
								>
								<span class="nav-label"
									>{t("instanceView.tabs.shaderpacks")}</span
								>
								<span class="nav-chevron"
									><ChevronRightIcon size={14} /></span
								>
							</button>
						{/if}
						<div class="nav-divider" role="separator"></div>
						<button
							type="button"
							class="nav-item"
							onclick={() => (activeSection = "worlds")}
						>
							<span class="nav-icon"><WorldIcon size={18} /></span
							>
							<span class="nav-label">{t("worlds.title")}</span>
							<span class="nav-chevron"
								><ChevronRightIcon size={14} /></span
							>
						</button>
						<button
							type="button"
							class="nav-item"
							onclick={() => (activeSection = "servers")}
						>
							<span class="nav-icon"
								><Icon
									name="instance:multiplayer"
									fallbackName="instance:servers"
									size={18}
								/></span
							>
							<span class="nav-label">{t("servers.title")}</span>
							<span class="nav-chevron"
								><ChevronRightIcon size={14} /></span
							>
						</button>
						<button
							type="button"
							class="nav-item"
							onclick={() => (activeSection = "screenshots")}
						>
							<span class="nav-icon"><ImageIcon size={18} /></span
							>
							<span class="nav-label"
								>{t("instanceView.tabs.screenshots")}</span
							>
							<span class="nav-chevron"
								><ChevronRightIcon size={14} /></span
							>
						</button>
						<button
							type="button"
							class="nav-item"
							onclick={() => (activeSection = "diagnostics")}
						>
							<span class="nav-icon"
								><Icon
									name="instance:check-square"
									fallbackName="instance:grid"
									size={18}
								/></span
							>
							<span class="nav-label"
								>{t("diagnostics.title")}</span
							>
							<span class="nav-chevron"
								><ChevronRightIcon size={14} /></span
							>
						</button>
					</div>
				</div>
			</div>
		{:else}
			<div class="subview-section" in:fade={{ duration: 400 }}>
				{#if marketContentType}
					{#key `${instance.uuid}:${marketContentType}`}
						{#if Market}
							<Market
								{instance}
								contentType={marketContentType}
							/>
						{:else}
							<div class="fallback-panel">
								<MarketCatalogSkeleton />
							</div>
						{/if}
					{/key}
				{:else if activeSection === "worlds"}
					{#key instance.uuid}
						{#if WorldsTab}<WorldsTab {instance} />{:else}
							<div class="fallback-panel">
								<ListSkeleton
									rows={6}
									label={t("worlds.loading")}
									actionCount={8}
								/>
							</div>
						{/if}
					{/key}
				{:else if activeSection === "servers"}
					{#key instance.uuid}
						{#if ServersTab}<ServersTab {instance} />{:else}
							<div class="fallback-panel">
								<ListSkeleton
									rows={6}
									label={t("servers.loading")}
									actionCount={5}
									wideFirstAction
								/>
							</div>
						{/if}
					{/key}
				{:else if activeSection === "diagnostics"}
					{#key instance.uuid}
						{#if InstanceDiagnostics}
							<InstanceDiagnostics
								{instance}
								active={activeSection === "diagnostics"}
								onopenmods={openMods}
								onopenworlds={openWorlds}
							/>
						{:else}
							<div class="fallback-panel">
								<ListSkeleton
									rows={4}
									label={t("diagnostics.loading")}
								/>
							</div>
						{/if}
					{/key}
				{:else if activeSection === "screenshots"}
					{#if ScreenshotsTab}
						<ScreenshotsTab {instance} />
					{:else}
						<div class="fallback-panel">
							<PanelSkeleton
								variant="tiles"
								rows={9}
								label={t("common.loading")}
							/>
						</div>
					{/if}
				{/if}
			</div>
		{/if}
	</div>
</div>

<style>
	.instance-view {
		position: relative;
		display: flex;
		flex-direction: column;
		flex: 1;
		min-height: 0;
	}

	.tab-content {
		flex: 1;
		padding: 24px;
		overflow-y: auto;
		scrollbar-gutter: stable;
		position: relative;
	}

	.tab-content.gallery {
		display: flex;
		flex-direction: column;
		min-height: 0;
		overflow: hidden;
	}
	.gallery .subview-section {
		display: flex;
		flex: 1;
		min-height: 0;
	}

	.fallback-panel {
		flex: 1;
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}

	.nav-card {
		position: absolute;
		bottom: 24px;
		left: 24px;
		width: 340px;
		max-width: calc(100% - 48px);
		border-radius: var(--border-radius);
		background: var(--bg-card);
		border: 1px solid var(--border);
		overflow: hidden;
		transition: box-shadow 0.6s cubic-bezier(0.25, 0.1, 0.25, 1);
	}

	.nav-card:hover {
		box-shadow: var(--shadow-lg);
	}

	.nav-card-header {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 9px 14px;
		color: var(--text-tertiary);
		font-family: inherit;
		font-size: 0.72rem;
		font-weight: 600;
		letter-spacing: 0.3px;
		text-transform: uppercase;
		user-select: none;
	}

	.nav-card-title {
		flex: 1;
	}

	.nav-items {
		overflow: hidden;
		max-height: 82px;
		transition: max-height 0.6s cubic-bezier(0.25, 0.1, 0.25, 1);
	}

	.nav-card:hover .nav-items,
	.nav-card:focus-within .nav-items {
		max-height: 360px;
	}

	.nav-item {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 40px;
		padding: 10px 14px;
		background: transparent;
		border: none;
		color: var(--text-secondary);
		font-family: inherit;
		font-size: 0.82rem;
		font-weight: 600;
		cursor: pointer;
		transition:
			background 0.12s ease,
			color 0.12s ease;
		text-align: left;
		width: 100%;
	}

	.nav-divider {
		height: 1px;
		margin: 6px 14px;
		background: var(--border);
	}

	.nav-item:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}

	.nav-item:hover {
		background: color-mix(
			in srgb,
			var(--bg-sidebar) 100%,
			var(--text-primary) 2%
		);
		color: var(--text-primary);
	}

	.nav-icon {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 20px;
		height: 20px;
		flex-shrink: 0;
		opacity: 0.7;
	}

	.nav-item:hover .nav-icon {
		opacity: 1;
	}

	.nav-label {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.nav-chevron {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 16px;
		height: 20px;
		flex-shrink: 0;
		opacity: 0.4;
		transition:
			transform 0.15s ease,
			opacity 0.15s ease;
	}

	.nav-item:hover .nav-chevron {
		opacity: 0.8;
		transform: translateX(2px);
	}

	@media (max-width: 700px) {
		.tab-content {
			padding: 16px;
		}
		.nav-card {
			bottom: 16px;
			left: 16px;
			max-width: calc(100% - 32px);
		}
	}

	@media (max-width: 400px) {
		.tab-content {
			padding: 12px;
		}
		.nav-card {
			bottom: 12px;
			left: 12px;
			max-width: calc(100% - 24px);
		}
	}
</style>
