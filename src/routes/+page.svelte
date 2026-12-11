<script lang="ts">
	import { onMount, onDestroy } from "svelte";
	import { fade } from "svelte/transition";
	import { lazyComponent } from "#lib/utils/lazyComponent.svelte.js";
	import "../styles/App.css";
	import { launcherStore } from "#lib/state/state.svelte.js";
	import {
		getVersions,
		syncSettings,
		initEventListeners,
		destroyEventListeners,
	} from "#lib/api/launcherService.js";
	import type { InstanceDto } from "#lib/types/types.js";
	import Sidebar from "#lib/components/layout/Sidebar/Sidebar.svelte";
	import SidebarCompact from "#lib/components/layout/Sidebar/SidebarCompact.svelte";
	import InstanceView from "#lib/components/instances/InstanceView/InstanceView.svelte";
	import Drawer from "#lib/components/layout/Drawer.svelte";
	import ModalBase from "#lib/components/layout/ModalBase.svelte";
	import NotificationContainer from "#lib/components/ui/NotificationContainer.svelte";
	import JreInstallPrompt from "#lib/components/ui/JreInstallPrompt.svelte";
	import CreateInstanceSkeleton from "#lib/components/instances/CreateInstanceModal/CreateInstanceSkeleton.svelte";
	import InstanceViewSkeleton from "#lib/components/instances/InstanceView/InstanceViewSkeleton.svelte";
	import ProfileViewSkeleton from "#lib/components/profiles/ProfileViewSkeleton.svelte";
	import SettingsSkeleton from "#lib/components/settings/SettingsSkeleton.svelte";
	import InstanceDrawerSkeleton from "#lib/components/instances/InstanceDrawer/InstanceDrawerSkeleton.svelte";
	import VersionDownloaderSkeleton from "#lib/components/layout/VersionDownloader/VersionDownloaderSkeleton.svelte";
	import UpdateModalSkeleton from "#lib/components/ui/UpdateModalSkeleton.svelte";
	import AccountSetup from "#lib/components/layout/auth/AccountSetup.svelte";
	import { getAccountProvider } from "#lib/utils/accountProviders.js";
	import { updaterState } from "#lib/state/updaterState.svelte.js";
	import Icon from "#lib/icons/Icon.svelte";
	import {
		initDiscordPresence,
		setDiscordPresenceStrings,
	} from "#lib/api/cubicApi.js";
	import { t } from "#lib/i18n/index.js";
	import {
		applyTheme,
		importThemeZip,
		import_theme_cbth,
	} from "#lib/api/themeManager.js";
	import { startAutoUpdates } from "#lib/api/updaterServices.js";
	import { saveSettings } from "#lib/api/launcherService.js";
	import { showSuccess, showError } from "#lib/state/state.svelte.js";
	import { animDuration } from "#lib/utils/animations.js";
	import {
		clampSidebarExpandedWidth,
		normalizeSidebarWidth,
		sidebarResize,
		SIDEBAR_COMPACT_WIDTH,
		SIDEBAR_DEFAULT_WIDTH,
		SIDEBAR_DRAG_RESISTANCE,
		SIDEBAR_MAX_WIDTH,
		SIDEBAR_MIN_WIDTH,
	} from "#lib/utils/sidebarResize.js";
	import {
		applyInterfaceScale,
		applyInterfaceDensity,
		applyInterfaceFont,
	} from "#lib/api/interfaceAppearance.js";
	import { interfacePreferences } from "#lib/utils/interfacePreferences.js";
	import { injectProjectFonts } from "#lib/fonts/projectFonts.js";

	const logParams = $derived.by(() => {
		if (typeof window === "undefined") return null;
		const params = new URLSearchParams(window.location.search);
		const logId = params.get("log");
		if (!logId) return null;
		return {
			instanceId: decodeURIComponent(logId),
			instanceName: decodeURIComponent(params.get("name") || "Logs"),
			crashMode: params.get("crash") === "1",
		};
	});

	let selectedInstance = $state<InstanceDto | null>(null);
	let pendingModpackName = $state<string | null>(null);
	const selectedInstanceId = $derived(selectedInstance?.uuid);
	const lastSelectedInstanceKey = "lastSelectedInstanceId";

	function readStoredSidebarWidth(): number {
		try {
			const stored = localStorage.getItem("sidebarWidth");
			if (stored !== null) {
				const width = Number(stored);
				if (Number.isFinite(width)) {
					return normalizeSidebarWidth(width);
				}
			}
			// Compatibilidad con el modo colapsado anterior.
			if (localStorage.getItem("sidebarMode") === "compact") {
				return SIDEBAR_MIN_WIDTH;
			}
			return SIDEBAR_DEFAULT_WIDTH;
		} catch {
			return SIDEBAR_DEFAULT_WIDTH;
		}
	}

	function readStoredLastExpandedWidth(fallback: number): number {
		try {
			const stored = localStorage.getItem("sidebarLastWidth");
			if (stored !== null) {
				const width = Number(stored);
				if (Number.isFinite(width)) {
					return clampSidebarExpandedWidth(width);
				}
			}
		} catch {
			/* Storage may be unavailable; use the fallback. */
		}
		return clampSidebarExpandedWidth(
			fallback > SIDEBAR_COMPACT_WIDTH ? fallback : SIDEBAR_DEFAULT_WIDTH,
		);
	}

	const initialSidebarWidth = readStoredSidebarWidth();
	let sidebarWidth = $state(initialSidebarWidth);
	let sidebarLastExpandedWidth = $state(
		readStoredLastExpandedWidth(initialSidebarWidth),
	);
	let sidebarDragWidth = $state<number | null>(null);
	let sidebarResizing = $state(false);
	let sidebarDragOrigin: number | null = null;
	let sidebarResizePassed = false;
	let transitioning = $state(false);
	let sidebarToggled = $state(false);

	const sidebarCurrentWidth = $derived(sidebarDragWidth ?? sidebarWidth);
	const sidebarCompact = $derived(
		sidebarCurrentWidth <= SIDEBAR_COMPACT_WIDTH,
	);
	const sidebarNormalLayerWidth = $derived(
		sidebarResizing || sidebarCurrentWidth > SIDEBAR_COMPACT_WIDTH
			? sidebarCurrentWidth
			: sidebarLastExpandedWidth,
	);
	let quickMenuOpen = $state(false);
	let instanceEditorOpen = $state(false);
	let versionDownloaderOpen = $state(false);
	let openCreateModal = $state(false);
	let showProfileView = $state(false);
	let droppedMrpackPath = $state<string | null>(null);
	let droppedInstanceZipPath = $state<string | null>(null);
	let isDragOver = $state(false);
	let dragPaths = $state<string[]>([]);
	let editingInstance = $state<InstanceDto | null>(null);
	let showTutorial = $state(false);
	const settingsPanel = lazyComponent(
		() => import("#lib/components/settings/Settings.svelte"),
		() => quickMenuOpen,
		(error) => {
			quickMenuOpen = false;
			showError(t("errors.title"), String(error));
		},
	);
	const SettingsComponent = $derived(settingsPanel.component);

	const versionPanel = lazyComponent(
		() =>
			import("#lib/components/layout/VersionDownloader/VersionDownloader.svelte"),
		() => versionDownloaderOpen,
		(error) => {
			versionDownloaderOpen = false;
			showError(t("errors.title"), String(error));
		},
	);
	const VersionDownloaderComponent = $derived(versionPanel.component);

	const createPanel = lazyComponent(
		() =>
			import("#lib/components/instances/CreateInstanceModal/CreateInstanceModal.svelte"),
		() => openCreateModal,
		(error) => {
			openCreateModal = false;
			showError(t("errors.title"), String(error));
		},
	);
	const CreateInstanceModal = $derived(createPanel.component);

	const editorPanel = lazyComponent(
		() =>
			import("#lib/components/instances/InstanceDrawer/InstanceDrawer.svelte"),
		() => instanceEditorOpen,
		(error) => {
			instanceEditorOpen = false;
			showError(t("errors.title"), String(error));
		},
	);
	const InstanceDrawer = $derived(editorPanel.component);

	const profilePanel = lazyComponent(
		() => import("#lib/components/profiles/ProfileView.svelte"),
		() => showProfileView,
		(error) => {
			showProfileView = false;
			showError(t("errors.title"), String(error));
		},
	);
	const ProfileView = $derived(profilePanel.component);

	const tutorialPanel = lazyComponent(
		() => import("#lib/components/layout/welcome/welcome.svelte"),
		() => showTutorial,
		(error) => {
			showTutorial = false;
			showError(t("errors.title"), String(error));
		},
	);
	const Tutorial = $derived(tutorialPanel.component);

	let logError = $state("");
	const logPanel = lazyComponent(
		() => import("#lib/components/log/LogWindow.svelte"),
		() => logParams !== null,
		(error) => {
			logError = String(error);
		},
	);
	const LogWindow = $derived(logPanel.component);

	const updatePanel = lazyComponent(
		() => import("#lib/components/ui/UpdateModal.svelte"),
		() => !logParams && updaterState.open,
		(error) => {
			updaterState.open = false;
			showError(t("errors.title"), String(error));
		},
	);
	const UpdateModal = $derived(updatePanel.component);

	const sidebarTransitionMs = $derived(animDuration(320));
	const sidebarLayerOutMs = $derived(
		sidebarResizing ? 0 : Math.round(sidebarTransitionMs * 0.45),
	);
	const sidebarLayerInMs = $derived(
		sidebarToggled && !sidebarResizing
			? Math.round(sidebarTransitionMs * 0.65)
			: 0,
	);
	const sidebarLayerDelayMs = $derived(
		sidebarToggled && !sidebarResizing
			? Math.round(sidebarTransitionMs * 0.2)
			: 0,
	);
	const interfaceScale = $derived(
		interfacePreferences(launcherStore.settings.interface_preferences)
			.scale,
	);
	const interfaceDensity = $derived(
		interfacePreferences(launcherStore.settings.interface_preferences)
			.density,
	);
	const interfaceFont = $derived(
		interfacePreferences(launcherStore.settings.interface_preferences).font,
	);

	$effect(() => {
		void applyInterfaceScale(interfaceScale).catch((error) => {
			showError(t("settings.interface.scaleError"), String(error));
		});
	});

	$effect(() => {
		applyInterfaceDensity(interfaceDensity);
	});

	$effect(() => {
		applyInterfaceFont(interfaceFont);
	});
	onDestroy(() => {
		if (typeof document !== "undefined") applyInterfaceDensity("theme");
	});

	$effect(() => {
		if (typeof document === "undefined") return;
		const html = document.documentElement;
		const s = launcherStore.settings;
		html.toggleAttribute("data-reduce-motion", s.reduce_animations);
		html.toggleAttribute("data-no-blur", s.disable_blur_effects);
		html.toggleAttribute(
			"data-no-infinite-animations",
			s.disable_infinite_animations,
		);
		html.toggleAttribute(
			"data-no-background-image",
			s.disable_background_image,
		);
	});

	let unlistenDragDrop: (() => void) | undefined;
	let settingsReady = $state(false);
	let startupReady = $state(false);
	let destroyed = false;

	$effect(() => {
		if (
			!logParams &&
			settingsReady &&
			launcherStore.settings.auto_updates &&
			!showTutorial
		) {
			return startAutoUpdates();
		}
	});

	onMount(async () => {
		injectProjectFonts();
		initEventListeners(logParams ? "logs" : "main");
		if (logParams) {
			await syncSettings();
			return;
		}

		// Updates depend on settings, not on a successful instance/version scan.
		const settings = syncSettings()
			.then(() => {
				if (destroyed) return;
				showTutorial =
					launcherStore.settings.show_tutorial ||
					!launcherStore.settings.license_accepted;
				settingsReady = true;
			})
			.catch((error) => {
				console.warn("Could not load startup settings", error);
				if (!destroyed) settingsReady = true;
			});
		// Installed versions are only needed by the downloader and instance
		// editor. Loading them here delays reopening after a game exits.
		await Promise.allSettled([settings, getVersions()]);
		if (destroyed) return;

		if (!logParams && !selectedInstance) {
			const storedInstanceId = localStorage.getItem(
				lastSelectedInstanceKey,
			);
			selectedInstance =
				launcherStore.loadedInstances.find(
					(instance) => instance.uuid === storedInstanceId,
				) ??
				launcherStore.loadedInstances[0] ??
				null;
		}
		startupReady = true;

		if (launcherStore.settings.discord_presence) {
			initDiscordPresence();
		}

		setupDragDrop();
	});

	onDestroy(() => {
		destroyed = true;
		destroyEventListeners();
		unlistenDragDrop?.();
	});

	$effect(() => {
		const theme = launcherStore.settings.theme;
		if (theme) {
			applyTheme(theme);
		}
	});

	$effect(() => {
		if (logParams) return;
		const idle = t("discord.presence.idle");
		const playing = t("discord.presence.playing", {
			name: "{name}",
		});
		void setDiscordPresenceStrings(playing, idle);
	});

	$effect(() => {
		if (!logParams) {
			localStorage.setItem("sidebarWidth", String(sidebarWidth));
		}
	});

	$effect(() => {
		if (!logParams) {
			localStorage.setItem(
				"sidebarLastWidth",
				String(sidebarLastExpandedWidth),
			);
		}
	});

	$effect(() => {
		// Track only the UUID so status updates do not trigger storage writes.
		if (!logParams && selectedInstanceId) {
			localStorage.setItem(lastSelectedInstanceKey, selectedInstanceId);
		}
	});

	async function setupDragDrop() {
		try {
			const { getCurrentWebview } =
				await import("@tauri-apps/api/webview");
			if (destroyed) return;
			const webview = getCurrentWebview();
			unlistenDragDrop = await webview.onDragDropEvent((event) => {
				if (destroyed) return;
				if (event.payload.type === "enter") {
					const payload = event.payload as { paths: string[] };
					dragPaths = payload.paths ?? [];
					isDragOver =
						dragPaths.length > 0 &&
						dragPaths.some(
							(p) =>
								p.endsWith(".mrpack") ||
								p.endsWith(".zip") ||
								p.endsWith(".cbth"),
						);
				} else if (event.payload.type === "leave") {
					isDragOver = false;
					dragPaths = [];
				} else if (event.payload.type === "drop") {
					isDragOver = false;
					const paths =
						(event.payload as { paths: string[] }).paths ?? [];
					const zipFile = paths.find((p: string) =>
						p.endsWith(".zip"),
					);
					const mrpackFile = paths.find((p: string) =>
						p.endsWith(".mrpack"),
					);
					const cbth = paths.find((p) => p.endsWith(".cbth"));
					if (zipFile) {
						handleZipDrop(zipFile);
					} else if (mrpackFile) {
						droppedMrpackPath = mrpackFile;
						droppedInstanceZipPath = null;
						openCreateModal = true;
					} else if (cbth) {
						handleCbthDrop(cbth);
					}
					dragPaths = [];
				}
			});
			if (destroyed) unlistenDragDrop();
		} catch (e) {
			console.warn("Drag-drop not available:", e);
		}
	}

	async function handleZipDrop(zipPath: string) {
		try {
			await importThemeZip(zipPath);
			showSuccess(
				t("themes.importSuccess"),
				t("themes.importSuccessMessage"),
			);
		} catch (e) {
			const msg = String(e);
			if (
				msg.includes("no se encontró theme.json") ||
				msg.includes("no theme.json") ||
				msg.includes("no se encontró Meta.toml")
			) {
				droppedMrpackPath = null;
				droppedInstanceZipPath = zipPath;
				openCreateModal = true;
			} else {
				showError(t("themes.importError"), msg);
			}
		}
	}

	async function handleCbthDrop(cbthPath: string) {
		try {
			await import_theme_cbth(cbthPath);
			showSuccess(
				t("themes.importSuccess"),
				t("themes.importSuccessMessage"),
			);
		} catch (e) {
			const msg = String(e);
			if (
				msg.includes("no se encontró theme.json") ||
				msg.includes("no theme.json") ||
				msg.includes("no se encontró Meta.toml")
			) {
				droppedMrpackPath = cbthPath;
				openCreateModal = true;
			} else {
				showError(t("themes.importError"), msg);
			}
		}
	}

	function toggleSidebar() {
		if (transitioning || sidebarResizing) return;
		sidebarToggled = true;
		transitioning = true;
		if (sidebarWidth <= SIDEBAR_MIN_WIDTH) {
			sidebarWidth = sidebarLastExpandedWidth;
		} else {
			sidebarLastExpandedWidth = clampSidebarExpandedWidth(sidebarWidth);
			sidebarWidth = SIDEBAR_MIN_WIDTH;
		}
		setTimeout(() => {
			transitioning = false;
		}, sidebarTransitionMs);
	}

	function sidebarResizeStart(startWidth: number) {
		sidebarResizing = true;
		sidebarDragOrigin = startWidth;
		sidebarResizePassed = false;
	}

	function collapseSidebarFromDrag() {
		const previous = sidebarDragWidth ?? sidebarDragOrigin;
		sidebarDragOrigin = null;
		sidebarResizePassed = false;
		sidebarDragWidth = null;
		sidebarResizing = false;
		if (previous !== null && previous > SIDEBAR_MIN_WIDTH) {
			sidebarLastExpandedWidth = clampSidebarExpandedWidth(previous);
		}
		sidebarToggled = true;
		transitioning = true;
		sidebarWidth = SIDEBAR_MIN_WIDTH;
		setTimeout(() => {
			transitioning = false;
		}, sidebarTransitionMs);
	}

	function sidebarResizeTo(width: number): boolean {
		const origin = sidebarDragOrigin;
		const startsCollapsed =
			origin !== null && origin <= SIDEBAR_MIN_WIDTH + 1;

		if (startsCollapsed && !sidebarResizePassed) {
			const passPoint = SIDEBAR_MIN_WIDTH + SIDEBAR_DRAG_RESISTANCE;
			if (width < passPoint) {
				// La barra cede apenas hasta que se vence la presión.
				sidebarDragWidth =
					SIDEBAR_MIN_WIDTH + (width - SIDEBAR_MIN_WIDTH) * 0.15;
				return false;
			}
			// Al vencerla, el borde alcanza al puntero y sigue 1:1.
			sidebarResizePassed = true;
		}

		if (!startsCollapsed && width <= SIDEBAR_COMPACT_WIDTH) {
			collapseSidebarFromDrag();
			return true;
		}

		sidebarDragWidth = width;
		return false;
	}

	function sidebarResizeEnd(width: number) {
		const moved = sidebarDragWidth !== null;
		const visualWidth = sidebarDragWidth ?? width;
		sidebarDragOrigin = null;
		sidebarResizePassed = false;
		sidebarDragWidth = null;
		sidebarResizing = false;
		const next = normalizeSidebarWidth(visualWidth);
		sidebarWidth = next;
		if (next > SIDEBAR_MIN_WIDTH) {
			sidebarLastExpandedWidth = clampSidebarExpandedWidth(next);
		} else if (moved) {
			sidebarLastExpandedWidth = clampSidebarExpandedWidth(visualWidth);
		}
	}

	function sidebarResizeStep(delta: number) {
		if (sidebarWidth <= SIDEBAR_MIN_WIDTH) {
			if (delta > 0) {
				sidebarToggled = true;
				sidebarWidth = sidebarLastExpandedWidth;
			}
			return;
		}
		const next = normalizeSidebarWidth(sidebarWidth + delta);
		sidebarWidth = next;
		if (next > SIDEBAR_MIN_WIDTH) {
			sidebarLastExpandedWidth = clampSidebarExpandedWidth(next);
		}
	}

	function onTutorialClose() {
		launcherStore.settings.show_tutorial = false;
		saveSettings();
	}

	function selectPendingModpack() {
		if (!pendingModpackName) return;
		const instance = launcherStore.loadedInstances.find(
			(instance) => instance.name === pendingModpackName,
		);
		if (instance) {
			selectedInstance = instance;
			showProfileView = false;
			pendingModpackName = null;
		}
	}

	$effect(() => {
		selectPendingModpack();
	});

	$effect(() => {
		// The store entry is the live copy: the instance view resolves it by UUID,
		// so the snapshot only needs replacing on delete or a new overrides object.
		const instances = launcherStore.loadedInstances;
		const sel = selectedInstance;
		if (!sel) return;
		const updated = instances.find((i) => i.uuid === sel.uuid);
		if (updated && updated.overrides !== sel.overrides) {
			selectedInstance = updated;
		} else if (!updated) {
			selectedInstance = null;
		}
	});

	$effect(() => {
		const instances = launcherStore.loadedInstances;
		const ei = editingInstance;
		if (ei) {
			const updated = instances.find((i) => i.uuid === ei.uuid);
			if (updated && updated.overrides !== ei.overrides) {
				editingInstance = updated;
			} else if (!updated) {
				editingInstance = null;
			}
		}
	});
