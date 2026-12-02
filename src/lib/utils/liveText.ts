/**
 * Nodo cuyo contenido cambia en cada evento (log en vivo, porcentaje de
 * descarga). Escrito sin pasar por `$state` para no re-ejecutar el componente
 * que lo contiene en cada actualización.
 */
export interface LiveTextState {
	el: HTMLElement | null | undefined;
	title: string;
}

export function writeLiveText(state: LiveTextState, text: string): void {
	if (!state.el) return;
	state.el.textContent = text;
	if (state.title) state.el.title = text;
}
