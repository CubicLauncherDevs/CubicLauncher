<script lang="ts">
	import { tick, type Component } from "svelte";
	import { deleteInst, getActiveUser } from "#lib/api/launcherService.js";
	import { pinInstance } from "#lib/api/cubicApi.js";
	import { launcherStore, showError } from "#lib/state/state.svelte.js";
	import { fetchAvatarSrc } from "#lib/state/avatarCache.svelte.js";
	import type { InstanceDto } from "#lib/types/types.js";
	import { t } from "#lib/i18n/index.js";
	import Icon from "#lib/icons/Icon.svelte";
	import CollapsibleSection from "#lib/components/settings/CollapsibleSection.svelte";
	import DownloadQueue from "../DownloadQueue/DownloadQueue.svelte";
	import VirtualList from "#lib/components/layout/VirtualList.svelte";
	import InstanceItem from "./InstanceItem.svelte";
	import UserProfile from "./UserProfile.svelte";
	import DeleteInstanceModal from "./DeleteInstanceModal.svelte";

	interface Props {
		selectedInstance: InstanceDto | null;
		onopenquickmenu?: () => void;
		onopenprofileview?: () => void;
		onopeneditinstance: (instance: InstanceDto) => void;
		onopencreateinstance?: () => void;
		onopenversiondownloader?: () => void;
		onselectinstance?: () => void;
	}

	let {
		selectedInstance = $bindable(),
		onopenquickmenu,
		onopenprofileview,
		onopeneditinstance,
		onopencreateinstance,
		onopenversiondownloader,
		onselectinstance,
	}: Props = $props();

	type SidebarContextMenuProps = {
		onedit: (instance: InstanceDto) => void;
		ondelete: (instance: InstanceDto) => void;
		onpin: (instance: InstanceDto, pinned: boolean) => Promise<void>;
	};

	type SidebarContextMenuExports = {
		openContextMenu: (e: MouseEvent) => Promise<void>;
	};

	let showDeleteModal = $state(false);
	let instanceToActOn = $state<InstanceDto | null>(null);
	let deleteActionId = $state("");
	let ctxMenu = $state<SidebarContextMenuExports | undefined>();
	let ContextMenuComponent = $state.raw<Component<
		SidebarContextMenuProps,
		SidebarContextMenuExports
	> | null>(null);
	let contextMenuPromise: Promise<void> | null = null;

	async function loadContextMenu(): Promise<boolean> {
		if (ContextMenuComponent) return true;
		contextMenuPromise ??= import("./SidebarContextMenu.svelte")
			.then((module) => {
				ContextMenuComponent = module.default;
			})
			.catch((error) => {
				contextMenuPromise = null;
				throw error;
			});
		try {
			await contextMenuPromise;
			await tick();
			return true;
		} catch (error) {
			showError(t("errors.title"), String(error));
			return false;
		}
	}

	async function openContextMenu(e: MouseEvent) {
		e.preventDefault();
		if (await loadContextMenu()) await ctxMenu?.openContextMenu(e);
	}

	// `getActiveUser` only returns the settings entry as is; deriving over the
	// function would produce a new snapshot on every render pass.
	let activeUser = $derived.by(() => getActiveUser());
	let username = $derived(activeUser?.username ?? "Steve");
	let isPremium = $derived(activeUser?.user_type === "Microsoft");
	let isYggdrasil = $derived(activeUser?.user_type === "Yggdrasil");
	let userTypeLabel = $derived(
		isPremium
			? t("userMenu.premium")
			: isYggdrasil
				? t("userMenu.authInjector")
				: t("userMenu.offline"),
	);

	let avatarUrl = $state<string | null>(null);

	$effect(() => {
		const user = activeUser;
		if (!user) {
			avatarUrl = "";
			return;
		}

		let cancelled = false;
		avatarUrl = null;
		fetchAvatarSrc(user.uuid, user.user_type).then((url) => {
			if (!cancelled) avatarUrl = url;
		});

		return () => {
			cancelled = true;
		};
	});

	function openDeleteModal(instance: InstanceDto) {
		instanceToActOn = instance;
		// Estable mientras el modal está abierto: el backend deduplica por este ID.
		deleteActionId = crypto.randomUUID();
		showDeleteModal = true;
	}

	async function handleDelete() {
		if (!instanceToActOn) return;
		const ok = await deleteInst(instanceToActOn.uuid, deleteActionId);
		if (ok && selectedInstance?.uuid === instanceToActOn.uuid) {
			selectedInstance = null;
		}
		showDeleteModal = false;
	}

	function selectInstance(instance: InstanceDto) {
		selectedInstance =
			selectedInstance?.uuid === instance.uuid ? null : instance;
		onselectinstance?.();
	}
