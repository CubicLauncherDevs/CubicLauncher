<script lang="ts">
	import { onDestroy } from "svelte";
	import { fade } from "svelte/transition";
	import type { InstanceDto } from "#lib/types/types.js";
	import { t } from "#lib/i18n/index.js";
	import Icon from "#lib/icons/Icon.svelte";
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
	import Sidebar from "./Sidebar.svelte";
	import SidebarCompact from "./SidebarCompact.svelte";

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
	let transitioningTimer: ReturnType<typeof setTimeout> | undefined;

	const sidebarCurrentWidth = $derived(sidebarDragWidth ?? sidebarWidth);
	const sidebarCompact = $derived(
		sidebarCurrentWidth <= SIDEBAR_COMPACT_WIDTH,
	);
	const sidebarNormalLayerWidth = $derived(
		sidebarResizing || sidebarCurrentWidth > SIDEBAR_COMPACT_WIDTH
			? sidebarCurrentWidth
			: sidebarLastExpandedWidth,
	);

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

	$effect(() => {
		localStorage.setItem("sidebarWidth", String(sidebarWidth));
	});

	$effect(() => {
		localStorage.setItem(
			"sidebarLastWidth",
			String(sidebarLastExpandedWidth),
		);
	});

	function startTransition() {
		clearTimeout(transitioningTimer);
		transitioning = true;
		transitioningTimer = setTimeout(() => {
			transitioningTimer = undefined;
			transitioning = false;
		}, sidebarTransitionMs);
	}

	function toggleSidebar() {
		if (transitioning || sidebarResizing) return;
		sidebarToggled = true;
		startTransition();
		if (sidebarWidth <= SIDEBAR_MIN_WIDTH) {
			sidebarWidth = sidebarLastExpandedWidth;
		} else {
			sidebarLastExpandedWidth = clampSidebarExpandedWidth(sidebarWidth);
			sidebarWidth = SIDEBAR_MIN_WIDTH;
		}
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
		startTransition();
		sidebarWidth = SIDEBAR_MIN_WIDTH;
	}

	onDestroy(() => clearTimeout(transitioningTimer));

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
</script>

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
					{onopenquickmenu}
					{onopenprofileview}
					{onopenversiondownloader}
					{onopencreateinstance}
					{onopeneditinstance}
					{onselectinstance}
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
					{onopenquickmenu}
					{onopenprofileview}
					{onopenversiondownloader}
					{onopencreateinstance}
					{onopeneditinstance}
					{onselectinstance}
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
		title={sidebarCompact ? t("sidebar.expand") : t("sidebar.collapse")}
		aria-label={sidebarCompact
			? t("sidebar.expand")
			: t("sidebar.collapse")}
	>
		<span class="sidebar-toggle-icon" class:flipped={sidebarCompact}>
			<Icon name="ui:chevron-left" size={14} />
		</span>
	</button>
</div>

<style>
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
</style>
