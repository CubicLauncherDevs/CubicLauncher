import type { Action } from "svelte/action";

/** Ancho de la barra retraída; coincide con `--sidebar-compact-width`. */
export const SIDEBAR_MIN_WIDTH = 70;
export const SIDEBAR_MAX_WIDTH = 460;
/** Porcentaje del rango de expansión (mínimo→máximo) para el umbral compacto. */
export const SIDEBAR_COMPACT_RATIO = 0.3;
export const SIDEBAR_COMPACT_WIDTH = Math.round(
	SIDEBAR_MIN_WIDTH +
		(SIDEBAR_MAX_WIDTH - SIDEBAR_MIN_WIDTH) * SIDEBAR_COMPACT_RATIO,
);
export const SIDEBAR_DEFAULT_WIDTH = 260;
/** Píxeles de "presión" antes de que la barra retraída se abra al umbral. */
export const SIDEBAR_DRAG_RESISTANCE = 28;

export function clampSidebarWidth(width: number): number {
	return Math.min(
		SIDEBAR_MAX_WIDTH,
		Math.max(SIDEBAR_MIN_WIDTH, Math.round(width)),
	);
}

/** El ancho expandido recordado siempre queda en el rango estándar. */
export function clampSidebarExpandedWidth(width: number): number {
	return Math.min(
		SIDEBAR_MAX_WIDTH,
		Math.max(SIDEBAR_COMPACT_WIDTH + 1, Math.round(width)),
	);
}

/** Un ancho en el umbral compacto queda directamente en el mínimo. */
export function normalizeSidebarWidth(width: number): number {
	const clamped = clampSidebarWidth(width);
	return clamped <= SIDEBAR_COMPACT_WIDTH ? SIDEBAR_MIN_WIDTH : clamped;
}

interface SidebarResizeOptions {
	min: number;
	max: number;
	onstart: (width: number) => void;
	/** Devuelve `true` para terminar el gesto (por ejemplo, al contraerse). */
	onresize: (width: number) => boolean | void;
	onend: (width: number) => void;
	/** Ajuste por teclado; si existe no se usan onstart/onresize/onend. */
	onstep?: (delta: number) => void;
}

/**
 * Arrastre y teclado para cambiar el ancho de la sidebar. Usa el contenedor
 * padre como referencia, así el ancho actual no hay que pasarlo por props.
 */
export const sidebarResize: Action<HTMLElement, SidebarResizeOptions> = (
	node,
	initial,
) => {
	let options = initial;
	let pointerId: number | null = null;
	let startX = 0;
	let startWidth = 0;
	let lastWidth = 0;
	let frame = 0;
	let pendingX = 0;

	function measure(): number {
		return node.parentElement?.getBoundingClientRect().width ?? 0;
	}

	function clamp(width: number): number {
		return Math.min(options.max, Math.max(options.min, width));
	}

	function setDragging(active: boolean) {
		document.documentElement.classList.toggle("sidebar-resizing", active);
	}

	function stopGesture() {
		if (frame) {
			cancelAnimationFrame(frame);
			frame = 0;
		}
		const id = pointerId;
		pointerId = null;
		setDragging(false);
		if (id !== null && node.hasPointerCapture(id)) {
			node.releasePointerCapture(id);
		}
	}

	function applyWidth(clientX: number): boolean {
		lastWidth = clamp(startWidth + (clientX - startX));
		return Boolean(options.onresize(lastWidth));
	}

	function onPointerDown(event: PointerEvent) {
		if (!event.isPrimary || event.button !== 0 || pointerId !== null)
			return;
		const width = measure();
		if (width <= 0) return;
		event.preventDefault();
		pointerId = event.pointerId;
		startX = event.clientX;
		startWidth = width;
		lastWidth = width;
		node.setPointerCapture(event.pointerId);
		setDragging(true);
		options.onstart(width);
	}

	function onPointerMove(event: PointerEvent) {
		if (event.pointerId !== pointerId) return;
		event.preventDefault();
		pendingX = event.clientX;
		if (frame) return;
		frame = requestAnimationFrame(() => {
			frame = 0;
			if (pointerId === null) return;
			if (applyWidth(pendingX)) stopGesture();
		});
	}

	function finish(event: PointerEvent) {
		if (event.pointerId !== pointerId) return;
		if (frame) {
			cancelAnimationFrame(frame);
			frame = 0;
			if (applyWidth(pendingX)) {
				stopGesture();
				return;
			}
		}
		if (pointerId === null) return;
		const width = clamp(lastWidth || startWidth);
		stopGesture();
		options.onend(width);
	}

	function onKeydown(event: KeyboardEvent) {
		if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
		event.preventDefault();
		const direction = event.key === "ArrowRight" ? 1 : -1;
		const step = (event.shiftKey ? 64 : 24) * direction;
		if (options.onstep) {
			options.onstep(step);
			return;
		}
		const next = clamp(measure() + step);
		options.onstart(measure());
		options.onresize(next);
		options.onend(next);
	}

	node.addEventListener("pointerdown", onPointerDown);
	node.addEventListener("pointermove", onPointerMove);
	node.addEventListener("pointerup", finish);
	node.addEventListener("pointercancel", finish);
	node.addEventListener("lostpointercapture", finish);
	node.addEventListener("keydown", onKeydown);

	return {
		update(next) {
			options = next;
		},
		destroy() {
			stopGesture();
			node.removeEventListener("pointerdown", onPointerDown);
			node.removeEventListener("pointermove", onPointerMove);
			node.removeEventListener("pointerup", finish);
			node.removeEventListener("pointercancel", finish);
			node.removeEventListener("lostpointercapture", finish);
			node.removeEventListener("keydown", onKeydown);
		},
	};
};
