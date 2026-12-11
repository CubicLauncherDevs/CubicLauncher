import { expect, test } from "bun:test";
import {
	clampSidebarExpandedWidth,
	clampSidebarWidth,
	normalizeSidebarWidth,
	SIDEBAR_COMPACT_WIDTH,
	SIDEBAR_MAX_WIDTH,
	SIDEBAR_MIN_WIDTH,
} from "../../../src/lib/utils/sidebarResize.ts";

test("clamps the sidebar width between the compact minimum and the maximum", () => {
	expect(clampSidebarWidth(40)).toBe(SIDEBAR_MIN_WIDTH);
	expect(clampSidebarWidth(900)).toBe(SIDEBAR_MAX_WIDTH);
	expect(clampSidebarWidth(300)).toBe(300);
	expect(clampSidebarWidth(240.6)).toBe(241);
});

test("the compact threshold contracts to the minimum", () => {
	expect(normalizeSidebarWidth(100)).toBe(SIDEBAR_MIN_WIDTH);
	expect(normalizeSidebarWidth(SIDEBAR_COMPACT_WIDTH)).toBe(
		SIDEBAR_MIN_WIDTH,
	);
	expect(normalizeSidebarWidth(SIDEBAR_COMPACT_WIDTH + 1)).toBe(
		SIDEBAR_COMPACT_WIDTH + 1,
	);
	expect(normalizeSidebarWidth(300)).toBe(300);
});

test("the remembered expanded width stays above the compact threshold", () => {
	expect(clampSidebarExpandedWidth(70)).toBe(SIDEBAR_COMPACT_WIDTH + 1);
	expect(clampSidebarExpandedWidth(900)).toBe(SIDEBAR_MAX_WIDTH);
	expect(clampSidebarExpandedWidth(260)).toBe(260);
});