</script>

{#if logParams}
	{#if LogWindow}
		<LogWindow
			instanceId={logParams.instanceId}
			instanceName={logParams.instanceName}
			crashMode={logParams.crashMode}
		/>
	{:else if logError}
		<p role="alert">{t("errors.title")}: {logError}</p>
	{:else}
		<p role="status">{t("common.loading")}</p>
	{/if}
{:else}
	<div class="app-container" class:drag-over={isDragOver} data-part="app">
		{#if isDragOver}
			<div class="drag-overlay">
				<div class="drag-overlay-content">
					<div class="drag-icon">
						<Icon name="instance:box" size={48} />
					</div>
					<h2>Suelta tu modpack o theme aquí</h2>
					<p>
						Los archivos .mrpack y .zip se importarán
						automáticamente
					</p>
				</div>
			</div>
		{/if}

		<div
			class="sidebar-container"
			class:resizing={sidebarResizing}
			data-part="sidebar"
			style:width={`${sidebarCurrentWidth}px`}
			style:transition-duration={`${sidebarTransitionMs}ms`}
		>
			<div class="sidebar-pane" class:transitioning>
				{#if sidebarCompact}
					<div
						class="sidebar-layer"
						in:fade={{
							duration: sidebarLayerInMs,
							delay: sidebarLayerDelayMs,
						}}
						out:fade={{ duration: sidebarLayerOutMs }}
					>
						<SidebarCompact
							bind:selectedInstance
							onopenquickmenu={() => (quickMenuOpen = true)}
							onopenprofileview={() => (showProfileView = true)}
							onopenversiondownloader={() =>
								(versionDownloaderOpen = true)}
							onopencreateinstance={() =>
								(openCreateModal = true)}
							onopeneditinstance={(inst) => {
								instanceEditorOpen = true;
								editingInstance = inst;
							}}
							onselectinstance={() => (showProfileView = false)}
						/>
					</div>
				{:else}
					<div
						class="sidebar-layer"
						style:width={`${sidebarNormalLayerWidth}px`}
						in:fade={{
							duration: sidebarLayerInMs,
							delay: sidebarLayerDelayMs,
						}}
						out:fade={{ duration: sidebarLayerOutMs }}
					>
						<Sidebar
							bind:selectedInstance
							onopenquickmenu={() => (quickMenuOpen = true)}
							onopenprofileview={() => (showProfileView = true)}
							onopenversiondownloader={() =>
								(versionDownloaderOpen = true)}
							onopencreateinstance={() =>
								(openCreateModal = true)}
							onopeneditinstance={(inst) => {
								instanceEditorOpen = true;
								editingInstance = inst;
							}}
							onselectinstance={() => (showProfileView = false)}
						/>
					</div>
				{/if}
			</div>

			<div
				class="sidebar-resize-handle"
				use:sidebarResize={{
					min: SIDEBAR_MIN_WIDTH,
					max: SIDEBAR_MAX_WIDTH,
					onstart: sidebarResizeStart,
					onresize: sidebarResizeTo,
					onend: sidebarResizeEnd,
					onstep: sidebarResizeStep,
				}}
				role="slider"
				aria-orientation="horizontal"
				aria-label={t("common.resizePanel")}
				aria-valuemin={SIDEBAR_MIN_WIDTH}
				aria-valuemax={SIDEBAR_MAX_WIDTH}
				aria-valuenow={Math.round(sidebarCurrentWidth)}
				tabindex="0"
			></div>

			<button
				type="button"
				class="sidebar-toggle"
				onclick={toggleSidebar}
				title={sidebarCompact
					? t("sidebar.expand")
					: t("sidebar.collapse")}
				aria-label={sidebarCompact
					? t("sidebar.expand")
					: t("sidebar.collapse")}
			>
				<span
					class="sidebar-toggle-icon"
					class:flipped={sidebarCompact}
				>
					<Icon name="ui:chevron-left" size={14} />
				</span>
			</button>
		</div>

		<main class="main-content" data-part="content">
			<div
				class="background-overlay"
				data-part="background-overlay"
			></div>

			{#if showProfileView}
				{#if ProfileView}
					<ProfileView onclose={() => (showProfileView = false)} />
				{:else}
					<ProfileViewSkeleton />
				{/if}
			{:else if selectedInstance}
				<InstanceView {selectedInstance} />
			{:else if !startupReady || launcherStore.instancesLoading}
				<InstanceViewSkeleton />
			{:else}
				<div class="empty-state">
					<div class="empty-logo" aria-label="Cubic"></div>
					<h2>{t("main.noInstanceTitle")}</h2>
					<p>{t("main.noInstanceDesc")}</p>
				</div>
			{/if}
		</main>
	</div>

	<Drawer bind:open={quickMenuOpen} direction="right" resizable>
		{#if quickMenuOpen}
			{#if SettingsComponent}
				<SettingsComponent onclose={() => (quickMenuOpen = false)} />
			{:else}
				<SettingsSkeleton />
			{/if}
		{/if}
	</Drawer>

	{#if instanceEditorOpen && editingInstance}
		<Drawer bind:open={instanceEditorOpen} direction="right">
			{#if InstanceDrawer}
				<InstanceDrawer
					onclose={() => (instanceEditorOpen = false)}
					instance={editingInstance}
				/>
			{:else}
				<InstanceDrawerSkeleton />
			{/if}
		</Drawer>
	{/if}

	{#if VersionDownloaderComponent && versionDownloaderOpen}
		<VersionDownloaderComponent bind:open={versionDownloaderOpen} />
	{:else if versionDownloaderOpen}
		<ModalBase
			bind:open={versionDownloaderOpen}
			title={t("versionDownloader.title")}
			width="800px"
		>
			<VersionDownloaderSkeleton />
		</ModalBase>
	{/if}

	{#if CreateInstanceModal && openCreateModal}
		<CreateInstanceModal
			bind:open={openCreateModal}
			bind:mrpackPath={droppedMrpackPath}
			bind:instanceZipPath={droppedInstanceZipPath}
			oninstallstarted={(name) => (pendingModpackName = name)}
			oninstallfailed={(name) => {
				if (pendingModpackName === name) pendingModpackName = null;
			}}
		/>
	{:else if openCreateModal}
		<ModalBase
			bind:open={openCreateModal}
			title={t("createInstance.title")}
			width="700px"
		>
			<CreateInstanceSkeleton />
		</ModalBase>
	{/if}

	{#if Tutorial}
		<Tutorial
			bind:open={showTutorial}
			onclose={onTutorialClose}
			onopensettings={() => (quickMenuOpen = true)}
		/>
	{/if}

	<NotificationContainer />
	<JreInstallPrompt />
	{#if launcherStore.reauthPrompt && !logParams}
		<AccountSetup
			provider={getAccountProvider(launcherStore.reauthPrompt)}
			initialServerUrl={launcherStore.reauthPrompt.yggdrasil_server_url ??
				undefined}
			autoConnect={launcherStore.reauthPrompt.user_type === "Yggdrasil"}
			reauthUsername={launcherStore.reauthPrompt.username}
			onclose={() => (launcherStore.reauthPrompt = null)}
		/>
	{/if}
	{#if UpdateModal}
		<UpdateModal />
	{:else if updaterState.open}
		<ModalBase
			bind:open={updaterState.open}
			title={t("updater.title")}
			width="560px"
		>
			<UpdateModalSkeleton />
		</ModalBase>
	{/if}
{/if}

<style>
	.drag-overlay {
		position: fixed;
		inset: 0;
		z-index: 9999;
		background: var(--bg-overlay);
		display: flex;
		align-items: center;
		justify-content: center;
		backdrop-filter: blur(var(--backdrop-blur-overlay, 4px));
	}

	.drag-overlay-content {
		text-align: center;
		color: var(--media-overlay-text);
	}

	.drag-overlay-content .drag-icon {
		display: flex;
		justify-content: center;
		align-items: center;
		margin-bottom: 16px;
	}

	.drag-overlay-content h2 {
		font-size: 1.5rem;
		margin-bottom: 8px;
	}

	.drag-overlay-content p {
		font-size: 0.9rem;
		opacity: 0.8;
	}

	.sidebar-container {
		position: relative;
		flex-shrink: 0;
		overflow: visible;
		display: flex;
		width: var(--sidebar-width);
		background: var(--bg-sidebar-gradient, var(--bg-sidebar));
		border-right: 1px solid var(--border);
		transition: width 320ms cubic-bezier(0.32, 0.72, 0, 1);
	}

	.sidebar-container.resizing {
		transition: none;
	}

	:global(html.sidebar-resizing),
	:global(html.sidebar-resizing *) {
		cursor: col-resize !important;
		user-select: none !important;
	}

	.sidebar-pane {
		position: relative;
		flex: 1;
		min-width: 0;
		overflow: hidden;
	}

	.sidebar-pane.transitioning {
		pointer-events: none;
	}

	.sidebar-layer {
		position: absolute;
		top: 0;
		bottom: 0;
		left: 0;
		width: 100%;
	}

	.sidebar-pane .sidebar-layer :global(.sidebar),
	.sidebar-pane .sidebar-layer :global(.sidebar-compact) {
		width: 100%;
		height: 100%;
	}

	.sidebar-resize-handle {
		position: absolute;
		top: 0;
		bottom: 0;
		right: -4px;
		width: 8px;
		z-index: 11;
		cursor: col-resize;
		touch-action: none;
	}

	.sidebar-resize-handle::after {
		content: "";
		position: absolute;
		inset: 0 3px;
		border-radius: 1px;
		background: var(--accent);
		opacity: 0;
		transition: opacity 0.15s ease;
	}

	.sidebar-resize-handle:hover::after,
	.sidebar-resize-handle:focus-visible::after,
	.sidebar-container.resizing .sidebar-resize-handle::after {
		opacity: 0.55;
	}

	.sidebar-resize-handle:focus-visible {
		outline: none;
	}

	.sidebar-toggle {
		position: absolute;
		right: -12px;
		top: 50%;
		transform: translateY(-50%);
		z-index: 12;
		background: var(--bg-sidebar);
		border: 1px solid var(--border);
		color: var(--text-secondary);
		border-radius: var(--border-radius-sm);
		box-shadow: var(--shadow-indicator);
		cursor: pointer;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 24px;
		height: 28px;
		padding: 0;
		transition:
			background 0.15s ease,
			color 0.15s ease;
	}

	.sidebar-toggle:hover {
		background: var(--bg-item-active);
		color: var(--text-primary);
	}

	.sidebar-toggle-icon {
		display: flex;
		transition: transform 320ms cubic-bezier(0.32, 0.72, 0, 1);
	}

	.sidebar-toggle-icon.flipped {
		transform: rotate(180deg);
	}

	.empty-state {
		flex: 1;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 8px;
	}

	.empty-logo {
		width: 120px;
		height: 120px;
		opacity: 0.5;
		background: var(--cubic-logo);
		background-size: contain;
		background-repeat: no-repeat;
		background-position: center;
	}
</style>