</script>

<aside class="sidebar" data-part="sidebar-panel">
	<div
		class="sidebar-header"
		data-tutorial="sidebar-header"
		data-part="sidebar-header"
	>
		<h1 class="sidebar-title">CUBICLAUNCHER</h1>
	</div>

	<div class="sidebar-content" data-part="sidebar-content">
		<div
			class="instances-section"
			role="region"
			aria-label={t("sidebar.yourInstances")}
			aria-busy={launcherStore.instancesLoading}
			oncontextmenu={(e) => void openContextMenu(e)}
		>
			<span class="section-label">{t("sidebar.yourInstances")}</span>
			<div class="instance-list" data-tutorial="instance-list">
				{#if launcherStore.instancesLoading && launcherStore.loadedInstances.length === 0}
					<div
						class="instance-skeleton sk-delayed"
						aria-hidden="true"
					>
						{#each { length: 6 } as _, index (index)}
							<div class="instance-skeleton-row">
								<span
									class="sk-block instance-skeleton-icon"
									style="width: 24px; height: 24px;"
								></span>
								<div class="sk-stack instance-skeleton-text">
									<span class="sk-block sk-line"></span>
									<span class="sk-block sk-line sk-line-sm"
									></span>
								</div>
							</div>
						{/each}
					</div>
					<span class="sk-sr-only" role="status"
						>{t("common.loading")}</span
					>
				{:else if launcherStore.loadedInstances.length === 0}
					<div class="empty-instances">
						{t("sidebar.noInstances")}
					</div>
				{:else}
					<VirtualList
						items={launcherStore.loadedInstances}
						itemHeight={52}
						itemHeightVar="--sidebar-row-height"
						keyFn={(i) => i.uuid}
					>
						{#snippet children(instance)}
							<InstanceItem
								{instance}
								selected={selectedInstance?.uuid ===
									instance.uuid}
								onselect={() => selectInstance(instance)}
								onedit={() => onopeneditinstance?.(instance)}
								ondelete={() => openDeleteModal(instance)}
							/>
						{/snippet}
					</VirtualList>
				{/if}
			</div>
		</div>
	</div>

	<div class="sidebar-sections" data-part="sidebar-sections">
		<DownloadQueue />

		<div class="section-full">
			<CollapsibleSection
				title={t("sidebar.tools")}
				iconName="nav:sliders"
				storageKey="sidebar-tools"
			>
				<div class="tools-group" data-tutorial="tools-group">
					<button
						type="button"
						class="tools-btn"
						onclick={onopencreateinstance}
						data-tutorial="create-instance"
					>
						<Icon name="nav:create" size={14} />
						{t("sidebar.createInstance")}
					</button>
					<button
						type="button"
						class="tools-btn"
						onclick={onopenversiondownloader}
						data-tutorial="download-versions"
					>
						<Icon name="ui:download" size={14} />
						{t("sidebar.downloadVersions")}
					</button>
					<button
						type="button"
						class="tools-btn"
						onclick={onopenquickmenu}
						data-tutorial="settings"
					>
						<Icon name="nav:settings" size={14} />
						{t("sidebar.settings")}
					</button>
				</div>
			</CollapsibleSection>
		</div>

		<div data-tutorial="user-profile">
			<UserProfile
				{username}
				{avatarUrl}
				{isPremium}
				{userTypeLabel}
				onclick={() => onopenprofileview?.()}
			/>
		</div>
	</div>
</aside>

<DeleteInstanceModal
	bind:open={showDeleteModal}
	instanceName={instanceToActOn?.name ?? ""}
	onconfirm={handleDelete}
/>

{#if ContextMenuComponent}
	<ContextMenuComponent
		bind:this={ctxMenu}
		onedit={(instance) => onopeneditinstance?.(instance)}
		ondelete={(instance) => openDeleteModal(instance)}
		onpin={async (instance, pinned) =>
			await pinInstance(instance.uuid, pinned)}
	/>
{/if}

<style>
	.sidebar-title {
		font-size: var(--sidebar-title-size, 0.9rem);
		font-weight: var(--font-weight-bold);
	}

	.sidebar {
		width: var(--sidebar-width);
		flex-shrink: 0;
		background: var(--bg-sidebar-gradient, var(--bg-sidebar));
		display: flex;
		flex-direction: column;
		padding: var(--sidebar-padding-top, 14px) var(--sidebar-padding-x, 12px)
			0;
		z-index: 10;
		user-select: none;
		position: relative;
	}

	.sidebar-header {
		padding-bottom: 10px;
		margin-bottom: 6px;
		border-bottom: 1px solid var(--border);
		display: flex;
		align-items: center;
		justify-content: space-between;
	}

	.sidebar-header h1 {
		font-size: 0.65rem;
		font-weight: 700;
		letter-spacing: 2px;
		text-transform: uppercase;
		color: var(--text-secondary);
	}

	.section-label {
		font-size: 0.65rem;
		font-weight: 700;
		color: var(--text-secondary);
		text-transform: uppercase;
		letter-spacing: 1.5px;
		margin-bottom: 6px;
		display: block;
	}

	.sidebar-content {
		flex: 1;
		overflow: hidden;
		min-height: 0;
		padding: 4px 0;
		display: flex;
		flex-direction: column;
	}

	.instances-section {
		flex: 1;
		display: flex;
		flex-direction: column;
		min-height: 0;
	}

	.empty-instances {
		padding: 10px;
		font-size: 0.8rem;
		color: var(--text-muted);
		text-align: center;
		border: 1px dashed var(--border);
		border-radius: var(--border-radius);
		margin-top: 4px;
		flex: 1;
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.instance-list {
		flex: 1;
		min-height: 0;
		display: flex;
		flex-direction: column;
		padding: 2px;
		overflow: hidden;
	}

	.instance-skeleton {
		display: flex;
		flex-direction: column;
		gap: 8px;
		padding: 2px;
	}

	.instance-skeleton-row {
		display: flex;
		align-items: center;
		gap: 12px;
		height: calc(
			var(--sidebar-row-height, 52px) - var(--sidebar-row-gap, 8px)
		);
		flex-shrink: 0;
	}

	.instance-skeleton-icon {
		margin-left: 12px;
		border-radius: var(--border-radius-sm);
	}

	.instance-skeleton-text {
		flex: 1;
		padding-right: 10px;
	}

	.sidebar-sections {
		border: 1px solid var(--border-color);
		border-radius: var(--border-radius-sm);
		overflow: hidden;
		width: calc(100% + 2 * var(--sidebar-padding-x, 12px));
		margin-left: calc(-1 * var(--sidebar-padding-x, 12px));
		margin-right: calc(-1 * var(--sidebar-padding-x, 12px));
	}

	.sidebar-sections .section-full {
		margin: 0;
		width: auto;
	}

	.sidebar-sections .section-full :global(.cs-root) {
		background: transparent;
		border: none;
		border-bottom: 1px solid var(--border);
	}

	:global(.tools-group) {
		display: flex;
		flex-direction: column;
		gap: 4px;
		width: 100%;
	}

	.tools-btn {
		background: transparent;
		border: 1px solid var(--border);
		color: var(--text-secondary);
		padding: 5px 8px;
		border-radius: var(--border-radius-sm);
		font-size: 0.7rem;
		font-weight: 500;
		cursor: pointer;
		display: flex;
		align-items: center;
		gap: 6px;
		width: 100%;
		transition:
			background 0.15s ease,
			color 0.15s ease;
	}

	.tools-btn:hover {
		background: var(--bg-item-active);
		color: var(--text-primary);
	}

	.tools-btn :global(.icon-svg) {
		flex-shrink: 0;
	}
</style>
