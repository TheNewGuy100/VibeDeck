/** Which mascot reacts: leaping on hits past a line (the default), following each curve directly, or the classic one. */
export type MascotLogic = 'classic' | 'onset' | 'flow';

export const DEFAULT_MASCOT_LOGIC: MascotLogic = 'onset';
/** The detector's line also comes down quickly after a loud passage. */
export const DEFAULT_MASCOT_QUICK_LINE = true;

export const asMascotLogic = (value: unknown): MascotLogic => (value === 'classic' || value === 'flow' ? value : DEFAULT_MASCOT_LOGIC);
