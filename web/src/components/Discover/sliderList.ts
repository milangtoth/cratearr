import type { DiscoverSlider } from '@app/types/discover';

/** The sliders as an admin arranges them, before saving. Pure functions, so the page stays short. */

export const moveBy = (
  list: DiscoverSlider[],
  id: number,
  step: -1 | 1
): DiscoverSlider[] => {
  const from = list.findIndex((slider) => slider.id === id);
  const to = from + step;
  if (from < 0 || to < 0 || to >= list.length) {
    return list;
  }
  const next = [...list];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
};

/** Put one slider above or below another (dropped there). */
export const moveNextTo = (
  list: DiscoverSlider[],
  id: number,
  targetId: number,
  position: 'above' | 'below'
): DiscoverSlider[] => {
  const moved = list.find((slider) => slider.id === id);
  if (!moved || id === targetId) {
    return list;
  }
  const rest = list.filter((slider) => slider.id !== id);
  const target = rest.findIndex((slider) => slider.id === targetId);
  rest.splice(position === 'above' ? target : target + 1, 0, moved);
  return rest;
};

export const toggle = (list: DiscoverSlider[], id: number): DiscoverSlider[] =>
  list.map((slider) =>
    slider.id === id ? { ...slider, enabled: !slider.enabled } : slider
  );

/** Whether the order or what is switched on differs. */
export const differs = (a: DiscoverSlider[], b: DiscoverSlider[]): boolean =>
  a.length !== b.length ||
  a.some(
    (slider, i) => slider.id !== b[i].id || slider.enabled !== b[i].enabled
  );

/**
 * Bring the server's list (after a slider was created, edited or deleted)
 * into the arrangement being edited, which keeps its order and switches.
 */
export const merge = (
  draft: DiscoverSlider[],
  fresh: DiscoverSlider[]
): DiscoverSlider[] => {
  const byId = new Map(fresh.map((slider) => [slider.id, slider]));
  const kept = draft
    .filter((slider) => byId.has(slider.id))
    .map((slider) => ({
      ...(byId.get(slider.id) as DiscoverSlider),
      enabled: slider.enabled,
    }));
  const known = new Set(kept.map((slider) => slider.id));
  return [...kept, ...fresh.filter((slider) => !known.has(slider.id))];
};

const DRAFT_KEY = 'cratearr.discoverDraft';

/** The unsaved arrangement survives leaving the page (but not the tab). */
export const saveDraft = (list: DiscoverSlider[] | null): void => {
  try {
    if (list) {
      sessionStorage.setItem(
        DRAFT_KEY,
        JSON.stringify(list.map(({ id, enabled }) => ({ id, enabled })))
      );
    } else {
      sessionStorage.removeItem(DRAFT_KEY);
    }
  } catch {
    // Private mode: the draft lasts until the page does
  }
};

export const loadDraft = (fresh: DiscoverSlider[]): DiscoverSlider[] | null => {
  try {
    const stored = JSON.parse(sessionStorage.getItem(DRAFT_KEY) ?? 'null') as
      | { id: number; enabled: boolean }[]
      | null;
    if (!Array.isArray(stored)) {
      return null;
    }
    const byId = new Map(fresh.map((slider) => [slider.id, slider]));
    const list = stored
      .filter((entry) => byId.has(entry.id))
      .map((entry) => ({
        ...(byId.get(entry.id) as DiscoverSlider),
        enabled: !!entry.enabled,
      }));
    const known = new Set(list.map((slider) => slider.id));
    const merged = [
      ...list,
      ...fresh.filter((slider) => !known.has(slider.id)),
    ];
    return differs(merged, fresh) ? merged : null;
  } catch {
    return null;
  }
};
