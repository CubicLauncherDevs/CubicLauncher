<script lang="ts">
	import { t } from "#lib/i18n/index.js";
	import { exportInstanceZip, openInstanceDir } from "#lib/api/cubicApi.js";
	import {
		launcherStore,
		removeNotification,
		showErrorParsed,
		showInfo,
		showSuccess,
	} from "#lib/state/state.svelte.js";
	import type { InstanceDto } from "#lib/types/types.js";
	import type { ContextMenuItem } from "#lib/components/layout/ContextMenu.svelte";
	import type ContextMenuComponent from "#lib/components/layout/ContextMenu.svelte";
	import { save } from "@tauri-apps/plugin-dialog";
	import { lazyComponent } from "#lib/utils/lazyComponent.svelte.js";

	type ContextMenuConstructor = typeof ContextMenuComponent;

	interface Props {
		onedit: (instance: InstanceDto) => void;
		ondelete: (instance: InstanceDto) => void;
		onpin: (instance: InstanceDto, pinned: boolean) => Promise<void>;
	}

	let { onedit, ondelete, onpin }: Props = $props();

	let ctxOpen = $state(false);
	let ctxX = $state(0);
	let ctxY = $state(0);
	let ctxItems = $state<ContextMenuItem[]>([]);
	let MenuComponent = $state<ContextMenuConstructor | null>(null);
	let loadPromise: Promise<void> | null = null;
	let mrpackOpen = $state(false);
	let mrpackInstanceId = $state("");
	let shortcutOpen = $state(false);
	let shortcutInstance = $state<InstanceDto | null>(null);

	const mrpackPanel = lazyComponent(
		() => import("./MrpackExportModal.svelte"),
		() => mrpackOpen,
		(error) => {
			mrpackOpen = false;
			showErrorParsed(error);
		},
	);
	const MrpackExportModal = $derived(mrpackPanel.component);
	const shortcutPanel = lazyComponent(
		() => import("./ShortcutModal.svelte"),
		() => shortcutOpen && shortcutInstance !== null,
		(error) => {
			shortcutOpen = false;
			showErrorParsed(error);
		},
	);
	const ShortcutModal = $derived(shortcutPanel.component);

	function preloadModals() {
		void import("./MrpackExportModal.svelte").catch(() => {});
		void import("./ShortcutModal.svelte").catch(() => {});
	}

	async function loadMenuComponent() {
		if (MenuComponent) return;
		if (loadPromise) {
			await loadPromise;
			return;
		}

		loadPromise = import("#lib/components/layout/ContextMenu.svelte").then(
			(mod) => {
				MenuComponent = mod.default;
			},
		);
		await loadPromise;
	}

	async function handleExport(instance: InstanceDto) {
		try {
			const dest = await save({
				defaultPath: `${instance.name}.zip`,
				filters: [{ name: "ZIP", extensions: ["zip"] }],
			});
			if (!dest) return;

			const notificationId = showInfo(
				t("notifications.exportingTitle"),
				t("notifications.exportingMessage", { name: instance.name }),
			);

			const path = await exportInstanceZip(instance.uuid, dest);
			removeNotification(notificationId);

			if (path) {
				showSuccess(
					t("notifications.exportTitle"),
					t("notifications.exportSuccess", { path }),
				);
			}
		} catch (err) {
			showErrorParsed(err);
		}
	}

	function buildInstanceMenu(instance: InstanceDto): ContextMenuItem[] {
		return [
			{
				label: instance.pinned ? t("sidebar.unpin") : t("sidebar.pin"),
				iconName: "ui:pin",
				action: async () => {
					const previousPinned = instance.pinned;
					const newPinned = !previousPinned;
					instance.pinned = newPinned;
					try {
						await onpin(instance, newPinned);
					} catch {
						instance.pinned = previousPinned;
					}
				},
			},
			{
				label: t("sidebar.edit"),
				iconName: "nav:edit",
				action: () => onedit(instance),
			},
			{
				label: t("sidebar.openFolder"),
				iconName: "instance:folder",
				action: () => openInstanceDir(instance.uuid),
			},
			{
				label: t("sidebar.createShortcut"),
				iconName: "instance:external-link",
				action: () => {
					shortcutInstance = instance;
					shortcutOpen = true;
				},
			},
			{
				label: t("sidebar.export"),
				iconName: "ui:download",
				action: () => void handleExport(instance),
			},
			{
				label: t("mrpackExport.title"),
				iconName: "ui:download",
				action: () => {
					mrpackInstanceId = instance.uuid;
					mrpackOpen = true;
				},
			},
			{ separator: true, label: "" },
			{
				label: t("sidebar.delete"),
				iconName: "ui:trash",
				variant: "danger",
				action: () => ondelete(instance),
			},
		];
	}

	export async function openContextMenu(e: MouseEvent) {
		const target = e.target as HTMLElement;
		const instanceEl = target.closest<HTMLElement>("[data-instance-uuid]");

		if (!instanceEl) return;

		const uuid = instanceEl.dataset.instanceUuid;
		const instance = launcherStore.loadedInstances.find(
			(i) => i.uuid === uuid,
		);
		if (!instance) return;

		e.preventDefault();
		ctxItems = buildInstanceMenu(instance);
		ctxX = e.clientX;
		ctxY = e.clientY;
		preloadModals();

		await loadMenuComponent();
		ctxOpen = true;
	}
</script>

{#if MenuComponent}
	<MenuComponent bind:open={ctxOpen} x={ctxX} y={ctxY} items={ctxItems} />
{/if}

{#if mrpackOpen && MrpackExportModal}
	{#key mrpackInstanceId}
		<MrpackExportModal bind:open={mrpackOpen} id={mrpackInstanceId} />
	{/key}
{/if}

{#if shortcutInstance && ShortcutModal}
	{#key shortcutInstance.uuid}
		<ShortcutModal bind:open={shortcutOpen} instance={shortcutInstance} />
	{/key}
{/if}
